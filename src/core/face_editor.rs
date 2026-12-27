//! Making a look of one's own on the page. The draft is a folder of its own beside the saved ones: the add-on reads it
//! from there, and only Save puts it among them. The form is made from the look, so every setting it has is there, and
//! what a person doesn't touch stays as it was written. Only the window's own pipe gets here, since it opens files.
use super::model;
use super::*;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
};

/// A look with more pieces than this has the rest of them in Edit JSON only.
const PIECES: usize = 24;
/// The width of a picture put on a face, in centimetres at a scale of 1.
const PICTURE: f64 = 8.9;
const PAINTED: &[&str] = &["lips", "brow", "eye", "lid", "upper lash", "lower lash", "face"];
const EFFECTS: &[&str] = &[
    "heart", "star", "sparkle", "bubble", "snow", "tear", "confetti", "note", "flower", "kiss", "rainbow", "fire",
];
/// The choice that leaves a word out of the look.
const NONE: &str = "-";
const WAIT: Duration = Duration::from_secs(8);

struct Session {
    draft: Draft,
    art: Value,
    name: String,
    /// The saved look this one takes the place of.
    from: Option<String>,
    /// The file the look names, in the draft's folder.
    file: Option<String>,
    /// Its sides in centimetres, when it is known how it sits on a place.
    size: Option<[f64; 3]>,
    raw: bool,
    /// Something in it is not saved yet.
    touched: bool,
    /// What the form shows, to tell what was changed in it.
    shown: BTreeMap<String, Value>,
    /// The points a look leaves out, as the format has them.
    points: BTreeMap<String, Value>,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

fn with<T>(read: impl FnOnce(&mut Session) -> Result<T, String>) -> Result<T, String> {
    SESSION.with_borrow_mut(|session| read(session.as_mut().ok_or(tr("face.make.gone"))?))
}

/// What a crash or the end of Streamerz would lose, beside the file of the draft.
pub(super) const NOTE: &str = "draft.json";

/// One was left unsaved, by a window that closed or by the last run.
pub(in crate::core) fn waiting() -> bool {
    thread_local! {
        static LOOKED: Cell<bool> = const { Cell::new(false) };
    }
    if !LOOKED.replace(true) && SESSION.with_borrow(Option::is_none) {
        recover();
    }
    SESSION.with_borrow(|session| {
        session
            .as_ref()
            .is_some_and(|session| session.touched && !bare(&session.art))
    })
}

/// The newest draft on disk goes on. One that can't be read stays there until it is swept away.
fn recover() {
    let newest = fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(".draft-"))
        .filter_map(|entry| Some((entry.path().join(NOTE).metadata().ok()?.modified().ok()?, entry.path())))
        .max();
    let Some((_, dir)) = newest else { return };
    let read = || -> Option<Session> {
        fileio::unlinked_dirs(&folder(), &dir).ok()?;
        regular(&dir.join(NOTE), MAX_ART * 2).ok()?.then_some(())?;
        let note: Value = serde_json::from_slice(&fs::read(dir.join(NOTE)).ok()?).ok()?;
        let art = note["art"].clone();
        let file = asset(&art)
            .ok()?
            .map(str::to_owned)
            .filter(|file| dir.join(file).exists());
        let size = match &file {
            Some(file) if regular(&dir.join(file), MAX_ASSET).ok()? => sides_of(file, &fs::read(dir.join(file)).ok()?),
            _ => None,
        };
        let from = note["from"]
            .as_str()
            .filter(|name| path(name).is_ok_and(|file| file.is_some()));
        art.is_object().then(|| Session {
            name: note["name"].as_str().unwrap_or_default().into(),
            from: from.map(str::to_owned),
            draft: Draft(dir.clone()),
            art,
            file,
            size,
            raw: false,
            touched: true,
            shown: BTreeMap::new(),
            points: BTreeMap::new(),
        })
    };
    if let Some(session) = read() {
        SESSION.with_borrow_mut(|slot| *slot = Some(session));
    }
}

fn is_glb(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"))
}

fn picture_size(data: &[u8]) -> Result<[f64; 3], String> {
    let Some((w, h)) = model::sides(data).filter(|(w, h)| *w > 0 && *h > 0) else {
        return Err(tr("face.make.unknown").into());
    };
    if w > model::PICTURE_SIDE || h > model::PICTURE_SIDE {
        return Err(trf("face.make.large", &[("side", &model::PICTURE_SIDE.to_string())]));
    }
    let most = f64::from(w.max(h));
    Ok([PICTURE * f64::from(w) / most, PICTURE * f64::from(h) / most, 0.])
}

