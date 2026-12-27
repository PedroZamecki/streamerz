//! A 3D model as people have it (from a site, from Blender), made into one the add-on takes: only the triangles and
//! colours it draws, its middle at zero and its largest side 10 cm. Nothing outside the file is read.
use crate::i18n::{tr, trf};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

/// The largest side of a model kept here, in metres. With it a look's `scale` of 1 is 10 cm.
const SIDE: f64 = 0.1;
const HEAD: usize = 12;
/// What the add-on draws at most.
const POINTS: usize = 60_000;
const TRIANGLES: usize = 100_000;
const PICTURES: usize = 8;
/// Points in all of its pictures together.
const PIXELS: u64 = 8 << 20;
pub const PICTURE_SIDE: u32 = 2048;

const OURS: &str = "Streamerz";

/// Whether a model has been through here, so that its middle is known.
pub fn ours(bytes: &[u8]) -> bool {
    open(bytes).is_some_and(|(root, _)| root["asset"]["generator"] == OURS)
}

/// Width, height and depth in centimetres of a model already tidied here, without rebuilding it.
pub fn size(bytes: &[u8]) -> Option<[f64; 3]> {
    let (mut root, numbers) = open(bytes)?;
    if root["asset"]["generator"] != OURS {
        return None;
    }
    let roots = scene_roots(&root)?;
    let mut walk = Bounds::new(numbers);
    let mut any = false;
    for at in roots {
        any |= walk.node(&mut root, at, Pose::NONE, 0, false)?;
    }
    let side: [f64; 3] = std::array::from_fn(|k| walk.high[k] - walk.low[k]);
    let most = side.into_iter().fold(0., f64::max);
    (any && most.is_finite() && most > 0.).then(|| side.map(|n| n * (SIDE / most) * 100.))
}

pub struct Model {
    pub bytes: Vec<u8>,
    /// Width, height and depth in centimetres, the largest one 10.
    pub size: [f64; 3],
}

/// Where a part of the model is: three axes and the origin.
#[derive(Clone, Copy)]
struct Pose([[f64; 3]; 4]);

impl Pose {
    const NONE: Pose = Pose([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]]);

    fn turn(&self, p: [f64; 3]) -> [f64; 3] {
        let [x, y, z, _] = self.0;
        [
            x[0] * p[0] + y[0] * p[1] + z[0] * p[2],
            x[1] * p[0] + y[1] * p[1] + z[1] * p[2],
            x[2] * p[0] + y[2] * p[1] + z[2] * p[2],
        ]
    }

    fn at(&self, p: [f64; 3]) -> [f64; 3] {
        let [x, y, z] = self.turn(p);
        let o = self.0[3];
        [x + o[0], y + o[1], z + o[2]]
    }

    fn child(&self, node: &Value) -> Option<Pose> {
        let own = if node["matrix"].is_null() {
            let t = numbers(node, "translation", [0.; 3])?;
            let [x, y, z, w] = numbers(node, "rotation", [0., 0., 0., 1.])?;
            let s = numbers(node, "scale", [1.; 3])?;
            Pose([
                [1. - 2. * (y * y + z * z), 2. * (x * y + w * z), 2. * (x * z - w * y)].map(|n| n * s[0]),
                [2. * (x * y - w * z), 1. - 2. * (x * x + z * z), 2. * (y * z + w * x)].map(|n| n * s[1]),
                [2. * (x * z + w * y), 2. * (y * z - w * x), 1. - 2. * (x * x + y * y)].map(|n| n * s[2]),
                t,
            ])
        } else {
            let m = numbers(node, "matrix", [0.; 16])?;
            Pose(std::array::from_fn(|row| std::array::from_fn(|k| m[row * 4 + k])))
        };
        let [x, y, z, origin] = own.0;
        Some(Pose([self.turn(x), self.turn(y), self.turn(z), self.at(origin)]))
    }
}

fn numbers<const N: usize>(node: &Value, key: &str, usual: [f64; N]) -> Option<[f64; N]> {
    match &node[key] {
        Value::Null => Some(usual),
        list => {
            let list = list.as_array()?;
            if list.len() != N {
                return None;
            }
            let mut out = [0.; N];
            for (dst, val) in out.iter_mut().zip(list) {
                let n = val.as_f64()?;
                if !n.is_finite() {
                    return None;
                }
                *dst = n;
            }
            Some(out)
        }
    }
}