/// The sides of a file already kept. One put here by hand may hang anywhere in its file: only our own can be seated.
fn sides_of(file: &str, data: &[u8]) -> Option<[f64; 3]> {
    if is_glb(file) {
        model::size(data)
    } else {
        picture_size(data).ok()
    }
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

fn round(n: f64) -> f64 {
    (n * 1000.).round() / 1000.
}

/// Nothing in it yet: a bare head.
fn bare(art: &Value) -> bool {
    ["parts", "paint", "bends", "magic"]
        .iter()
        .all(|key| art[*key].as_array().is_none_or(Vec::is_empty))
        && ["model", "image", "tone", "behind", "shader"]
            .iter()
            .all(|key| art[*key].is_null())
}

// Where it is. The format moves a look with `keys`: one that stays has two of the same, and one that moves by itself
// is moved whole, from where it starts.

const PLACED: [&str; 7] = ["x", "y", "z", "nod", "side", "roll", "scale"];

fn placement(art: &Value) -> Option<[f64; 7]> {
    let first = &art["keys"][0];
    let mut out = [0., 0., 0., 0., 0., 0., 1.];
    for (at, (key, k)) in [
        ("move", 0),
        ("move", 1),
        ("move", 2),
        ("turn", 0),
        ("turn", 1),
        ("turn", 2),
    ]
    .into_iter()
    .enumerate()
    {
        if !first[key].is_null() {
            out[at] = number(&first[key][k])?;
        }
    }
    if !first["scale"].is_null() {
        out[6] = number(&first["scale"])?;
    }
    Some(out)
}

fn place(art: &mut Value, to: [f64; 7]) {
    let Some(from) = placement(art) else { return };
    let still = |to: [f64; 7]| {
        let to = to.map(round);
        model::still([to[0], to[1], to[2]], [to[3], to[4], to[5]], to[6])
    };
    let stays = match art["keys"].as_array() {
        None => true,
        Some(keys) => {
            keys.len() == 2
                && ["move", "turn", "scale"]
                    .iter()
                    .all(|key| keys[0][*key] == keys[1][*key])
        }
    };
    if stays {
        match still(to) {
            Some(keys) => art["keys"] = keys,
            None => {
                art.as_object_mut().unwrap().remove("keys");
            }
        }
        return;
    }
    for key in art["keys"].as_array_mut().into_iter().flatten() {
        for (name, at) in [("move", 0), ("turn", 3)] {
            let had: [Option<f64>; 3] = std::array::from_fn(|k| {
                if key[name].is_null() {
                    Some(0.)
                } else {
                    number(&key[name][k])
                }
            });
            if let [Some(a), Some(b), Some(c)] = had {
                let now = [a, b, c];
                let now: [f64; 3] = std::array::from_fn(|k| round(now[k] + to[at + k] - from[at + k]));
                key[name] = json!(now);
            }
        }
        let had = if key["scale"].is_null() {
            Some(1.)
        } else {
            number(&key["scale"])
        };
        if let Some(had) = had {
            key["scale"] = round((had * to[6] / from[6]).clamp(0.01, 5.)).into();
        }
    }
}

/// How large a file is and where it goes. A model is made into one the add-on takes on the way.
fn measured(name: &str, data: Vec<u8>) -> Result<(Vec<u8>, Option<[f64; 3]>), String> {
    if is_glb(name) {
        let model = model::tidy(&data)?;
        return Ok((model.bytes, Some(model.size)));
    }
    let size = picture_size(&data)?;
    Ok((data, Some(size)))
}

fn seat(art: &mut Value, size: [f64; 3]) {
    let on = art["on"].as_str().unwrap_or("eyes").to_owned();
    let ([x, y, z], scale) = model::fit(&on, size);
    let tenth = |n: f64| (n * 10.).round() / 10.;
    let turn = placement(art).map_or([0.; 3], |had| [had[3], had[4], had[5]]);
    place(
        art,
        [
            tenth(x),
            tenth(y),
            tenth(z),
            turn[0],
            turn[1],
            turn[2],
            (scale * 100.).round().clamp(1., 500.) / 100.,
        ],
    );
}

/// The file of a look written elsewhere (an assistant), and the look around it, as opening it on the page would do.
pub(super) fn fitted(art: &mut Value, data: Vec<u8>) -> Result<Vec<u8>, String> {
    let name = asset(art)?.ok_or(tr("face.asset"))?.to_owned();
    let (data, size) = measured(&name, data)?;
    if art["on"].is_null() {
        art["on"] = model::place_for(&name).into();
    }
    if art["keys"].is_null() {
        art["fit"] = true.into();
        if let Some(size) = size {
            seat(art, size);
        }
    }
    Ok(data)
}

// The form

struct Fields<'a> {
    art: &'a Value,
    list: Vec<Value>,
    points: BTreeMap<String, Value>,
    /// The heading of the next field, whether it starts closed, and what removes it.
    heading: Option<(String, bool)>,
}

impl Fields<'_> {
    fn push(&mut self, key: &str, label: &str, value: Value, widget: Value) -> &mut Value {
        let mut field = json!({"key": key, "label": label, "value": value});
        if !widget.is_null() {
            field["widget"] = widget;
        }
        if let Some((title, closed)) = self.heading.take() {
            field["section"] = title.into();
            field["collapsed"] = closed.into();
        }
        self.list.push(field);
        self.list.last_mut().unwrap()
    }

    fn at(&self, path: &str) -> &Value {
        self.art.pointer(path).unwrap_or(&Value::Null)
    }

    fn slider(&mut self, key: &str, label: &str, value: f64, (low, high, step): (f64, f64, f64), unit: &str) {
        let widget =
            json!({"kind": "slider", "min": low.min(value), "max": high.max(value), "step": step, "suffix": unit});
        self.push(key, label, value.into(), widget);
    }

    /// A number of the look. One that is a variable is set where the variable is.
    fn number(&mut self, path: &str, label: &'static str, usual: f64, range: (f64, f64, f64), unit: &str) {
        let value = self.at(path);
        if let Some(value) = if value.is_null() { Some(usual) } else { number(value) } {
            self.slider(path, tr(label), value, range, unit);
        }
    }

    fn point(&mut self, path: &str, labels: &[&'static str], usual: [f64; 3], range: (f64, f64, f64), unit: &str) {
        let value = self.at(path);
        if !value.is_null() && !value.is_array() {
            return;
        }
        self.points.insert(path.into(), json!(usual[..labels.len()]));
        for (k, label) in labels.iter().enumerate() {
            let at = format!("{path}/{k}");
            self.number(&at, label, usual[k], range, unit);
        }
    }

    fn colour(&mut self, path: &str, label: &str, usual: Option<&str>) {
        let value = self.at(path);
        let value = if value.is_null() { usual } else { value.as_str() };
        if let Some(value) = value.filter(|value| hex(value)) {
            self.push(path, label, value.into(), json!({"kind": "color"}));
        }
    }

    fn check(&mut self, path: &str, label: &'static str) {
        let value = self.at(path);
        let on = value == true || number(value).is_some_and(|n| n > 0.);
        self.push(path, tr(label), on.into(), json!({"kind": "bool"}));
    }

    fn pick(
        &mut self,
        path: &str,
        label: &'static str,
        kind: &str,
        usual: &str,
        all: &[&str],
        none: Option<&'static str>,
    ) {
        let value = self.at(path);
        let Some(value) = (if value.is_null() { Some(usual) } else { value.as_str() }) else {
            return;
        };
        if value.starts_with('$') {
            return;
        }
        let mut choices: Vec<Value> = none
            .map(|label| json!({"id": NONE, "label": tr(label)}))
            .into_iter()
            .collect();
        choices.extend(all.iter().map(|id| {
            let key = format!("face.{kind}.{}", id.replace(' ', "_"));
            json!({"id": id, "label": lookup(&key).unwrap_or(id)})
        }));
        let value = if value.is_empty() && none.is_some() {
            NONE
        } else {
            value
        }
        .to_owned();
        let field = self.push(path, tr(label), value.into(), Value::Null);
        field["choices"] = choices.into();
        field["strict"] = true.into();
    }

    fn when(&mut self, path: &str) {
        let all: Vec<&str> = TRIGGERS[..7].iter().map(|t| t.0).collect();
        self.pick(path, "face.make.when", "doing", "", &all, Some("face.make.always"));
    }

    fn remove(&mut self, path: &str) {
        let field = self.push("", "", Value::Null, json!({"kind": "button", "icon": "trash-2"}));
        field["buttonLabel"] = tr("face.make.remove").into();
        field["press"] = json!({"emit": path});
    }
}

fn hex(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|c| c.len() == 6 && c.chars().all(|c| c.is_ascii_hexdigit()))
}

const LEVELS: &[(&str, &str)] = &[
    ("gray", "face.make.gray"),
    ("warm", "face.make.warm"),
    ("contrast", "face.make.contrast"),
    ("bright", "face.make.bright"),
    ("edge", "face.make.edge"),
    ("clear", "face.make.clear"),
    ("blur", "face.make.blur"),
    ("dim", "face.make.dim"),
];
const PART: (f64, f64, f64) = (0., 1., 0.01);
const CM: (f64, f64, f64) = (-30., 30., 0.1);
const DEGREES: (f64, f64, f64) = (-180., 180., 1.);
const WHERE: &[&str] = &["face.x", "face.y", "face.z"];
const TURNS: &[&str] = &["face.nod", "face.side", "face.roll"];