fn word(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn list<'a>(root: &'a Value, key: &str) -> &'a [Value] {
    root[key].as_array().map_or(&[], Vec::as_slice)
}

/// Its text and its numbers. A model that keeps them in other files has none.
fn open(bytes: &[u8]) -> Option<(Value, &[u8])> {
    if !bytes.starts_with(b"glTF") || word(bytes, 4)? != 2 {
        return None;
    }
    let length = word(bytes, HEAD)?;
    let text = bytes.get(HEAD + 8..(HEAD + 8).checked_add(length)?)?;
    if &bytes[HEAD + 4..HEAD + 8] != b"JSON" {
        return None;
    }
    let root: Value = serde_json::from_slice(text.trim_ascii_end()).ok()?;
    let next = HEAD + 8 + length;
    let size = word(bytes, next)?;
    if bytes.get(next + 4..next + 8)? != b"BIN\0" {
        return None;
    }
    Some((root, bytes.get(next + 8..(next + 8).checked_add(size)?)?))
}

fn write(root: &Value, numbers: &[u8]) -> Vec<u8> {
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let room = numbers.len().next_multiple_of(4);
    let mut out = Vec::with_capacity(HEAD + 16 + text.len() + room);
    let whole = HEAD + 16 + text.len() + room;
    out.extend(b"glTF");
    for n in [2, whole, text.len()] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend(&text);
    out.extend((room as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(numbers);
    out.resize(whole, 0);
    out
}

/// The sides of an embedded PNG or JPEG, or nothing when it is another kind of picture.
pub fn sides(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"\x89PNG") {
        let side = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        return Some((side(16)?, side(20)?));
    }
    if !bytes.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2;
    loop {
        let [0xff, kind, high, low] = *bytes.get(at..at + 4)? else {
            return None;
        };
        if matches!(kind, 0xc0..=0xc2) {
            let side = |at: usize| Some(u32::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
            return Some((side(at + 7)?, side(at + 5)?));
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
}

const COLOUR: &str = "/pbrMetallicRoughness/baseColorTexture";
/// In the order they are given up when there are too many.
const MAPS: [&str; 5] = [
    "/normalTexture",
    "/occlusionTexture",
    "/emissiveTexture",
    "/pbrMetallicRoughness/metallicRoughnessTexture",
    COLOUR,
];

fn forget(root: &mut Value, material: usize, map: &str) {
    let (of, key) = map.rsplit_once('/').unwrap();
    if let Some(of) = root["materials"][material]
        .pointer_mut(of)
        .and_then(Value::as_object_mut)
    {
        of.remove(key);
        // The numbers beside a picture are for its brightest point: alone they would make all of it glow or a mirror.
        match key {
            "emissiveTexture" => {
                of.remove("emissiveFactor");
            }
            "metallicRoughnessTexture" => {
                of.insert("metallicFactor".into(), 0.into());
                of.insert("roughnessFactor".into(), 0.7.into());
            }
            _ => {}
        }
    }
}

/// Which picture a map of a material shows.
fn picture_of(root: &Value, material: &Value, map: &str) -> Option<usize> {
    let texture = material.pointer(map)?["index"].as_u64()? as usize;
    root["textures"].get(texture)?["source"].as_u64().map(|n| n as usize)
}

/// Leaves out the pictures the add-on can't use. Only the one with the colours is worth stopping for.
fn pictures(root: &mut Value, numbers: &[u8]) -> Result<(), String> {
    let sizes: Vec<Option<(u32, u32)>> = list(root, "images")
        .iter()
        .map(|image| {
            let view = root["bufferViews"].get(image["bufferView"].as_u64()? as usize)?;
            let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
            sides(numbers.get(start..start.checked_add(view["byteLength"].as_u64()? as usize)?)?)
        })
        .collect();
    let size = |picture: usize| sizes.get(picture).copied().flatten();
    // What each material has under it, over all the parts that wear it.
    let mut bare = BTreeSet::new();
    let mut flat = BTreeSet::new();
    for part in list(root, "meshes").iter().flat_map(|mesh| list(mesh, "primitives")) {
        let Some(material) = part["material"].as_u64() else {
            continue;
        };
        let of = &part["attributes"];
        let float = of["TEXCOORD_0"]
            .as_u64()
            .is_some_and(|at| root["accessors"][at as usize]["componentType"] == 5126);
        if !float {
            bare.insert(material as usize);
        }
        if of["TANGENT"].is_null() || of["NORMAL"].is_null() {
            flat.insert(material as usize);
        }
    }
    for at in 0..list(root, "materials").len() {
        for map in MAPS {
            let material = &root["materials"][at];
            let Some(used) = material.pointer(map) else { continue };
            let fits = picture_of(root, material, map)
                .and_then(size)
                .is_some_and(|(w, h)| w <= PICTURE_SIDE && h <= PICTURE_SIDE);
            let good = fits
                && !bare.contains(&at)
                && used["texCoord"].as_u64().unwrap_or(0) == 0
                && (map != "/normalTexture" || !flat.contains(&at));
            if !good {
                if map == COLOUR && !fits {
                    return Err(trf("face.model.picture", &[("side", &PICTURE_SIDE.to_string())]));
                }
                forget(root, at, map);
            }
        }
    }
    for map in MAPS {
        let used: BTreeSet<usize> = list(root, "materials")
            .iter()
            .flat_map(|material| MAPS.iter().filter_map(|map| picture_of(root, material, map)))
            .collect();
        let points: u64 = used
            .iter()
            .filter_map(|picture| size(*picture))
            .map(|(w, h)| u64::from(w) * u64::from(h))
            .sum();
        if used.len() <= PICTURES && points <= PIXELS {
            return Ok(());
        }
        if map == COLOUR {
            return Err(tr("face.model.pictures").into());
        }
        for at in 0..list(root, "materials").len() {
            forget(root, at, map);
        }
    }
    Ok(())
}

/// Goes over the parts that show, keeps only those when `prune` is set, and gives every point where it ends up.
struct Bounds<'a> {
    numbers: &'a [u8],
    low: [f64; 3],
    high: [f64; 3],
    points: usize,
    triangles: usize,
    nodes: usize,
}

impl<'a> Bounds<'a> {
    fn new(numbers: &'a [u8]) -> Self {
        Self {
            numbers,
            low: [f64::MAX; 3],
            high: [f64::MIN; 3],
            points: 0,
            triangles: 0,
            nodes: 0,
        }
    }

    /// Whether something shows from this node on. A skeleton's bones, lights and cameras go.
    fn node(&mut self, root: &mut Value, at: usize, pose: Pose, depth: usize, prune: bool) -> Option<bool> {
        self.nodes += 1;
        if depth > 64 || self.nodes > 20_000 {
            return None;
        }
        let node = root["nodes"].get(at)?;
        let pose = pose.child(node)?;
        let mesh = node["mesh"].as_u64().map(|m| m as usize);
        let children: Vec<usize> = list(node, "children")
            .iter()
            .map(|c| c.as_u64().map(|n| n as usize))
            .collect::<Option<_>>()?;
        let mut shows = false;
        if let Some(mesh) = mesh {
            let parts = root["meshes"].get(mesh)?["primitives"].as_array()?;
            shows = !parts.is_empty();
            for part in parts {
                self.part(root, part, pose)?;
            }
        }
        let mut kept = Vec::new();
        for child in children {
            if self.node(root, child, pose, depth + 1, prune)? {
                if prune {
                    kept.push(Value::from(child));
                }
                shows = true;
            }
        }
        if prune {
            let node = root["nodes"][at].as_object_mut()?;
            node.retain(|key, _| matches!(key.as_str(), "mesh" | "matrix" | "translation" | "rotation" | "scale"));
            if !kept.is_empty() {
                node.insert("children".into(), kept.into());
            }
        }
        Some(shows)
    }

    fn part(&mut self, root: &Value, part: &Value, pose: Pose) -> Option<()> {
        let of = root["accessors"].get(part["attributes"]["POSITION"].as_u64()? as usize)?;
        let count = of["count"].as_u64()? as usize;
        self.points += count;
        self.triangles += match part["indices"].as_u64() {
            Some(at) => root["accessors"].get(at as usize)?["count"].as_u64()? as usize / 3,
            None => count / 3,
        };
        if self.points > 8_000_000 {
            return None;
        }
        let view = root["bufferViews"].get(of["bufferView"].as_u64()? as usize)?;
        let start = (view["byteOffset"].as_u64().unwrap_or(0) + of["byteOffset"].as_u64().unwrap_or(0)) as usize;
        let step = view["byteStride"].as_u64().unwrap_or(12) as usize;
        if count == 0 {
            return Some(());
        }
        let last = start.checked_add((count - 1).checked_mul(step)?)?.checked_add(12)?;
        let slice = self.numbers.get(start..last)?;
        for n in 0..count {
            let bytes = &slice[n * step..n * step + 12];
            let point = [
                f64::from(f32::from_le_bytes(bytes[0..4].try_into().unwrap())),
                f64::from(f32::from_le_bytes(bytes[4..8].try_into().unwrap())),
                f64::from(f32::from_le_bytes(bytes[8..12].try_into().unwrap())),
            ];
            let [x, y, z] = pose.at(point);
            if !(x.is_finite() && y.is_finite() && z.is_finite()) {
                return None;
            }
            self.low = [self.low[0].min(x), self.low[1].min(y), self.low[2].min(z)];
            self.high = [self.high[0].max(x), self.high[1].max(y), self.high[2].max(z)];
        }
        Some(())
    }
}

fn scene_roots(root: &Value) -> Option<Vec<usize>> {
    let scene = root["scene"].as_u64().unwrap_or(0) as usize;
    match root["scenes"].get(scene) {
        Some(scene) => list(scene, "nodes")
            .iter()
            .map(|at| at.as_u64().map(|n| n as usize))
            .collect(),
        None => {
            let nodes = list(root, "nodes");
            let mut child = vec![false; nodes.len()];
            for node in nodes {
                for at in list(node, "children").iter().filter_map(Value::as_u64) {
                    if let Some(slot) = child.get_mut(at as usize) {
                        *slot = true;
                    }
                }
            }
            Some((0..nodes.len()).filter(|&at| !child[at]).collect())
        }
    }
}

pub fn tidy(bytes: &[u8]) -> Result<Model, String> {
    let bad = || tr("face.model.bad").to_owned();
    let (mut root, numbers) = open(bytes).ok_or_else(bad)?;
    let buffers = list(&root, "buffers");
    if buffers.len() != 1 || !buffers[0]["uri"].is_null() {
        return Err(bad());
    }
    // Its points are packed in a way only a full 3D program unpacks. What only changes how it shines is left out.
    let packed = |name: &str| {
        ["draco", "meshopt", "quantization"]
            .iter()
            .any(|word| name.contains(word))
    };
    if list(&root, "extensionsRequired")
        .iter()
        .any(|name| name.as_str().is_none_or(packed))
    {
        return Err(tr("face.model.packed").into());
    }
    for mesh in root["meshes"].as_array_mut().into_iter().flatten() {
        if let Some(mesh) = mesh.as_object_mut() {
            mesh.remove("weights");
            if let Some(parts) = mesh.get_mut("primitives").and_then(Value::as_array_mut) {
                parts.retain(|part| part["mode"].as_u64().unwrap_or(4) == 4 && part["attributes"].is_object());
                for part in parts {
                    let part = part.as_object_mut().unwrap();
                    part.remove("targets");
                    part.remove("extensions");
                }
            }
        }
    }
    if let Some(root) = root.as_object_mut() {
        root.retain(|key, _| {
            matches!(
                key.as_str(),
                "asset"
                    | "scene"
                    | "scenes"
                    | "nodes"
                    | "meshes"
                    | "accessors"
                    | "bufferViews"
                    | "buffers"
                    | "materials"
                    | "textures"
                    | "images"
                    | "samplers"
            )
        });
    }
    for of in ["materials", "accessors"] {
        for one in root[of]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object_mut)
        {
            one.remove("extensions");
            one.remove("extras");
        }
    }
    let roots = scene_roots(&root).ok_or_else(bad)?;
    let mut walk = Bounds::new(numbers);
    let mut kept = Vec::new();
    for at in roots {
        if walk.node(&mut root, at, Pose::NONE, 0, true).ok_or_else(bad)? {
            kept.push(Value::from(at));
        }
    }
    let (points, triangles) = (walk.points, walk.triangles);
    let side: [f64; 3] = std::array::from_fn(|k| walk.high[k] - walk.low[k]);
    let middle: [f64; 3] = std::array::from_fn(|k| (walk.high[k] + walk.low[k]) / 2.);
    let most = side.into_iter().fold(0., f64::max);
    if kept.is_empty() || !most.is_finite() || most <= 0. {
        return Err(bad());
    }
    if points > POINTS || triangles > TRIANGLES {
        return Err(trf(
            "face.model.detail",
            &[("triangles", &triangles.to_string()), ("most", &TRIANGLES.to_string())],
        ));
    }
    pictures(&mut root, numbers)?;
    let scale = SIDE / most;
    let nodes = root["nodes"].as_array_mut().ok_or_else(bad)?;
    let top = nodes.len();
    nodes.push(json!({"children": kept, "scale": vec![scale; 3], "translation": middle.map(|n| -n * scale)}));
    root["scenes"] = json!([{"nodes": [top]}]);
    root["scene"] = 0.into();
    root["asset"] = json!({"version": "2.0", "generator": OURS});
    Ok(Model {
        bytes: write(&root, numbers),
        size: side.map(|n| n * scale * 100.),
    })
}

/// The place a file is for, by the words in its name. A hat when it says nothing.
pub fn place_for(name: &str) -> &'static str {
    let name = name.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if says(&[
        "glass", "shade", "goggle", "visor", "monocle", "eyewear", "oculos", "óculos", "oculus",
    ]) {
        "eyes"
    } else if says(&["nose", "nariz", "snout", "focinho", "mask", "mascara", "máscara"]) {
        "nose"
    } else if says(&["mustache", "moustache", "bigode"]) {
        "lip"
    } else if says(&["beard", "barba"]) {
        "chin"
    } else if says(&["earring", "brinco"]) {
        "ear"
    } else {
        "forehead"
    }
}

/// Where something of this size (cm, before scaling) sits well on a place: right, up and towards from it, and its scale.
pub fn fit(on: &str, [w, h, d]: [f64; 3]) -> ([f64; 3], f64) {
    let (w, h, d) = (w.max(0.01), h.max(0.01), d.max(0.0));
    match on {
        // Down to where a hat's edge rests, around the middle of the head.
        "forehead" => {
            let k = (19. / w).min(22. / h);
            ([0., h * k / 2. - 0.8, if d > 0. { -7.5 } else { -3. }], k)
        }
        "eyes" | "brows" => {
            let k = 14.8 / w;
            ([0., 0., if d > 0. { 1.6 - d * k / 2. } else { 0. }], k)
        }
        "ear" | "temple" => (
            [0., if on == "ear" { -h * 1.6 / 10. - 2. } else { 0. }, 0.],
            3.2 / w.max(h),
        ),
        _ => {
            let k = 5.5 / w.max(h).max(d);
            ([0., 0., if d > 0. { d * k / 2. - 1. } else { 0. }], k)
        }
    }
}

/// `keys` for something that stays in one place, or nothing when it is where the format puts it by itself.
pub fn still(at: [f64; 3], turn: [f64; 3], scale: f64) -> Option<Value> {
    if at == [0.; 3] && turn == [0.; 3] && scale == 1. {
        return None;
    }
    let mut key = Map::new();
    key.insert("move".into(), json!(at));
    key.insert("turn".into(), json!(turn));
    key.insert("scale".into(), json!(scale));
    let at = |seconds: u32| {
        let mut key = key.clone();
        key.insert("seconds".into(), seconds.into());
        Value::Object(key)
    };
    Some(json!([at(0), at(1)]))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A box of the given sides standing at a corner, as a program would export it.
    pub fn a_box(sides: [f32; 3], change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut numbers = Vec::new();
        for corner in 0..8 {
            for (axis, side) in sides.iter().enumerate() {
                let n = if corner >> axis & 1 == 1 { *side } else { 0. };
                numbers.extend(n.to_le_bytes());
            }
        }
        let faces: [u16; 36] = [
            0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5,
        ];
        numbers.extend(faces.iter().flat_map(|n| n.to_le_bytes()));
        let mut root = json!({"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]}],
            "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [0.8, 0.1, 0.1, 1.0]}}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}],
            "bufferViews": [{"buffer": 0, "byteLength": 96}, {"buffer": 0, "byteOffset": 96, "byteLength": 72}],
            "buffers": [{"byteLength": 168}]});
        change(&mut root);
        write(&root, &numbers)
    }

    #[test]
    fn a_model_of_any_size_ends_up_ten_centimetres_around_its_middle() {
        crate::i18n::set("en_US");
        for sides in [[1500., 300., 600.], [0.02, 0.004, 0.008]] {
            let model = tidy(&a_box(sides, |_| {})).unwrap();
            for (got, want) in model.size.iter().zip([10., 2., 4.]) {
                assert!((got - want).abs() < 0.01, "{:?}", model.size);
            }
            // Tidied again it is the same size, around the same middle.
            let (root, _) = open(&model.bytes).unwrap();
            let top = root["scenes"][0]["nodes"][0].as_u64().unwrap() as usize;
            assert_eq!(root["nodes"][top]["children"], json!([0]));
            let again = tidy(&model.bytes).unwrap();
            let (root, _) = open(&again.bytes).unwrap();
            let top = root["scenes"][0]["nodes"][0].as_u64().unwrap() as usize;
            for n in root["nodes"][top]["translation"].as_array().unwrap() {
                assert!(n.as_f64().unwrap().abs() < 1e-6, "{root}");
            }
        }
    }

    #[test]
    fn a_turned_parent_counts_and_bones_lights_and_movement_go() {
        let model = tidy(&a_box([1., 2., 1.], |root| {
            let half = std::f64::consts::FRAC_1_SQRT_2;
            // A quarter turn around the way it looks at us: what was tall is wide.
            root["nodes"] = json!([{"mesh": 0, "skin": 0},
                {"children": [0, 2, 4], "rotation": [0.0, 0.0, half, half]}, {"children": [3]}, {"name": "bone"},
                {"camera": 0}]);
            root["scenes"][0]["nodes"] = json!([1]);
            root["skins"] = json!([{"joints": [3]}]);
            root["animations"] = json!([{"channels": []}]);
            root["extensionsRequired"] = json!(["KHR_materials_clearcoat"]);
            root["meshes"][0]["primitives"][0]["targets"] = json!([{}]);
        }))
        .unwrap();
        assert!(model.size[0] > 9.99 && model.size[1] < 5.01, "{:?}", model.size);
        let (root, _) = open(&model.bytes).unwrap();
        for gone in ["animations", "skins", "extensionsRequired"] {
            assert!(root[gone].is_null(), "{gone}");
        }
        assert!(ours(&model.bytes) && root["nodes"][1]["children"] == json!([0]));
        assert!(root["nodes"][0]["skin"].is_null());
        assert!(root["meshes"][0]["primitives"][0]["targets"].is_null());
    }

    #[test]
    fn what_can_not_be_drawn_says_why() {
        crate::i18n::set("en_US");
        let why = |change: fn(&mut Value)| tidy(&a_box([1.; 3], change)).err().unwrap();
        assert_eq!(
            why(|root| root["extensionsRequired"] = json!(["KHR_draco_mesh_compression"])),
            tr("face.model.packed")
        );
        assert!(why(|root| root["accessors"][1]["count"] = 900_000.into()).contains("300000"));
        for change in [
            (|root: &mut Value| root["buffers"][0]["uri"] = "a.bin".into()) as fn(&mut Value),
            |root| root["scenes"][0]["nodes"] = json!([]),
            |root| root["accessors"][0]["count"] = 90.into(),
            |root| root["nodes"][0]["children"] = json!([0]),
            |root| root["nodes"][0]["mesh"] = 7.into(),
        ] {
            assert_eq!(why(change), tr("face.model.bad"));
        }
        for bytes in [
            &b""[..],
            b"glTF",
            b"glTF\x02\0\0\0\xff\xff\xff\xff\xff\xff\xff\xffJSON{}",
        ] {
            assert!(tidy(bytes).is_err());
        }
    }

    #[test]
    fn a_normal_map_without_what_it_needs_goes_and_the_colours_stay() {
        // The picture is the first bytes of the numbers: a PNG says its sides in its header.
        let mut bytes = a_box([1.; 3], |root| {
            root["images"] = json!([{"bufferView": 2, "mimeType": "image/png"}]);
            root["textures"] = json!([{"source": 0}]);
            root["materials"][0]["normalTexture"] = json!({"index": 0});
            root["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index": 0});
            root["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"] = 0.into();
            root["bufferViews"]
                .as_array_mut()
                .unwrap()
                .push(json!({"buffer": 0, "byteOffset": 168, "byteLength": 24}));
            root["buffers"][0]["byteLength"] = 192.into();
        });
        let mut png = |side: u32| {
            let (root, numbers) = open(&bytes).unwrap();
            let mut numbers = numbers[..168].to_vec();
            numbers.extend(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
            numbers.extend(side.to_be_bytes());
            numbers.extend(side.to_be_bytes());
            bytes = write(&root, &numbers);
            tidy(&bytes)
        };
        let (root, _) = open(&png(512).unwrap().bytes).map(|(r, n)| (r, n.to_vec())).unwrap();
        let material = &root["materials"][0];
        assert!(
            material["normalTexture"].is_null() && material.pointer(COLOUR).is_some(),
            "{material}"
        );
        assert_eq!(png(4096).err().unwrap(), trf("face.model.picture", &[("side", "2048")]));
    }

    #[test]
    fn of_too_many_large_pictures_the_colours_stay() {
        crate::i18n::set("en_US");
        // As exports have it: 2048 by 2048 for each thing a surface can do.
        let model = |materials: usize| {
            let mut bytes = a_box([1.; 3], |root| {
                let (mut images, mut textures, mut looks) = (vec![], vec![], vec![]);
                for material in 0..materials {
                    let mut look = json!({"pbrMetallicRoughness": {}, "emissiveFactor": [1, 1, 1]});
                    for map in [
                        "emissiveTexture",
                        "occlusionTexture",
                        "metallicRoughnessTexture",
                        "baseColorTexture",
                    ] {
                        let view = 2 + images.len();
                        images.push(json!({"bufferView": view, "mimeType": "image/png"}));
                        textures.push(json!({"source": view - 2}));
                        let of = if map.ends_with("ssTexture") || map.starts_with("base") {
                            "pbrMetallicRoughness"
                        } else {
                            ""
                        };
                        let slot = if of.is_empty() { &mut look } else { &mut look[of] };
                        slot[map] = json!({"index": view - 2});
                        root["bufferViews"]
                            .as_array_mut()
                            .unwrap()
                            .push(json!({"buffer": 0, "byteOffset": 168, "byteLength": 24}));
                    }
                    looks.push(look);
                    let mut part = root["meshes"][0]["primitives"][0].clone();
                    part["material"] = material.into();
                    part["attributes"]["TEXCOORD_0"] = 0.into();
                    root["meshes"][0]["primitives"].as_array_mut().unwrap().push(part);
                }
                root["images"] = images.into();
                root["textures"] = textures.into();
                root["materials"] = looks.into();
                root["meshes"][0]["primitives"].as_array_mut().unwrap().remove(0);
                root["buffers"][0]["byteLength"] = 192.into();
            });
            let (root, numbers) = open(&bytes).unwrap();
            let mut numbers = numbers[..168].to_vec();
            numbers.extend(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
            numbers.extend([2048u32.to_be_bytes(), 2048u32.to_be_bytes()].concat());
            bytes = write(&root, &numbers);
            tidy(&bytes)
        };
        let (root, _) = open(&model(1).unwrap().bytes).map(|(r, n)| (r, n.len())).unwrap();
        let look = &root["materials"][0];
        assert!(look.pointer(COLOUR).is_some() && look["pbrMetallicRoughness"]["metallicRoughnessTexture"].is_object());
        assert!(
            look["emissiveTexture"].is_null() && look["emissiveFactor"].is_null() && look["occlusionTexture"].is_null()
        );
        assert_eq!(model(3).err().unwrap(), tr("face.model.pictures"));
    }

    #[test]
    fn a_file_goes_where_its_name_says() {
        for (name, on) in [
            ("Red Party Hat", "forehead"),
            ("sunglasses_v2", "eyes"),
            ("bigode", "lip"),
            ("clown-nose", "nose"),
        ] {
            assert_eq!(place_for(name), on);
        }
        let (at, scale) = fit("forehead", [10., 5., 10.]);
        assert!(at[1] > 0. && scale > 1.);
        assert!(still([0.; 3], [0.; 3], 1.).is_none());
    }
}