fn fields(session: &Session) -> (Vec<Value>, BTreeMap<String, Value>) {
    let art = &session.art;
    let mut out = Fields {
        art,
        list: vec![],
        points: BTreeMap::new(),
        heading: None,
    };
    out.push("name", tr("face.make.name"), session.name.clone().into(), Value::Null);
    if session.raw {
        let text = serde_json::to_string_pretty(art).unwrap_or_default();
        out.push("raw", "look.json", text.into(), json!({"kind": "code"}));
        return (out.list, out.points);
    }
    let count = |key: &str| art[key].as_array().map_or(0, Vec::len);
    let solid = count("parts") > 0 || !art["model"].is_null() || !art["image"].is_null();
    if solid || count("paint") > 0 {
        let usual = if art["on"].is_null() { "eyes" } else { "" };
        out.pick("/on", "face.place", "place", usual, PLACES, None);
    }
    if !bare(art) {
        out.when("/when");
    }
    if solid {
        if let Some(at) = placement(art) {
            out.heading = Some((tr("face.make.placing").into(), false));
            let ranges = [CM, CM, CM, DEGREES, DEGREES, DEGREES];
            out.slider("scale", tr("face.size"), round(at[6] * 100.), (5., 500., 1.), "%");
            for (k, label) in WHERE.iter().chain(TURNS).enumerate() {
                let unit = if k < 3 { " cm" } else { "°" };
                out.slider(PLACED[k], tr(label), at[k], ranges[k], unit);
            }
        }
    }
    if !art["image"].is_null() {
        out.heading = Some((tr("face.make.sheet").into(), true));
        out.number("/frames", "face.make.frames", 1., (1., 64., 1.), "");
        out.number("/fps", "face.make.fps", 12., (1., 60., 1.), "");
    }
    if let Some(variables) = art["variables"].as_object().filter(|v| !v.is_empty()) {
        out.heading = Some((tr("face.make.settings").into(), false));
        for (name, of) in variables {
            let path = format!("/variables/{}/default", name.replace('~', "~0").replace('/', "~1"));
            let mut label = name.replace('_', " ");
            if let Some(first) = label.get(..1).map(str::to_uppercase) {
                label.replace_range(..1, &first);
            }
            if let Some(value) = number(&of["default"]) {
                let (low, high) = (number(&of["min"]).unwrap_or(0.), number(&of["max"]).unwrap_or(1.));
                let step = if high - low > 20. { 1. } else { 0.01 };
                out.slider(&path, &label, value, (low, high, step), "");
            } else {
                out.colour(&path, &label, None);
            }
        }
    }
    let pieces = ["parts", "paint", "bends", "magic"]
        .iter()
        .map(|key| count(key))
        .sum::<usize>();
    let mut left = PIECES;
    for (kind, title) in [
        ("parts", "face.make.part"),
        ("paint", "face.make.paint"),
        ("bends", "face.make.bend"),
        ("magic", "face.make.magic"),
    ] {
        for n in 0..count(kind) {
            if left == 0 {
                break;
            }
            left -= 1;
            let at = format!("/{kind}/{n}");
            let p = |key: &str| format!("{at}/{key}");
            out.heading = Some((format!("{} {}", tr(title), n + 1), pieces > 1));
            match kind {
                "parts" => {
                    out.colour(&p("color"), tr("face.color"), Some("#ffffff"));
                    out.colour(&p("to"), tr("face.make.to"), None);
                    if out.at(&p("size")).is_array() || art[kind][n]["size"].is_null() {
                        let sides = &["face.make.width", "face.make.height", "face.make.depth"];
                        out.point(&p("size"), sides, [1.; 3], (0.1, 15., 0.1), "");
                    } else {
                        out.number(&p("size"), "face.size", 1., (0.1, 15., 0.1), "");
                    }
                    out.point(&p("at"), WHERE, [0.; 3], CM, " cm");
                    out.point(&p("turn"), TURNS, [0.; 3], DEGREES, "°");
                    out.number(&p("sway"), "face.make.sway", 0., (-3., 3., 0.1), " cm");
                    for (key, label, usual) in [
                        ("shine", "face.make.shine", 0.3),
                        ("metal", "face.make.metal", 0.),
                        ("glow", "face.make.glow", 0.),
                        ("fuzz", "face.make.fuzz", 0.),
                        ("clear", "face.make.solid", 1.),
                    ] {
                        out.number(&p(key), label, usual, PART, "");
                    }
                    out.number(&p("around"), "face.make.around", 1., (1., 48., 1.), "");
                    out.number(&p("out"), "face.make.out", 0., (-20., 20., 0.1), " cm");
                    out.check(&p("mirror"), "face.make.mirror");
                }
                "paint" => {
                    if !out.at(&p("on")).is_null() {
                        out.pick(&p("on"), "face.place", "painted", "", PAINTED, None);
                    }
                    let modes = &["tint", "cover", "soften"];
                    out.pick(&p("mode"), "face.make.mode", "mode", "tint", modes, None);
                    out.colour(&p("color"), tr("face.color"), Some("#ffffff"));
                    out.number(&p("strength"), "face.make.strength", 1., PART, "");
                    out.number(&p("soft"), "face.make.soft", 0.15, (0., 8., 0.05), " cm");
                    out.number(&p("width"), "face.make.width", 0., (0., 10., 0.05), " cm");
                    out.check(&p("mirror"), "face.make.mirror");
                }
                "bends" => {
                    out.pick(&p("at"), "face.place", "place", "nose", PLACES, None);
                    out.number(&p("size"), "face.size", 1., (0.45, 3., 0.05), "");
                    let sides = &["face.make.width", "face.make.height"];
                    out.point(&p("reach"), sides, [2., 2., 0.], (0.3, 14., 0.1), " cm");
                    out.point(&p("move"), &WHERE[..2], [0.; 3], (-5., 5., 0.1), " cm");
                    out.when(&p("when"));
                    out.check(&p("mirror"), "face.make.mirror");
                }
                _ => {
                    out.pick(&p("what"), "face.make.what", "effect", "heart", EFFECTS, None);
                    out.pick(&p("from"), "face.place", "place", "mouth", PLACES, None);
                    out.when(&p("when"));
                    out.colour(&p("color"), tr("face.color"), Some("#ffffff"));
                    for k in 0..art[kind][n]["colors"].as_array().map_or(0, Vec::len).min(6) {
                        let label = format!("{} {}", tr("face.color"), k + 1);
                        out.colour(&format!("{at}/colors/{k}"), &label, None);
                    }
                    for (key, label, usual, range, unit) in [
                        ("rate", "face.make.rate", 6., (0.2, 40., 0.1), ""),
                        ("size", "face.size", 1.5, (0.2, 12., 0.1), " cm"),
                        ("speed", "face.make.speed", 8., (0., 60., 0.5), " cm/s"),
                        ("life", "face.make.life", 1.6, (0.2, 8., 0.1), " s"),
                        ("fall", "face.make.fall", 0., (-40., 60., 1.), ""),
                        ("spread", "face.make.spread", 40., (0., 180., 1.), "°"),
                        ("angle", "face.angle", 0., DEGREES, "°"),
                    ] {
                        out.number(&p(key), label, usual, range, unit);
                    }
                    out.check(&p("mirror"), "face.make.mirror");
                }
            }
            out.remove(&at);
        }
    }
    for (kind, title, knobs) in [
        (
            "tone",
            "face.make.tone",
            &[
                ("gray", 0.),
                ("warm", -1.),
                ("contrast", -1.),
                ("bright", -1.),
                ("edge", 0.),
            ][..],
        ),
        (
            "behind",
            "face.make.behind",
            &[("clear", 0.), ("blur", 0.), ("dim", 0.), ("gray", 0.)][..],
        ),
    ] {
        if art[kind].is_object() {
            out.heading = Some((tr(title).into(), pieces > 0));
            for (key, low) in knobs {
                let label = LEVELS.iter().find(|l| l.0 == *key).map_or("", |l| l.1);
                out.number(&format!("/{kind}/{key}"), label, 0., (*low, 1., 0.01), "");
            }
            out.remove(&format!("/{kind}"));
        }
    }
    (out.list, out.points)
}

fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() < 0.0005,
        _ => a == b,
    }
}

fn set(art: &mut Value, path: &str, value: Value, points: &BTreeMap<String, Value>) {
    let Some((of, key)) = path.rsplit_once('/') else { return };
    if art.pointer(of).is_none_or(Value::is_null) {
        let Some((above, name)) = of.rsplit_once('/') else {
            return;
        };
        let (Some(usual), Some(above)) = (points.get(of), art.pointer_mut(above)) else {
            return;
        };
        above[name] = usual.clone();
    }
    match art.pointer_mut(of) {
        Some(Value::Array(list)) => {
            if let Some(slot) = key.parse::<usize>().ok().and_then(|n| list.get_mut(n)) {
                *slot = value;
            }
        }
        Some(Value::Object(map)) => {
            let key = key.replace("~1", "/").replace("~0", "~");
            if value == "" || value == NONE {
                map.shift_remove(&key);
            } else {
                map.insert(key, value);
            }
        }
        _ => {}
    }
}

impl Session {
    /// Takes what was changed in the form. Whether something else in it changed with that.
    fn apply(&mut self, fields: &Value) -> Result<bool, String> {
        let mut moved = placement(&self.art);
        let (mut placed, mut seated) = (false, false);
        for (key, value) in fields.as_object().into_iter().flatten() {
            if self.shown.get(key).is_none_or(|had| same(had, value)) {
                continue;
            }
            if key == "raw" {
                let art: Value = serde_json::from_str(value.as_str().unwrap_or_default())
                    .map_err(|why| trf("face.make.json", &[("why", &why.to_string())]))?;
                if !art.is_object() || art.to_string().len() > MAX_ART {
                    return Err(tr("face.art").into());
                }
                self.art = art;
            } else if key == "name" {
                self.name = value.as_str().unwrap_or_default().trim().to_owned();
            } else if key.starts_with('/') {
                let mut value = value.clone();
                if let Some(colour) = value.as_str().filter(|text| text.len() == 9 && text.starts_with('#')) {
                    value = colour[..7].into();
                }
                set(&mut self.art, key, value, &self.points);
                seated |= key == "/on";
            } else if let (Some(at), Some(value)) = (PLACED.iter().position(|name| name == key), value.as_f64()) {
                if let Some(moved) = moved.as_mut() {
                    moved[at] = if at == 6 { (value / 100.).clamp(0.01, 5.) } else { value };
                    placed = true;
                }
            }
            self.shown.insert(key.clone(), value.clone());
            self.touched = true;
        }
        if let (true, Some(size)) = (seated, self.size) {
            seat(&mut self.art, size);
            return Ok(true);
        }
        if let (true, Some(moved)) = (placed, moved) {
            place(&mut self.art, moved);
        }
        Ok(false)
    }

    /// Not waited for on the disk, as it comes with every change: a crash of Streamerz loses nothing, and that is enough.
    fn note(&self) -> Result<(), String> {
        if !self.touched {
            return Ok(());
        }
        #[derive(serde::Serialize)]
        struct Note<'a> {
            art: &'a Value,
            name: &'a str,
            from: Option<&'a str>,
        }
        let note = Note {
            art: &self.art,
            name: &self.name,
            from: self.from.as_deref(),
        };
        let bytes = serde_json::to_vec(&note).map_err(|e| e.to_string())?;
        let mut file = fs::File::create(self.draft.0.join(NOTE)).map_err(io)?;
        std::io::Write::write_all(&mut file, &bytes).map_err(io)
    }

    /// The layer the add-on draws. One with a file is read from the draft's folder.
    fn layer(&self) -> Result<Option<Value>, String> {
        if bare(&self.art) {
            return Ok(None);
        }
        let key = self.from.as_ref().map_or("draft".into(), |name| format!("own:{name}"));
        let text = self.art.to_string();
        if self.file.is_none() {
            return Ok(Some(json!({"art": text, "key": key})));
        }
        // Read back at once and thrown away with the draft: nothing here has to outlive a crash.
        let path = self.draft.0.join("look.json");
        std::io::Write::write_all(&mut fs::File::create(&path).map_err(io)?, text.as_bytes()).map_err(io)?;
        Ok(Some(json!({"design": path, "key": key})))
    }

    /// The whole page of the editor.
    fn model(&mut self) -> Value {
        let (fields, points) = fields(self);
        self.points = points;
        self.shown = fields
            .iter()
            .filter_map(|field| Some((field["key"].as_str()?.to_owned(), field["value"].clone())))
            .collect();
        let model = !self.art["model"].is_null();
        let mut add: Vec<&str> = vec!["magic", "bends", "parts", "paint", "tone", "behind"];
        add.retain(|kind| match *kind {
            "parts" | "paint" => !model,
            "tone" | "behind" => self.art[*kind].is_null(),
            _ => true,
        });
        let add: Vec<Value> = add
            .iter()
            .map(|kind| json!({"id": kind, "label": lookup(&format!("face.make.add.{kind}")).unwrap_or(kind)}))
            .collect();
        json!({"form": {"fields": fields, "tall": "free", "json": false}, "raw": self.raw, "add": add, "file": self.file,
            "blank": bare(&self.art) && self.file.is_none() && !self.raw, "moves": self.shown.contains_key("x"),
            "editing": self.from.is_some()})
    }

    /// A model or a picture takes the place of the one there. What else the look has stays.
    fn open(&mut self, path: &Path) -> Result<(), String> {
        let stem = path.file_stem().and_then(|n| n.to_str()).unwrap_or_default();
        let ext = path
            .extension()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_lowercase();
        let kind = match ext.as_str() {
            "glb" => "model",
            "png" | "jpg" | "jpeg" => "image",
            _ => return Err(tr("face.make.unknown").into()),
        };
        let meta = fs::metadata(path).map_err(io)?;
        if !meta.is_file() {
            return Err(tr("face.make.unknown").into());
        }
        if meta.len() > MAX_ASSET as u64 {
            return Err(trf("face.make.heavy", &[("size", "8")]));
        }
        let (data, size) = measured(&format!("a.{ext}"), fs::read(path).map_err(io)?)?;
        if data.len() > MAX_ASSET {
            return Err(trf("face.make.heavy", &[("size", "8")]));
        }
        let clean: String = stem
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' { c } else { ' ' })
            .collect();
        let words: Vec<&str> = clean.split_whitespace().collect();
        let mut name: String = words.join(" ").chars().take(32).collect();
        if let Some(first) = name.chars().next().filter(|c| c.is_lowercase()) {
            name.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
        }
        if name.is_empty() {
            name = tr("face.make.mine").into();
        }
        let saved = self.from.as_deref().and_then(|name| directory(name).ok());
        let taken = |file: &str| {
            BUILT_IN.contains(&file)
                || self.draft.0.join(file).exists()
                || saved.as_ref().is_some_and(|dir| dir.join(file).exists())
        };
        let slug = name.to_lowercase().replace(' ', "-");
        let mut file = format!("{slug}.{ext}");
        let mut n = 2;
        while taken(&file) {
            file = format!("{slug}-{n}.{ext}");
            n += 1;
        }
        std::io::Write::write_all(&mut fs::File::create(self.draft.0.join(&file)).map_err(io)?, &data).map_err(io)?;
        let fresh = self.file.is_none() && bare(&self.art);
        let art = self.art.as_object_mut().unwrap();
        for key in ["model", "image", "frames", "fps"] {
            art.shift_remove(key);
        }
        if kind == "model" {
            // The format has a model alone in its look.
            art.shift_remove("parts");
            art.shift_remove("paint");
        }
        art.insert(kind.into(), file.clone().into());
        if fresh {
            art.insert("on".into(), model::place_for(stem).into());
            art.insert("fit".into(), true.into());
            self.name = free(&name);
        }
        if let Some(size) = size {
            seat(&mut self.art, size);
        }
        if let Some(old) = self.file.replace(file) {
            let _ = fs::remove_file(self.draft.0.join(old));
        }
        self.size = size;
        self.raw = false;
        self.touched = true;
        Ok(())
    }
}

/// The name itself, or with the first number that no look has yet.
fn free(name: &str) -> String {
    let all: Vec<String> = own().iter().map(|name| name.to_lowercase()).collect();
    let taken = |name: &str| {
        let plain = name.to_lowercase();
        all.contains(&plain) || IDS.contains(&plain.replace([' ', '-'], "_").as_str())
    };
    std::iter::once(name.to_owned())
        .chain((2..).map(|n| format!("{name} {n}")))
        .find(|name| !taken(name))
        .unwrap()
}

/// Drafts a crash left behind.
fn sweep() {
    for entry in fs::read_dir(folder()).into_iter().flatten().flatten() {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > Duration::from_secs(3600)));
        let draft = entry.file_name().to_string_lossy().starts_with(".draft-");
        if draft && old && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

async fn start(engine: &Rc<Engine>, req: &Value) -> Result<(), String> {
    let id = req["look"].as_str().unwrap_or_default();
    SESSION.with_borrow_mut(|session| *session = None);
    sweep();
    let mut session = Session {
        draft: Draft::new()?,
        art: json!({"on": "forehead", "fit": true}),
        name: free(tr("face.make.mine")),
        from: None,
        file: None,
        size: None,
        raw: false,
        touched: false,
        shown: BTreeMap::new(),
        points: BTreeMap::new(),
    };
    if !id.is_empty() {
        let id = find_look(id)?;
        let (art, attached) = match id.strip_prefix("own:") {
            Some(name) => read_parts(name, true)?,
            None => {
                let look = Box::pin(super::super::request(engine, &json!({"op": "read", "look": id}))).await?;
                (look["art"].clone(), None)
            }
        };
        if !art.is_object() {
            return Err(tr("face.make.unread").into());
        }
        session.art = art;
        if let Some((file, data)) = attached {
            std::io::Write::write_all(&mut fs::File::create(session.draft.0.join(&file)).map_err(io)?, &data)
                .map_err(io)?;
            session.size = sides_of(&file, &data);
            session.file = Some(file);
        }
        match id.strip_prefix("own:") {
            Some(name) if req["copy"] != true => {
                session.name = name.into();
                // A look kept as a single file (from before) becomes a folder under a name of its own.
                if path(name)?.is_some() {
                    session.from = Some(name.into());
                } else {
                    session.name = free(name);
                }
            }
            Some(name) => session.name = free(name),
            None => session.name = free(&look_name(&id)),
        }
    }
    SESSION.with_borrow_mut(|slot| *slot = Some(session));
    Ok(())
}

/// What a shared file holds, as the question the window asks before it is opened. A request never waits for a person:
/// the window's pipe takes one at a time.
fn holds(path: &Path) -> Result<String, String> {
    let look = unpack(path)?;
    let mut holds = vec![tr("face.make.shared.look").to_owned()];
    if let Some((file, data)) = &look.file {
        let size = format!(
            "{} MB",
            crate::fmt::shown_decimal((data.len() as f64 / 1048576.).max(0.1), 1)
        );
        holds.push(format!("{file} ({size})"));
    }
    Ok(trf(
        "face.make.shared.ask",
        &[("name", &look.name), ("holds", &holds.join(", "))],
    ))
}

/// A look somebody shared opens as one being made: only Save keeps it.
fn shared(path: &Path) -> Result<(), String> {
    let look = unpack(path)?;
    let draft = Draft::new()?;
    let mut session = Session {
        art: look.art,
        name: free(&look.name),
        from: None,
        file: None,
        size: None,
        raw: false,
        touched: true,
        shown: BTreeMap::new(),
        points: BTreeMap::new(),
        draft,
    };
    if let Some((file, data)) = look.file {
        std::io::Write::write_all(&mut fs::File::create(session.draft.0.join(&file)).map_err(io)?, &data)
            .map_err(io)?;
        session.size = sides_of(&file, &data);
        session.file = Some(file);
    }
    SESSION.with_borrow_mut(|slot| *slot = Some(session));
    Ok(())
}

/// The draft on the drawn head, with every expression it waits for.
async fn picture(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let (layer, doing) = with(|session| {
        let mut doing = BTreeSet::new();
        let art = &session.art;
        let pieces = ["bends", "magic"]
            .iter()
            .flat_map(|key| art[*key].as_array().into_iter().flatten());
        for when in pieces.map(|piece| &piece["when"]).chain([&art["when"]]) {
            if let Some(when) = when.as_str().filter(|when| TRIGGERS[..7].iter().any(|t| t.0 == *when)) {
                doing.insert(when.to_owned());
            }
        }
        Ok((session.layer()?, doing.into_iter().collect::<Vec<_>>().join(",")))
    })?;
    let mut pose = json!({"doing": doing});
    for key in ["turn", "tilt"] {
        if let Some(n) = number(&req["pose"][key]) {
            pose[key] = (n.round() as i64).into();
        }
    }
    let (port, id) = local(engine, "")?;
    let (png, _) = tokio::time::timeout(WAIT, drawn(&*port, &id, &pose, layer.into_iter().collect()))
        .await
        .map_err(|_| tr("face.make.slow"))??;
    Ok(STANDARD.encode(png).into())
}

/// The layer of the draft, for the window's own camera view.
pub(in crate::core::face) fn layer() -> Result<Option<Value>, String> {
    with(|session| session.layer())
}

async fn save(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let (port, id) = local(engine, "")?;
    let (draft, name, from, art, text) = with(|session| {
        if bare(&session.art) {
            return Err(tr("face.make.empty").into());
        }
        let name = named(&session.name)?.to_owned();
        let lower = name.to_lowercase();
        let renamed = session.from.as_ref().is_none_or(|from| from.to_lowercase() != lower);
        if renamed && own().iter().any(|own| own.to_lowercase() == lower) {
            return Err(trf("face.make.taken", &[("name", &name)]));
        }
        // Only the letters' case: the folder keeps the name it has.
        let name = if renamed { name } else { session.from.clone().unwrap() };
        free_name(&name)?;
        let text = session.art.to_string();
        fileio::write_atomic(&session.draft.0.join("look.json"), text.as_bytes()).map_err(io)?;
        session.note()?;
        Ok((
            session.draft.0.clone(),
            name,
            session.from.clone(),
            session.art.clone(),
            text,
        ))
    })?;
    let same = from.as_deref() == Some(name.as_str());
    // Kept by the session until it is saved: a refused one is still there to be changed.
    let draft = std::mem::ManuallyDrop::new(Draft(draft));
    tokio::time::timeout(WAIT, keep(&*port, &id, &Value::Null, &draft, &name, &art, &text, !same))
        .await
        .map_err(|_| tr("face.make.slow"))??;
    SESSION.with_borrow_mut(|session| *session = None);
    let look = format!("own:{name}");
    // On stream already: viewers get the new one, as it was adjusted there.
    let worn = from.as_ref().and_then(|from| {
        let key = format!("own:{from}");
        state(|state| {
            let on = state.on.get(&(state.connection.clone(), state.camera.clone()))?;
            on.layers.iter().find(|layer| key_of(layer) == key).map(view)
        })
    });
    let mut ask = worn.clone().unwrap_or_else(|| json!({}));
    if worn.is_some() || req["use"] == true {
        let (connection, camera) = state(|state| (state.connection.clone(), state.camera.clone()));
        for key in ["key", "name", "secondsLeft"] {
            ask.as_object_mut().unwrap().remove(key);
        }
        ask["op"] = "add".into();
        ask["look"] = look.clone().into();
        ask["connectionId"] = connection.into();
        ask["camera"] = camera.into();
        let put_on = Box::pin(super::super::request(engine, &ask)).await;
        if !same {
            if let (Some(from), true) = (&from, worn.is_some()) {
                ask["op"] = "remove".into();
                ask["key"] = format!("own:{from}").into();
                let _ = Box::pin(super::super::request(engine, &ask)).await;
            }
        }
        put_on?;
    }
    if let (Some(from), false) = (from, same) {
        remove(&from)?;
        crate::host::changed();
    }
    Ok(json!({"saved": look}))
}

/// Only reached from the inherited window pipe.
pub async fn window(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let op = req["op"].as_str().unwrap_or_default();
    let path = PathBuf::from(req["path"].as_str().unwrap_or_default());
    let given = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(crate::package::EXTENSION));
    let mut wrong = Value::Null;
    if given && req["agreed"] != true && matches!(op, "open" | "file") {
        match holds(&path) {
            Ok(ask) => return Ok(json!({"ask": ask, "op": op, "path": req["path"]})),
            Err(why) if op == "file" => return Err(why),
            Err(why) => wrong = why.into(),
        }
    }
    match op {
        "close" => {
            SESSION.with_borrow_mut(|session| *session = None);
            return Ok(json!({}));
        }
        // A look that can't be read leaves the start of a new one, with the reason beside it.
        "open" => {
            if let Err(why) = start(engine, req).await {
                if req["look"].as_str().unwrap_or_default().is_empty() {
                    return Err(why);
                }
                wrong = why.into();
                start(engine, &json!({})).await?;
            }
        }
        _ => {}
    }
    let mut out = json!({});
    let changed = if matches!(op, "open" | "resume") {
        true
    } else {
        // What is wrong with a text being typed is said beside it, and what was there stays.
        match with(|session| session.apply(&req["fields"])) {
            Ok(changed) => changed,
            Err(why) if op == "change" => return Ok(json!({"problem": why})),
            Err(why) => return Err(why),
        }
    };
    let built = match op {
        "open" => {
            // One dropped on the gallery. A file that is refused leaves the start of a new look.
            let opened = match () {
                _ if req["path"].is_null() || !wrong.is_null() => Ok(()),
                _ if given => shared(&path),
                _ => with(|session| session.open(&path)),
            };
            if let Err(why) = opened {
                wrong = why.into();
            }
            true
        }
        "resume" => true,
        "change" => false,
        "file" => {
            if given {
                shared(&path)?;
            } else {
                with(|session| session.open(&path))?;
            }
            true
        }
        "raw" => {
            with(|session| {
                session.raw = req["on"] == true;
                Ok(())
            })?;
            true
        }
        "add" => {
            let (kind, new) = match req["what"].as_str().unwrap_or_default() {
                "parts" => (
                    "parts",
                    json!({"shape": "ball", "size": [1.5, 1.5, 1.5], "at": [0, 9.5, 4.5], "color": "#e9af51", "shine": 0.7}),
                ),
                "paint" => ("paint", json!({"on": "lips", "color": "#c4203f", "strength": 0.7})),
                "bends" => (
                    "bends",
                    json!({"at": "eye", "reach": [3.2, 2.6], "size": 1.35, "mirror": true}),
                ),
                "magic" => (
                    "magic",
                    json!({"what": "heart", "from": "cheek", "mirror": true, "color": "#ff4f8b"}),
                ),
                "tone" => ("tone", json!({"warm": 0.3})),
                "behind" => ("behind", json!({"blur": 0.7})),
                _ => return Err(tr("face.what").into()),
            };
            with(|session| {
                if matches!(kind, "tone" | "behind") {
                    session.art[kind] = new;
                } else if let Some(list) = session.art[kind].as_array_mut() {
                    list.push(new);
                } else {
                    session.art[kind] = json!([new]);
                }
                session.touched = true;
                Ok(())
            })?;
            true
        }
        "remove" => {
            let path = req["at"].as_str().unwrap_or_default().to_owned();
            with(|session| {
                let (of, key) = path.rsplit_once('/').ok_or(tr("face.what"))?;
                match session.art.pointer_mut(of) {
                    Some(Value::Array(list)) => {
                        if let Some(at) = key.parse::<usize>().ok().filter(|at| *at < list.len()) {
                            list.remove(at);
                        }
                    }
                    Some(Value::Object(map)) => {
                        map.shift_remove(key);
                    }
                    _ => {}
                }
                session.touched = true;
                Ok(())
            })?;
            true
        }
        "save" => return save(engine, req).await,
        _ => return Err(tr("face.what").into()),
    };
    with(|session| session.note())?;
    if built {
        out = with(|session| Ok(session.model()))?;
    } else if changed {
        // Another place: the numbers of the new one go in the sliders.
        out["values"] = with(|session| {
            let at = placement(&session.art).unwrap_or([0., 0., 0., 0., 0., 0., 1.]);
            let mut values = json!({});
            for (k, name) in PLACED.iter().enumerate() {
                let value: Value = round(if k == 6 { at[k] * 100. } else { at[k] }).into();
                session.shown.insert((*name).into(), value.clone());
                values[*name] = value;
            }
            Ok(values)
        })?;
    }
    // On the camera the window sees it for itself.
    if req["camera"] != true {
        match picture(engine, req).await {
            Ok(image) => out["image"] = image,
            Err(why) => out["problem"] = why.into(),
        }
    }
    if !wrong.is_null() {
        out["problem"] = wrong;
    }
    Ok(out)
}

/// As if Streamerz had stopped right there: the draft is only on disk.
#[cfg(test)]
pub fn crash() {
    SESSION.with_borrow_mut(|session| std::mem::forget(session.take()));
    recover();
}
