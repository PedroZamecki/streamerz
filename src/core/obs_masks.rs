//! HUD cutouts: a region of one OBS source (a minimap, a health bar, a facecam) cut out and placed on
//! another scene, often the vertical one. Everything here is plain data and OBS requests: no toolkit,
//! no picture of any source.
//!
//! The source the streamer picks (the master) is never changed: no filter is added to it, none is
//! changed or removed, and it is never muted or hidden. The cutout lives on an owned carrier:
//!
//! - a hidden `source-clone` of the master (audio off) with a crop filter and a mask filter, when the
//!   Source Clone plugin is there. The mask is Advanced Masks when its filter answers with the fields
//!   this adapter sets, else the built-in image mask with an alpha PNG made here;
//! - else an owned helper scene that shows the master at 1:1, shifted so the region starts at its
//!   origin, with the crop and image mask filters on the helper scene only;
//! - else, for a plain rectangle, a second scene item of the master with its own item crop.
//!
//! Every object created is recorded (a receipt) before the next one, so a failure unwinds them in
//! reverse order and a later Remove takes away exactly what was made, never anything found by name.

use crate::i18n::tr;
use crate::ports::ObsPort;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The plugin and built-in kinds a cutout uses.
pub const CLONE_KIND: &str = "source-clone";
pub const ADVANCED_FAMILY: &str = "advanced_masks_filter";
pub const CROP_KIND: &str = "crop_filter";
pub const MASK_KIND: &str = "mask_filter_v2";

/// OBS advertises both versions in registration order. Use the same adapter for probing and writing.
pub fn advanced_kind(kinds: &[String]) -> Option<&String> {
    kinds
        .iter()
        .find(|k| *k == "advanced_masks_filter_v2")
        .or_else(|| kinds.iter().find(|k| *k == ADVANCED_FAMILY))
}

/// Largest mask made, either side: OBS sources bigger than 8K are not supported for a cutout.
const MASK_MAX: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

/// Integer half-open bounds in source pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxF {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionPreset {
    Champion,
    Abilities,
    Hotbar,
    MinimapBr,
    MinimapTl,
    HealthBl,
    KillfeedTr,
    FaceCircle,
    FaceRound,
    Custom,
}

pub const REGION_PRESETS: [RegionPreset; 10] = [
    RegionPreset::Champion,
    RegionPreset::Abilities,
    RegionPreset::Hotbar,
    RegionPreset::MinimapBr,
    RegionPreset::MinimapTl,
    RegionPreset::HealthBl,
    RegionPreset::KillfeedTr,
    RegionPreset::FaceCircle,
    RegionPreset::FaceRound,
    RegionPreset::Custom,
];

impl RegionPreset {
    /// Where it starts, in fractions of the source's width and height.
    fn fractions(self) -> (f64, f64, f64, f64) {
        match self {
            // Starting points at the default HUD scale. The user can adjust all four edges.
            Self::Champion => (547.0 / 1920.0, 949.0 / 1080.0, 98.0 / 1920.0, 98.0 / 1080.0),
            Self::Abilities => (675.0 / 1920.0, 932.0 / 1080.0, 440.0 / 1920.0, 146.0 / 1080.0),
            Self::Hotbar => (687.0 / 1920.0, 1013.0 / 1080.0, 546.0 / 1920.0, 67.0 / 1080.0),
            Self::MinimapBr => (0.78, 0.62, 0.20, 0.36),
            Self::MinimapTl => (0.02, 0.02, 0.20, 0.36),
            Self::HealthBl => (0.02, 0.80, 0.36, 0.18),
            Self::KillfeedTr => (0.62, 0.02, 0.36, 0.22),
            Self::FaceCircle => (0.25, 0.05, 0.50, 0.90),
            Self::FaceRound => (0.10, 0.10, 0.80, 0.80),
            Self::Custom => (0.0, 0.0, 1.0, 1.0),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Champion => "cutout.region.champion",
            Self::Abilities => "cutout.region.abilities",
            Self::Hotbar => "cutout.region.hotbar",
            Self::MinimapBr => "cutout.region.minimap_br",
            Self::MinimapTl => "cutout.region.minimap_tl",
            Self::HealthBl => "cutout.region.health_bl",
            Self::KillfeedTr => "cutout.region.killfeed_tr",
            Self::FaceCircle => "cutout.region.face_circle",
            Self::FaceRound => "cutout.region.face_round",
            Self::Custom => "cutout.region.custom",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Champion => "champion",
            Self::Abilities => "abilities",
            Self::Hotbar => "hotbar",
            Self::MinimapBr => "minimap_br",
            Self::MinimapTl => "minimap_tl",
            Self::HealthBl => "health_bl",
            Self::KillfeedTr => "killfeed_tr",
            Self::FaceCircle => "face_circle",
            Self::FaceRound => "face_round",
            Self::Custom => "custom",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    Rectangle,
    Rounded,
    Circle,
    Ellipse,
    Image,
}

pub const SHAPES: [ShapeKind; 5] = [
    ShapeKind::Rectangle,
    ShapeKind::Rounded,
    ShapeKind::Circle,
    ShapeKind::Ellipse,
    ShapeKind::Image,
];

impl ShapeKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Rectangle => "cutout.rectangle",
            Self::Rounded => "cutout.rounded",
            Self::Circle => "cutout.circle",
            Self::Ellipse => "cutout.ellipse",
            Self::Image => "cutout.image",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            Self::Rounded => "rounded",
            Self::Circle => "circle",
            Self::Ellipse => "ellipse",
            Self::Image => "image",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Shape {
    pub kind: ShapeKind,
    pub radius_px: u32,
    pub feather_px: u32,
    pub asset_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Auto,
    Advanced,
    Builtin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementPreset {
    TopBanner,
    BottomDock,
    FloatingCorner,
    SplitCamGame,
    Custom,
}

pub const PLACEMENTS: [PlacementPreset; 5] = [
    PlacementPreset::TopBanner,
    PlacementPreset::BottomDock,
    PlacementPreset::FloatingCorner,
    PlacementPreset::SplitCamGame,
    PlacementPreset::Custom,
];

impl PlacementPreset {
    pub fn key(self) -> &'static str {
        match self {
            Self::TopBanner => "cutout.place.top_banner",
            Self::BottomDock => "cutout.place.bottom_dock",
            Self::FloatingCorner => "cutout.place.floating_corner",
            Self::SplitCamGame => "cutout.place.split_cam_game",
            Self::Custom => "cutout.place.custom",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::TopBanner => "top_banner",
            Self::BottomDock => "bottom_dock",
            Self::FloatingCorner => "floating_corner",
            Self::SplitCamGame => "split_cam_game",
            Self::Custom => "custom",
        }
    }
    /// The slot (fractions of the target) and where the cutout sits in it.
    fn slot(self, camera: bool) -> Option<((f64, f64, f64, f64), Anchor)> {
        Some(match self {
            Self::TopBanner => ((0.04, 0.04, 0.92, 0.22), Anchor::Tc),
            Self::BottomDock => ((0.04, 0.74, 0.92, 0.22), Anchor::Bc),
            Self::FloatingCorner => ((0.66, 0.04, 0.30, 0.30), Anchor::Tr),
            Self::SplitCamGame if camera => ((0.04, 0.04, 0.92, 0.30), Anchor::Mc),
            Self::SplitCamGame => ((0.04, 0.36, 0.92, 0.60), Anchor::Mc),
            Self::Custom => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Anchor {
    Tl,
    Tc,
    Tr,
    Ml,
    Mc,
    Mr,
    Bl,
    Bc,
    Br,
}

impl Anchor {
    /// Fraction of the free room left of and above the box: 0, a half or all of it.
    fn weights(self) -> (f64, f64) {
        let x = match self {
            Self::Tl | Self::Ml | Self::Bl => 0.0,
            Self::Tc | Self::Mc | Self::Bc => 0.5,
            Self::Tr | Self::Mr | Self::Br => 1.0,
        };
        let y = match self {
            Self::Tl | Self::Tc | Self::Tr => 0.0,
            Self::Ml | Self::Mc | Self::Mr => 0.5,
            Self::Bl | Self::Bc | Self::Br => 1.0,
        };
        (x, y)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recipe {
    pub source_size: Size,
    pub region_preset: RegionPreset,
    pub region: Region,
    pub shape: Shape,
    pub backend: Backend,
    pub target_size: Size,
    pub placement_preset: PlacementPreset,
    pub anchor: Anchor,
    pub placement: BoxF,
    pub keep_ratio: bool,
}

/// One edge in pixels: nearest, ties upward, inside the source.
fn edge(fraction: f64, size: u32) -> u32 {
    ((fraction * f64::from(size) + 0.5).floor().max(0.0) as u32).min(size)
}

/// A preset's region on a source of this size. Each edge is rounded on its own; the circle keeps the
/// biggest square centred in its box.
pub fn preset_region(preset: RegionPreset, size: Size) -> Region {
    let (fx, fy, fw, fh) = preset.fractions();
    let (left, right) = (edge(fx, size.width), edge(fx + fw, size.width));
    let (top, bottom) = (edge(fy, size.height), edge(fy + fh, size.height));
    let mut region = Region {
        x: left,
        y: top,
        width: right.saturating_sub(left).max(1),
        height: bottom.saturating_sub(top).max(1),
    };
    if matches!(preset, RegionPreset::FaceCircle | RegionPreset::Champion) {
        region.square();
    }
    region
}

impl Region {
    pub fn square(&mut self) {
        let side = self.width.min(self.height);
        self.x = self.x.saturating_add((self.width - side) / 2);
        self.y = self.y.saturating_add((self.height - side) / 2);
        self.width = side;
        self.height = side;
    }
}

/// Start with a shape that fits the HUD element. The mask remains editable on the clone.
pub fn preset_shape(preset: RegionPreset, region: Region) -> Shape {
    let kind = match preset {
        RegionPreset::FaceCircle | RegionPreset::Champion => ShapeKind::Circle,
        RegionPreset::FaceRound | RegionPreset::Hotbar | RegionPreset::Abilities => ShapeKind::Rounded,
        _ => ShapeKind::Rectangle,
    };
    shape_for(kind, region)
}

pub fn shape_for(kind: ShapeKind, region: Region) -> Shape {
    let shorter = region.width.min(region.height);
    Shape {
        kind,
        radius_px: if kind == ShapeKind::Rounded {
            (f64::from(shorter) * 0.1).round() as u32
        } else {
            0
        },
        feather_px: 0,
        asset_id: None,
    }
}

/// Where a cutout of `region` goes on the target: scaled once, uniformly, to fit the preset's slot and
/// anchored in it. A custom placement keeps `current`.
pub fn place(
    preset: PlacementPreset,
    anchor: Anchor,
    region: Region,
    target: Size,
    camera: bool,
    current: BoxF,
) -> BoxF {
    let Some(((sx, sy, sw, sh), default_anchor)) = preset.slot(camera) else {
        return current;
    };
    let anchor = if preset == PlacementPreset::FloatingCorner {
        anchor
    } else {
        default_anchor
    };
    let (tw, th) = (f64::from(target.width), f64::from(target.height));
    let (slot_x, slot_y, slot_w, slot_h) = (sx * tw, sy * th, sw * tw, sh * th);
    let (w, h) = (f64::from(region.width), f64::from(region.height));
    let scale = (slot_w / w).min(slot_h / h);
    let (width, height) = (w * scale, h * scale);
    let (ax, ay) = anchor.weights();
    BoxF {
        x: round3(slot_x + (slot_w - width) * ax),
        y: round3(slot_y + (slot_h - height) * ay),
        width: round3(width),
        height: round3(height),
    }
}

fn round3(n: f64) -> f64 {
    (n * 1000.0).round() / 1000.0
}

/// A complete first recipe for a source and target: a preset region and placement.
pub fn new_recipe(
    source: Size,
    target: Size,
    preset: RegionPreset,
    placement: PlacementPreset,
    camera: bool,
) -> Recipe {
    let region = preset_region(preset, source);
    let anchor = Anchor::Tr;
    let full = BoxF {
        x: 0.0,
        y: 0.0,
        width: f64::from(target.width),
        height: f64::from(target.height),
    };
    Recipe {
        source_size: source,
        region_preset: preset,
        region,
        shape: preset_shape(preset, region),
        backend: Backend::Auto,
        target_size: target,
        placement_preset: placement,
        anchor,
        placement: place(placement, anchor, region, target, camera, full),
        keep_ratio: true,
    }
}

/// Why a recipe can't be used (a locale key), if it can't.
pub fn validate(recipe: &Recipe) -> Result<(), &'static str> {
    let (s, r) = (recipe.source_size, recipe.region);
    if s.width == 0 || s.height == 0 || s.width > MASK_MAX || s.height > MASK_MAX {
        return Err("cutout.bad_region");
    }
    if r.width == 0
        || r.height == 0
        || u64::from(r.x) + u64::from(r.width) > u64::from(s.width)
        || u64::from(r.y) + u64::from(r.height) > u64::from(s.height)
    {
        return Err("cutout.bad_region");
    }
    let shorter = r.width.min(r.height);
    let shape = &recipe.shape;
    if shape.radius_px > shorter / 2 || shape.feather_px > shorter / 2 {
        return Err("cutout.bad_shape");
    }
    if shape.kind == ShapeKind::Circle && r.width != r.height {
        return Err("cutout.bad_circle");
    }
    if (shape.kind == ShapeKind::Image) != shape.asset_id.as_deref().is_some_and(|a| !a.is_empty()) {
        return Err("cutout.bad_asset");
    }
    let t = recipe.target_size;
    let p = recipe.placement;
    if t.width == 0 || t.height == 0 {
        return Err("cutout.target_changed");
    }
    if ![p.x, p.y, p.width, p.height].iter().all(|n| n.is_finite()) || p.width <= 0.0 || p.height <= 0.0 {
        return Err("cutout.bad_placement");
    }
    // Not entirely off the target.
    if p.x + p.width <= 0.0 || p.y + p.height <= 0.0 || p.x >= f64::from(t.width) || p.y >= f64::from(t.height) {
        return Err("cutout.bad_placement");
    }
    Ok(())
}

/// A profile saved on another source size, fitted to this one: each edge scaled once. Notes say what
/// the streamer should look at (a different aspect).
pub fn rescale(saved: &Recipe, source: Size, target: Size) -> (Recipe, Vec<&'static str>) {
    let mut notes = Vec::new();
    let mut recipe = saved.clone();
    let (from, to) = (saved.source_size, source);
    if u64::from(from.width) * u64::from(to.height) != u64::from(from.height) * u64::from(to.width) {
        notes.push("cutout.aspect_changed");
    }
    let sx = |v: u32| edge(f64::from(v) / f64::from(from.width.max(1)), to.width);
    let sy = |v: u32| edge(f64::from(v) / f64::from(from.height.max(1)), to.height);
    let r = saved.region;
    let (left, right) = (sx(r.x), sx(r.x + r.width));
    let (top, bottom) = (sy(r.y), sy(r.y + r.height));
    recipe.region = Region {
        x: left,
        y: top,
        width: right.saturating_sub(left).max(1),
        height: bottom.saturating_sub(top).max(1),
    };
    if recipe.shape.kind == ShapeKind::Circle {
        recipe.region.square();
    }
    let scale = f64::from(recipe.region.width.min(recipe.region.height)) / f64::from(r.width.min(r.height).max(1));
    recipe.shape.radius_px = (f64::from(recipe.shape.radius_px) * scale).round() as u32;
    recipe.shape.feather_px = (f64::from(recipe.shape.feather_px) * scale).round() as u32;
    let half = recipe.region.width.min(recipe.region.height) / 2;
    recipe.shape.radius_px = recipe.shape.radius_px.min(half);
    recipe.shape.feather_px = recipe.shape.feather_px.min(half);
    recipe.source_size = source;
    if saved.target_size != target {
        let (kx, ky) = (
            f64::from(target.width) / f64::from(saved.target_size.width.max(1)),
            f64::from(target.height) / f64::from(saved.target_size.height.max(1)),
        );
        let p = saved.placement;
        recipe.placement = BoxF {
            x: round3(p.x * kx),
            y: round3(p.y * ky),
            width: round3(p.width * kx),
            height: round3(p.height * ky),
        };
        recipe.target_size = target;
    }
    (recipe, notes)
}

// The mask picture

/// How much of the pixel at the centre (`px`, `py`) the shape covers, 0 to 1. `feather` fades the edge
/// inwards; with none the edge is still antialiased over one pixel.
pub fn coverage(shape: &Shape, w: f64, h: f64, px: f64, py: f64) -> f64 {
    let (cx, cy) = (w / 2.0, h / 2.0);
    let (dx, dy) = (px - cx, py - cy);
    // Signed distance inside the edge (positive inside).
    let inside = match shape.kind {
        ShapeKind::Rectangle | ShapeKind::Image => (cx - dx.abs()).min(cy - dy.abs()),
        ShapeKind::Rounded => {
            let r = f64::from(shape.radius_px).min(cx).min(cy);
            let (qx, qy) = (dx.abs() - (cx - r), dy.abs() - (cy - r));
            let outside = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0);
            r - outside
        }
        ShapeKind::Circle => cx.min(cy) - dx.hypot(dy),
        ShapeKind::Ellipse => {
            let n = (dx / cx).hypot(dy / cy);
            (1.0 - n) * cx.min(cy)
        }
    };
    let feather = f64::from(shape.feather_px);
    if feather > 0.0 {
        let t = (inside / feather).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    } else {
        (inside + 0.5).clamp(0.0, 1.0)
    }
}

/// A white picture of `w` by `h` whose alpha is the shape: never a pixel of any source.
pub fn mask_rgba(shape: &Shape, w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let a = coverage(
                shape,
                f64::from(w),
                f64::from(h),
                f64::from(x) + 0.5,
                f64::from(y) + 0.5,
            );
            out.extend_from_slice(&[255, 255, 255, (a * 255.0).round() as u8]);
        }
    }
    out
}

/// RGBA as a PNG: no filters, zlib through flate2.
pub fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    use std::io::Write;
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc.sum().to_be_bytes());
    }
    let mut raw = Vec::with_capacity(rgba.len() + h as usize);
    for row in rgba.chunks(w as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = z.write_all(&raw);
    let packed = z.finish().unwrap_or_default();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Where Streamerz keeps cutout masks, profiles and receipts (next to its settings, never in a repo).
pub fn dir() -> PathBuf {
    crate::config_path().with_file_name("studio")
}

/// Writes `bytes` to `path` through a temporary file in the same folder, so OBS never reads half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temp = path.with_extension(format!("{}.tmp", crate::engine::uuid()));
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        e.to_string()
    })
}

/// The mask file for a shape at a size: named by what it holds, so the same shape is written once and
/// stays where OBS found it after a restart.
pub fn mask_file(folder: &Path, shape: &Shape, w: u32, h: u32) -> Result<PathBuf, String> {
    let name = format!(
        "mask-{}-{w}x{h}-r{}-f{}.png",
        shape.kind.id(),
        shape.radius_px,
        shape.feather_px
    );
    let path = folder.join("masks").join(name);
    if !path.exists() {
        write_atomic(&path, &encode_png(w, h, &mask_rgba(shape, w, h)))?;
    }
    Ok(path)
}

// The plan

/// What this OBS connection showed it can do, read before a plan (never assumed).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caps {
    pub clone: bool,
    /// The Advanced Masks filter kind this OBS lists (versioned), and whether its defaults hold the
    /// fields this adapter sets.
    pub advanced: Option<String>,
    pub advanced_fields: bool,
    /// The built-in crop and image mask filters.
    pub crop: bool,
    pub mask: bool,
    /// OBS reads files on this computer (a local connection).
    pub local_files: bool,
    /// The main canvas, for a helper scene.
    pub canvas: Option<Size>,
    /// The master has audio and isn't already playing in Program (a helper could start it).
    pub audio_risk: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Carrier {
    Clone,
    Helper,
    Item,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum MaskWay {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "advanced")]
    Advanced,
    #[serde(rename = "alphaPng")]
    AlphaPng,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub carrier: Carrier,
    pub mask: MaskWay,
    pub filter_kinds: Vec<String>,
    pub creates: Vec<&'static str>,
    pub warnings: Vec<&'static str>,
    /// Why it can't be applied (a locale key).
    pub blocked: Option<&'static str>,
}

/// The safest way this OBS can make the cutout, or why it can't.
pub fn resolve(recipe: &Recipe, caps: &Caps) -> Plan {
    let shape = &recipe.shape;
    let plain = shape.kind == ShapeKind::Rectangle && shape.feather_px == 0;
    let advanced_shape = matches!(
        shape.kind,
        ShapeKind::Rectangle | ShapeKind::Rounded | ShapeKind::Circle | ShapeKind::Ellipse
    );
    let mut plan = Plan {
        carrier: Carrier::Clone,
        mask: MaskWay::None,
        filter_kinds: vec![CROP_KIND.into()],
        creates: Vec::new(),
        warnings: Vec::new(),
        blocked: None,
    };
    if !caps.crop || shape.kind == ShapeKind::Image {
        plan.blocked = Some("cutout.unsafe");
        return plan;
    }
    let advanced_ok = caps.advanced.is_some() && caps.advanced_fields && advanced_shape;
    let png = |plan: &mut Plan| {
        if !caps.mask {
            plan.blocked = Some("cutout.unsafe");
        } else if !caps.local_files {
            plan.blocked = Some("cutout.remote_files");
        }
        plan.mask = MaskWay::AlphaPng;
        plan.filter_kinds.push(MASK_KIND.into());
    };
    if caps.clone {
        if plain && recipe.backend != Backend::Advanced {
            plan.creates.push("cutout.clone_crop");
        } else if recipe.backend != Backend::Builtin && advanced_ok {
            plan.mask = MaskWay::Advanced;
            plan.filter_kinds.push(caps.advanced.clone().unwrap_or_default());
            plan.creates.push("cutout.clone_advanced");
            plan.warnings.push("cutout.advanced_check");
        } else if recipe.backend == Backend::Advanced {
            plan.blocked = Some(if caps.advanced.is_none() {
                "cutout.advanced_missing"
            } else {
                "cutout.advanced_unsupported"
            });
        } else {
            if recipe.backend == Backend::Auto {
                plan.warnings.push("cutout.fallback");
            }
            png(&mut plan);
            plan.creates.push("cutout.clone_png");
        }
        return plan;
    }
    if recipe.backend == Backend::Advanced {
        plan.blocked = Some("cutout.clone_missing");
        return plan;
    }
    if plain {
        // Crop on a scene item of its own: no filter, no file, no plugin.
        plan.carrier = Carrier::Item;
        plan.filter_kinds.clear();
        plan.creates.push("cutout.item_crop");
        return plan;
    }
    plan.carrier = Carrier::Helper;
    plan.creates.push("cutout.helper");
    plan.warnings.push("cutout.helper_note");
    match caps.canvas {
        Some(c) if recipe.region.width <= c.width && recipe.region.height <= c.height => {}
        _ => plan.blocked = Some("cutout.helper_room"),
    }
    if caps.audio_risk {
        plan.blocked = Some("cutout.audio_risk");
    }
    png(&mut plan);
    plan
}

/// The Advanced Masks fields this adapter sets, for a cropped source of `w` by `h` (the mask works
/// after the crop, so the shape is centred in it). Field names and values are those of the plugin's
/// v1/v2 `advanced_masks_filter`.
pub fn advanced_settings(shape: &Shape, w: u32, h: u32) -> Value {
    let (w, h) = (f64::from(w), f64::from(h));
    let shape_type = match shape.kind {
        ShapeKind::Circle => 2,
        ShapeKind::Ellipse => 3,
        _ => 1,
    };
    json!({
        "mask_effect": 1, "mask_type": 1, "shape_type": shape_type, "shape_relative": false,
        "shape_center_x": w / 2.0, "shape_center_y": h / 2.0, "position_x": w / 2.0, "position_y": h / 2.0,
        "shape_rotation": 0.0, "rectangle_width": w, "rectangle_height": h,
        "rectangle_corner_type": 1, "rectangle_corner_radius": f64::from(shape.radius_px),
        "circle_radius": w.min(h) / 2.0, "shape_ellipse_a": w, "shape_ellipse_b": h,
        "shape_feather_type": if shape.feather_px > 0 { 2 } else { 1 },
        "shape_feather_amount": f64::from(shape.feather_px),
    })
}

/// The fields whose presence in the filter's defaults shows this adapter matches the installed one.
pub const ADVANCED_FIELDS: [&str; 8] = [
    "mask_effect",
    "mask_type",
    "shape_type",
    "rectangle_width",
    "rectangle_height",
    "circle_radius",
    "shape_ellipse_a",
    "shape_ellipse_b",
];

// Requests

/// Something a cutout made, recorded the moment OBS made it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Owned {
    Input { name: String },
    Scene { name: String },
    Item { scene: String, id: i64 },
    Filter { source: String, name: String },
}

/// One request of a plan. A string `$item` or `$inner` in its data is the scene item id an earlier
/// step captured.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub request: &'static str,
    pub data: Value,
    pub capture: Option<&'static str>,
    pub owns: Option<Owned>,
}

/// The names a plan writes with: the master, the target scene and the owned objects' unique names.
#[derive(Clone, Debug, PartialEq)]
pub struct Names {
    pub master: String,
    /// Shared input on the main canvas. OBS cannot resolve its name from a different canvas.
    pub master_uuid: Option<String>,
    pub target: String,
    pub owned: String,
    pub mask_path: Option<String>,
    /// The main canvas, for a helper's crop.
    pub canvas: Size,
}

fn step(request: &'static str, data: Value) -> Step {
    Step {
        request,
        data,
        capture: None,
        owns: None,
    }
}

fn transform(recipe: &Recipe, crop: Option<Region>) -> Value {
    let r = recipe.region;
    let p = recipe.placement;
    let (sx, sy) = (p.width / f64::from(r.width), p.height / f64::from(r.height));
    let mut t = json!({
        "positionX": p.x, "positionY": p.y, "scaleX": sx, "scaleY": sy, "rotation": 0.0,
        "alignment": 5, "boundsType": "OBS_BOUNDS_NONE",
        "cropLeft": 0, "cropTop": 0, "cropRight": 0, "cropBottom": 0,
    });
    if let Some(c) = crop {
        let s = recipe.source_size;
        t["cropLeft"] = c.x.into();
        t["cropTop"] = c.y.into();
        t["cropRight"] = (s.width - c.x - c.width).into();
        t["cropBottom"] = (s.height - c.y - c.height).into();
    }
    t
}

/// The OBS requests of a plan, in order: everything is created hidden, filters crop then mask, the
/// transform is set, and only then is the new item shown.
pub fn steps(plan: &Plan, recipe: &Recipe, names: &Names) -> Vec<Step> {
    let r = recipe.region;
    let s = recipe.source_size;
    let crop_name = format!("{} crop", names.owned);
    let mask_name = format!("{} mask", names.owned);
    let mut out = Vec::new();
    let mask_filter = |source: &str| -> Option<Step> {
        let (kind, settings) = match plan.mask {
            MaskWay::None => return None,
            MaskWay::Advanced => (
                plan.filter_kinds.last().cloned().unwrap_or_default(),
                advanced_settings(&recipe.shape, r.width, r.height),
            ),
            MaskWay::AlphaPng => (
                MASK_KIND.to_owned(),
                json!({"type": "mask_alpha_filter.effect", "image_path": names.mask_path.clone().unwrap_or_default(),
                    "color": 0xFFFFFF, "opacity": 1.0, "stretch": false}),
            ),
        };
        Some(Step {
            owns: Some(Owned::Filter {
                source: source.into(),
                name: mask_name.clone(),
            }),
            ..step(
                "CreateSourceFilter",
                json!({"sourceName": source, "filterName": mask_name, "filterKind": kind, "filterSettings": settings}),
            )
        })
    };
    match plan.carrier {
        Carrier::Clone => {
            out.push(Step {
                capture: Some("$item"),
                owns: Some(Owned::Input {
                    name: names.owned.clone(),
                }),
                ..step(
                    "CreateInput",
                    json!({"sceneName": names.target, "inputName": names.owned, "inputKind": CLONE_KIND,
                        "inputSettings": {"clone_type": 0, "clone": names.master, "audio": false, "active_clone": false},
                        "sceneItemEnabled": false}),
                )
            });
            out.push(Step {
                owns: Some(Owned::Filter {
                    source: names.owned.clone(),
                    name: crop_name.clone(),
                }),
                ..step(
                    "CreateSourceFilter",
                    json!({"sourceName": names.owned, "filterName": crop_name, "filterKind": CROP_KIND,
                        "filterSettings": {"relative": true, "left": r.x, "top": r.y,
                            "right": s.width - r.x - r.width, "bottom": s.height - r.y - r.height}}),
                )
            });
            out.extend(mask_filter(&names.owned));
            out.push(step(
                "SetSceneItemTransform",
                json!({"sceneName": names.target, "sceneItemId": "$item", "sceneItemTransform": transform(recipe, None)}),
            ));
        }
        Carrier::Helper => {
            let c = names.canvas;
            out.push(Step {
                owns: Some(Owned::Scene {
                    name: names.owned.clone(),
                }),
                ..step("CreateScene", json!({"sceneName": names.owned}))
            });
            out.push(Step {
                capture: Some("$inner"),
                ..step(
                    "CreateSceneItem",
                    json!({"sceneName": names.owned, "sourceName": names.master, "sceneItemEnabled": true}),
                )
            });
            out.push(step(
                "SetSceneItemTransform",
                json!({"sceneName": names.owned, "sceneItemId": "$inner", "sceneItemTransform": {
                    "positionX": -f64::from(r.x), "positionY": -f64::from(r.y), "scaleX": 1.0, "scaleY": 1.0,
                    "rotation": 0.0, "alignment": 5, "boundsType": "OBS_BOUNDS_NONE",
                    "cropLeft": 0, "cropTop": 0, "cropRight": 0, "cropBottom": 0}}),
            ));
            out.push(Step {
                owns: Some(Owned::Filter {
                    source: names.owned.clone(),
                    name: crop_name.clone(),
                }),
                ..step(
                    "CreateSourceFilter",
                    json!({"sourceName": names.owned, "filterName": crop_name, "filterKind": CROP_KIND,
                        "filterSettings": {"relative": true, "left": 0, "top": 0,
                            "right": c.width.saturating_sub(r.width), "bottom": c.height.saturating_sub(r.height)}}),
                )
            });
            out.extend(mask_filter(&names.owned));
            out.push(Step {
                capture: Some("$item"),
                ..step(
                    "CreateSceneItem",
                    json!({"sceneName": names.target, "sourceName": names.owned, "sceneItemEnabled": false}),
                )
            });
            out.push(step(
                "SetSceneItemTransform",
                json!({"sceneName": names.target, "sceneItemId": "$item", "sceneItemTransform": transform(recipe, None)}),
            ));
        }
        Carrier::Item => {
            let mut source = json!({"sceneName": names.target, "sceneItemEnabled": false});
            if let Some(uuid) = &names.master_uuid {
                source["sourceUuid"] = uuid.clone().into();
            } else {
                source["sourceName"] = names.master.clone().into();
            }
            out.push(Step {
                capture: Some("$item"),
                ..step("CreateSceneItem", source)
            });
            out.push(step(
                "SetSceneItemTransform",
                json!({"sceneName": names.target, "sceneItemId": "$item", "sceneItemTransform": transform(recipe, Some(r))}),
            ));
        }
    }
    out.push(step(
        "SetSceneItemEnabled",
        json!({"sceneName": names.target, "sceneItemId": "$item", "sceneItemEnabled": true}),
    ));
    out
}

fn substitute(data: &mut Value, vars: &HashMap<&'static str, i64>) {
    match data {
        Value::String(s) if s.starts_with('$') => {
            if let Some(id) = vars.get(s.as_str()) {
                *data = (*id).into();
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| substitute(v, vars)),
        Value::Object(map) => map.values_mut().for_each(|v| substitute(v, vars)),
        _ => {}
    }
}

async fn ask(port: &dyn ObsPort, conn: &str, kind: &str, data: Value) -> Result<Value, String> {
    debug_assert!(!super::obs_layout::is_screenshot(kind));
    tokio::time::timeout(Duration::from_secs(5), port.send_request(Some(conn), kind, data))
        .await
        .map_err(|_| format!("OBS {kind} timed out"))?
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: String,
    pub revision: u64,
    pub connection_id: String,
    pub canvas_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_uuid: Option<String>,
    pub scene: String,
    pub master: String,
    pub plan_id: String,
    /// applying, applied, partial, failed, removed or unconfirmed.
    pub state: String,
    pub item: Option<i64>,
    pub owned: Vec<Owned>,
    pub mask_path: Option<String>,
    /// The requests that went through, and the one that failed (sanitized).
    pub done: Vec<String>,
    pub failed: Option<String>,
}

impl Receipt {
    /// Scope scene operations only. Inputs, helpers and filters live on the main canvas.
    fn target(&self, mut data: Value) -> Value {
        data["sceneName"] = self.scene.clone().into();
        if let Some(uuid) = &self.canvas_uuid {
            data["canvasUuid"] = uuid.clone().into();
        }
        data
    }
}

/// Removes what a failed apply made, newest first; the master and anything not made here stay.
async fn unwind(port: &dyn ObsPort, conn: &str, receipt: &Receipt) -> Vec<Owned> {
    let mut left = Vec::new();
    // The new scene item first (it may show something).
    if let Some(id) = receipt.item {
        if ask(
            port,
            conn,
            "RemoveSceneItem",
            receipt.target(json!({"sceneItemId": id})),
        )
        .await
        .is_err()
        {
            left.push(Owned::Item {
                scene: receipt.scene.clone(),
                id,
            });
        }
    }
    // OBS releases a clone and its filters after its last scene item disappears. Do not
    // remove the input globally if someone has already reused the clone on another canvas.
    if receipt.item.is_some() && receipt.owned.iter().any(|o| matches!(o, Owned::Input { .. })) {
        return left;
    }
    for o in receipt.owned.iter().rev() {
        let done = match o {
            Owned::Item { scene, id } => {
                ask(
                    port,
                    conn,
                    "RemoveSceneItem",
                    json!({"sceneName": scene, "sceneItemId": id}),
                )
                .await
            }
            Owned::Filter { source, name } => {
                ask(
                    port,
                    conn,
                    "RemoveSourceFilter",
                    json!({"sourceName": source, "filterName": name}),
                )
                .await
            }
            Owned::Input { name } => ask(port, conn, "RemoveInput", json!({"inputName": name})).await,
            Owned::Scene { name } => ask(port, conn, "RemoveScene", json!({"sceneName": name})).await,
        };
        if done.is_err() {
            left.push(o.clone());
        }
    }
    left
}

/// Runs a plan's requests. On a failure, what was made is removed again (newest first) and the receipt
/// says which request failed and what could not be removed.
pub async fn apply(port: &dyn ObsPort, conn: &str, steps: Vec<Step>, mut receipt: Receipt) -> Receipt {
    let mut vars: HashMap<&'static str, i64> = HashMap::new();
    let mut helper_uuid = None;
    let mut enable = None;
    let mut expected_filters = Vec::new();
    for mut s in steps {
        substitute(&mut s.data, &vars);
        if s.data["sceneName"] == receipt.scene {
            if let Some(uuid) = &receipt.canvas_uuid {
                s.data["canvasUuid"] = uuid.clone().into();
                // Helper scenes are created on Main. Reuse the exact scene returned by OBS.
                if s.request == "CreateSceneItem" {
                    if let Some(uuid) = helper_uuid.take() {
                        s.data = json!({"sceneName": receipt.scene, "canvasUuid": receipt.canvas_uuid,
                            "sourceUuid": uuid, "sceneItemEnabled": false});
                    }
                }
            }
        }
        if s.request == "SetSceneItemEnabled" {
            enable = Some(s.data);
            continue;
        }
        if s.request == "CreateSourceFilter" {
            expected_filters.push((s.data["filterName"].clone(), s.data["filterKind"].clone()));
        }
        match ask(port, conn, s.request, s.data.clone()).await {
            Ok(reply) => {
                if s.request == "CreateScene" {
                    helper_uuid = reply.get("sceneUuid").filter(|id| id.is_string()).cloned();
                }
                receipt.done.push(s.request.into());
                if let Some(owned) = s.owns.take() {
                    receipt.owned.push(owned);
                }
                if let Some(var) = s.capture {
                    let Some(id) = reply["sceneItemId"].as_i64() else {
                        receipt.failed = Some(s.request.into());
                        break;
                    };
                    vars.insert(var, id);
                    let scene = s.data["sceneName"].as_str().unwrap_or_default().to_owned();
                    if var == "$item" {
                        receipt.item = Some(id);
                    } else {
                        receipt.owned.push(Owned::Item { scene, id });
                    }
                }
            }
            Err(_) => {
                receipt.failed = Some(s.request.into());
                break;
            }
        }
    }
    if receipt.failed.is_none() {
        // The filters are there, in order: crop, then mask.
        if let Some(source) = receipt.owned.iter().find_map(|o| match o {
            Owned::Input { name } | Owned::Scene { name } => Some(name.clone()),
            _ => None,
        }) {
            let found = ask(port, conn, "GetSourceFilterList", json!({"sourceName": source})).await;
            let verified = found
                .as_ref()
                .ok()
                .and_then(|v| v["filters"].as_array())
                .is_some_and(|filters| {
                    filters.len() == expected_filters.len()
                        && filters.iter().zip(&expected_filters).all(|(f, (name, kind))| {
                            f["filterName"] == *name && f["filterKind"] == *kind && f["filterEnabled"] == true
                        })
                });
            if !verified {
                receipt.failed = Some("GetSourceFilterList".into());
            }
        }
    }
    if receipt.failed.is_none() {
        let request = "SetSceneItemEnabled";
        if let Some(data) = enable {
            if ask(port, conn, request, data).await.is_ok() {
                receipt.done.push(request.into());
            } else {
                receipt.failed = Some(request.into());
            }
        }
    }
    if receipt.failed.is_some() {
        let left = unwind(port, conn, &receipt).await;
        receipt.state = if left.is_empty() { "failed" } else { "partial" }.into();
        receipt.owned = left;
        receipt.item = None;
    } else {
        receipt.state = "applied".into();
    }
    receipt
}

/// A helper is a regular scene, so removing it would also erase all of its other uses.
/// Check every canvas before taking it away. A clone only needs to lose its scene item.
async fn helper_is_private(
    port: &dyn ObsPort,
    conn: &str,
    receipt: &Receipt,
    helper: &str,
    requests: &[String],
) -> Result<bool, String> {
    let changed = || tr("studio.changed").to_owned();
    let mut canvases = vec![json!({})];
    if receipt.canvas_uuid.is_some() || requests.iter().any(|k| k == "GetCanvasList") {
        let all = ask(port, conn, "GetCanvasList", json!({})).await?;
        for canvas in all["canvases"].as_array().ok_or_else(changed)? {
            if canvas["canvasFlags"]["MAIN"] != true {
                canvases.push(json!({"canvasUuid": canvas["canvasUuid"].as_str().ok_or_else(changed)?}));
            }
        }
    }
    let mut found = false;
    for canvas in canvases {
        let scenes = ask(port, conn, "GetSceneList", canvas.clone()).await?;
        for scene in scenes["scenes"].as_array().ok_or_else(changed)? {
            let name = scene["sceneName"].as_str().ok_or_else(changed)?;
            let mut data = canvas.clone();
            data["sceneName"] = name.into();
            let list = ask(port, conn, "GetSceneItemList", data).await?;
            let layers = list["sceneItems"].as_array().ok_or_else(changed)?;
            let target = name == receipt.scene && canvas["canvasUuid"].as_str() == receipt.canvas_uuid.as_deref();
            if layers
                .iter()
                .any(|i| i["sourceName"] == helper && (!target || i["sceneItemId"].as_i64() != receipt.item))
            {
                return Ok(false);
            }
            if name == helper && canvas["canvasUuid"].is_null() {
                if layers.len() != 1 || layers[0]["sourceName"] != receipt.master {
                    return Ok(false);
                }
                found = true;
            }
        }
    }
    if requests.iter().any(|k| k == "GetGroupList") {
        let groups = ask(port, conn, "GetGroupList", json!({})).await?;
        for group in groups["groups"].as_array().ok_or_else(changed)? {
            let list = ask(port, conn, "GetGroupSceneItemList", json!({"sceneName": group})).await?;
            if list["sceneItems"]
                .as_array()
                .ok_or_else(changed)?
                .iter()
                .any(|i| i["sourceName"] == helper)
            {
                return Ok(false);
            }
        }
    }
    Ok(found)
}

/// Remove only the owned item. OBS releases an unreferenced input along with its filters.
/// A changed helper, a renamed source or a reused item ID is left alone.
pub async fn remove(
    port: &dyn ObsPort,
    conn: &str,
    receipt: &Receipt,
    requests: &[String],
) -> Result<Vec<String>, String> {
    let id = receipt.item.ok_or_else(|| tr("studio.changed").to_owned())?;
    let items = ask(port, conn, "GetSceneItemList", receipt.target(json!({}))).await?;
    let item = items["sceneItems"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|i| i["sceneItemId"].as_i64() == Some(id));
    let (expected, helper) = receipt
        .owned
        .iter()
        .find_map(|o| match o {
            Owned::Input { name } => Some((name.as_str(), false)),
            Owned::Scene { name } => Some((name.as_str(), true)),
            _ => None,
        })
        .unwrap_or((&receipt.master, false));
    let actual = item.and_then(|i| i["sourceName"].as_str());
    if actual != Some(expected) {
        return Ok(vec![actual.unwrap_or(expected).to_owned()]);
    }
    if expected != receipt.master {
        let filters = ask(port, conn, "GetSourceFilterList", json!({"sourceName":expected})).await?;
        let ours = receipt.owned.iter().filter_map(|o| match o {
            Owned::Filter { source, name } if source == expected => Some(name.as_str()),
            _ => None,
        });
        if !filters["filters"]
            .as_array()
            .is_some_and(|fs| fs.iter().map(|f| f["filterName"].as_str().unwrap_or_default()).eq(ours))
            || (helper && !helper_is_private(port, conn, receipt, expected, requests).await?)
        {
            return Ok(vec![expected.to_owned()]);
        }
    }
    ask(
        port,
        conn,
        "RemoveSceneItem",
        receipt.target(json!({"sceneItemId": id})),
    )
    .await?;
    if helper
        && ask(port, conn, "RemoveScene", json!({"sceneName": expected}))
            .await
            .is_err()
    {
        return Ok(vec![expected.to_owned()]);
    }
    Ok(Vec::new())
}

// Saved profiles and receipts

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub revision: u64,
    pub name: String,
    pub recipe: Recipe,
}

fn read_list<T: for<'de> Deserialize<'de>>(path: &Path) -> Vec<T> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_list<T: Serialize>(path: &Path, list: &[T]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?;
    write_atomic(path, &bytes)
}

pub fn profiles(folder: &Path) -> Vec<Profile> {
    read_list(&folder.join("hud-profiles.json"))
}

/// Saves a profile: new (no id), or a newer revision of the one at `revision`. Only geometry is kept.
pub fn save_profile(
    folder: &Path,
    id: Option<&str>,
    revision: Option<u64>,
    name: &str,
    recipe: &Recipe,
) -> Result<Profile, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(crate::i18n::tr("cutout.profile_name_needed").into());
    }
    let mut list = profiles(folder);
    let mut recipe = recipe.clone();
    // A mask picture of the streamer's own stays on this computer: the profile names no file.
    recipe.shape.asset_id = None;
    if recipe.shape.kind == ShapeKind::Image {
        recipe.shape.kind = ShapeKind::Rectangle;
    }
    let profile = match id {
        Some(id) => {
            let Some(old) = list.iter_mut().find(|p| p.id == id) else {
                return Err(crate::i18n::tr("cutout.profile_missing").into());
            };
            if Some(old.revision) != revision {
                return Err(crate::i18n::tr("cutout.profile_changed").into());
            }
            old.revision += 1;
            old.name = name.into();
            old.recipe = recipe;
            old.clone()
        }
        None => {
            let p = Profile {
                id: format!("p{}", &crate::engine::uuid()[..8]),
                revision: 1,
                name: name.into(),
                recipe,
            };
            list.push(p.clone());
            p
        }
    };
    write_list(&folder.join("hud-profiles.json"), &list)?;
    Ok(profile)
}

pub fn receipts(folder: &Path) -> Vec<Receipt> {
    read_list(&folder.join("cutouts.json"))
}

pub fn save_receipt(folder: &Path, receipt: &Receipt) -> Result<(), String> {
    let mut list = receipts(folder);
    list.retain(|r| r.id != receipt.id);
    if receipt.state != "removed" && receipt.state != "failed" {
        list.push(receipt.clone());
    }
    write_list(&folder.join("cutouts.json"), &list)?;
    if matches!(receipt.state.as_str(), "removed" | "failed") && !list.iter().any(|r| r.mask_path == receipt.mask_path)
    {
        if let Some(path) = receipt.mask_path.as_deref().map(Path::new) {
            if path.parent() == Some(folder.join("masks").as_path())
                && path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|name| name.starts_with("mask-") && name.ends_with(".png"))
            {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    Ok(())
}

/// A unique name for the objects a cutout owns, made from a fresh id (never matched by prefix later).
pub fn owned_name(master: &str) -> String {
    let short: String = master.chars().take(32).collect();
    format!("{short} cutout {}", &crate::engine::uuid()[..8])
}

/// The plan's public copy, for the window and MCP.
pub fn plan_json(id: &str, plan: &Plan, live: Option<bool>) -> Value {
    let copy = |key: &'static str| json!({"key": key, "text": crate::i18n::tr(key)});
    let can = plan.blocked.is_none();
    let status = match plan.blocked {
        None => json!({"health": "up", "label": copy("stream.state_ready"), "reason": Value::Null}),
        Some(why) => json!({"health": "down", "label": copy("cutout.blocked"), "reason": copy(why)}),
    };
    let mut map = Map::new();
    map.insert("id".into(), id.into());
    map.insert("carrier".into(), json!(plan.carrier));
    map.insert("mask".into(), json!(plan.mask));
    map.insert("filterKinds".into(), json!(plan.filter_kinds));
    map.insert(
        "creates".into(),
        plan.creates.iter().map(|k| copy(k)).collect::<Vec<_>>().into(),
    );
    map.insert(
        "warnings".into(),
        plan.warnings.iter().map(|k| copy(k)).collect::<Vec<_>>().into(),
    );
    map.insert("live".into(), json!(live));
    map.insert("canApply".into(), can.into());
    map.insert("status".into(), status);
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const HD: Size = Size {
        width: 1920,
        height: 1080,
    };
    const PORTRAIT: Size = Size {
        width: 1080,
        height: 1920,
    };

    #[test]
    fn presets_round_each_edge_and_keep_the_circle_square() {
        let r = preset_region(RegionPreset::MinimapBr, HD);
        // .78*1920 = 1497.6 -> 1498; .98*1920 = 1881.6 -> 1882; .62*1080 = 669.6 -> 670; .98*1080 -> 1058.
        assert_eq!(
            r,
            Region {
                x: 1498,
                y: 670,
                width: 384,
                height: 388
            }
        );
        let face = preset_region(RegionPreset::FaceCircle, HD);
        assert_eq!(face.width, face.height);
        assert!(face.x + face.width <= 1920 && face.y + face.height <= 1080);
        for preset in REGION_PRESETS {
            let region = preset_region(preset, HD);
            let recipe = new_recipe(HD, PORTRAIT, preset, PlacementPreset::FloatingCorner, false);
            assert_eq!(validate(&recipe), Ok(()), "{preset:?}");
            assert!(region.x + region.width <= 1920 && region.y + region.height <= 1080);
        }
        assert_eq!(
            preset_region(RegionPreset::Custom, HD),
            Region {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080
            }
        );
        let rounded = preset_shape(RegionPreset::FaceRound, preset_region(RegionPreset::FaceRound, HD));
        assert_eq!((rounded.kind, rounded.radius_px), (ShapeKind::Rounded, 86));
    }

    #[test]
    fn the_floating_corner_matches_the_specified_example() {
        let region = Region {
            x: 1498,
            y: 670,
            width: 384,
            height: 388,
        };
        let full = BoxF {
            x: 0.,
            y: 0.,
            width: 1080.,
            height: 1920.,
        };
        let p = place(
            PlacementPreset::FloatingCorner,
            Anchor::Tr,
            region,
            PORTRAIT,
            false,
            full,
        );
        assert_eq!(
            p,
            BoxF {
                x: 712.8,
                y: 76.8,
                width: 324.0,
                height: 327.375
            }
        );
        let banner = place(PlacementPreset::TopBanner, Anchor::Br, region, PORTRAIT, false, full);
        // Centred horizontally in its slot whatever anchor was asked.
        assert!((banner.x + banner.width / 2.0 - 540.0).abs() < 0.01);
        let cam = place(PlacementPreset::SplitCamGame, Anchor::Tl, region, PORTRAIT, true, full);
        let game = place(PlacementPreset::SplitCamGame, Anchor::Tl, region, PORTRAIT, false, full);
        assert!(cam.y < game.y);
        assert_eq!(
            place(PlacementPreset::Custom, Anchor::Tl, region, PORTRAIT, false, full),
            full
        );
    }

    #[test]
    fn bad_regions_shapes_and_placements_are_refused() {
        let mut r = new_recipe(
            HD,
            PORTRAIT,
            RegionPreset::MinimapBr,
            PlacementPreset::FloatingCorner,
            false,
        );
        r.region.width = 500;
        assert_eq!(validate(&r), Err("cutout.bad_region"));
        r.region.width = 0;
        assert_eq!(validate(&r), Err("cutout.bad_region"));
        let mut r = new_recipe(
            HD,
            PORTRAIT,
            RegionPreset::MinimapBr,
            PlacementPreset::FloatingCorner,
            false,
        );
        r.shape.kind = ShapeKind::Circle;
        assert_eq!(validate(&r), Err("cutout.bad_circle"));
        r.shape.kind = ShapeKind::Rounded;
        r.shape.radius_px = 500;
        assert_eq!(validate(&r), Err("cutout.bad_shape"));
        r.shape.radius_px = 10;
        r.shape.kind = ShapeKind::Image;
        assert_eq!(validate(&r), Err("cutout.bad_asset"));
        r.shape.kind = ShapeKind::Rectangle;
        r.placement.x = 5000.0;
        assert_eq!(validate(&r), Err("cutout.bad_placement"));
    }

    #[test]
    fn a_profile_rescales_each_edge_once_and_flags_a_new_aspect() {
        let saved = new_recipe(
            HD,
            PORTRAIT,
            RegionPreset::MinimapBr,
            PlacementPreset::FloatingCorner,
            false,
        );
        let (same, notes) = rescale(&saved, HD, PORTRAIT);
        assert_eq!(same, saved);
        assert!(notes.is_empty());
        let (half, notes) = rescale(
            &saved,
            Size {
                width: 960,
                height: 540,
            },
            PORTRAIT,
        );
        assert_eq!(
            half.region,
            Region {
                x: 749,
                y: 335,
                width: 192,
                height: 194
            }
        );
        assert!(notes.is_empty());
        let (_, notes) = rescale(
            &saved,
            Size {
                width: 1440,
                height: 1080,
            },
            PORTRAIT,
        );
        assert_eq!(notes, ["cutout.aspect_changed"]);
    }

    #[test]
    fn the_mask_is_white_with_the_shape_in_alpha() {
        let circle = Shape {
            kind: ShapeKind::Circle,
            radius_px: 0,
            feather_px: 0,
            asset_id: None,
        };
        let rgba = mask_rgba(&circle, 64, 64);
        assert!(rgba.chunks(4).all(|p| p[..3] == [255, 255, 255]));
        let alpha = |x: usize, y: usize| rgba[(y * 64 + x) * 4 + 3];
        assert_eq!(alpha(32, 32), 255);
        assert_eq!(alpha(0, 0), 0);
        // Antialiased edge: something between at the rim.
        assert!((1..255).contains(&alpha(32, 0)) || alpha(32, 0) == 255);
        let feathered = Shape {
            kind: ShapeKind::Rounded,
            radius_px: 8,
            feather_px: 6,
            asset_id: None,
        };
        let rgba = mask_rgba(&feathered, 40, 30);
        let alpha = |x: usize, y: usize| rgba[(y * 40 + x) * 4 + 3];
        assert_eq!(alpha(20, 15), 255);
        assert!(alpha(20, 2) > 0 && alpha(20, 2) < 255);
        let rect = Shape {
            kind: ShapeKind::Rectangle,
            radius_px: 0,
            feather_px: 0,
            asset_id: None,
        };
        assert!(mask_rgba(&rect, 8, 8).chunks(4).all(|p| p[3] == 255));
        let ellipse = Shape {
            kind: ShapeKind::Ellipse,
            ..rect.clone()
        };
        let rgba = mask_rgba(&ellipse, 80, 40);
        assert_eq!(rgba[(20 * 80 + 40) * 4 + 3], 255);
        assert_eq!(rgba[3], 0);
    }

    #[test]
    fn the_png_has_a_valid_header_crcs_and_decodes_back() {
        let shape = Shape {
            kind: ShapeKind::Circle,
            radius_px: 0,
            feather_px: 2,
            asset_id: None,
        };
        let rgba = mask_rgba(&shape, 17, 9);
        let png = encode_png(17, 9, &rgba);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // Walk the chunks and check every CRC; inflate IDAT and compare the pixels.
        let mut at = 8;
        let mut idat = Vec::new();
        while at < png.len() {
            let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            let kind = &png[at + 4..at + 8];
            let data = &png[at + 8..at + 8 + len];
            let mut crc = flate2::Crc::new();
            crc.update(kind);
            crc.update(data);
            assert_eq!(
                crc.sum(),
                u32::from_be_bytes(png[at + 8 + len..at + 12 + len].try_into().unwrap())
            );
            if kind == b"IHDR" {
                assert_eq!(&data[..8], &[0, 0, 0, 17, 0, 0, 0, 9]);
                assert_eq!(&data[8..10], &[8, 6]);
            }
            if kind == b"IDAT" {
                idat.extend_from_slice(data);
            }
            at += 12 + len;
        }
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&idat[..]), &mut raw).unwrap();
        let pixels: Vec<u8> = raw.chunks(17 * 4 + 1).flat_map(|row| row[1..].to_vec()).collect();
        assert_eq!(pixels, rgba);
    }

    fn caps() -> Caps {
        Caps {
            clone: true,
            advanced: Some("advanced_masks_filter_v2".into()),
            advanced_fields: true,
            crop: true,
            mask: true,
            local_files: true,
            canvas: Some(HD),
            audio_risk: false,
        }
    }

    fn rounded() -> Recipe {
        let mut r = new_recipe(
            HD,
            PORTRAIT,
            RegionPreset::MinimapBr,
            PlacementPreset::FloatingCorner,
            false,
        );
        r.shape = Shape {
            kind: ShapeKind::Rounded,
            radius_px: 38,
            feather_px: 4,
            asset_id: None,
        };
        r
    }

    #[test]
    fn the_backend_follows_what_obs_has() {
        // Both plugins: clone with Advanced Masks.
        let plan = resolve(&rounded(), &caps());
        assert_eq!((plan.carrier, plan.mask), (Carrier::Clone, MaskWay::Advanced));
        assert_eq!(plan.filter_kinds, ["crop_filter", "advanced_masks_filter_v2"]);
        // Built-in forced, or the adapter's fields missing: clone with a PNG mask.
        let mut builtin = rounded();
        builtin.backend = Backend::Builtin;
        let plan = resolve(&builtin, &caps());
        assert_eq!((plan.carrier, plan.mask), (Carrier::Clone, MaskWay::AlphaPng));
        assert!(plan.warnings.is_empty());
        let plan = resolve(
            &rounded(),
            &Caps {
                advanced_fields: false,
                ..caps()
            },
        );
        assert_eq!(plan.mask, MaskWay::AlphaPng);
        assert_eq!(plan.warnings, ["cutout.fallback"]);
        // Clone only.
        let plan = resolve(
            &rounded(),
            &Caps {
                advanced: None,
                ..caps()
            },
        );
        assert_eq!(
            (plan.carrier, plan.mask, plan.blocked),
            (Carrier::Clone, MaskWay::AlphaPng, None)
        );
        // Advanced forced without the plugin: blocked, no silent change of shape.
        let mut forced = rounded();
        forced.backend = Backend::Advanced;
        let plan = resolve(
            &forced,
            &Caps {
                advanced: None,
                ..caps()
            },
        );
        assert_eq!(plan.blocked, Some("cutout.advanced_missing"));
        // Neither plugin: an owned helper scene with a PNG mask.
        let none = Caps {
            clone: false,
            advanced: None,
            ..caps()
        };
        let plan = resolve(&rounded(), &none);
        assert_eq!(
            (plan.carrier, plan.mask, plan.blocked),
            (Carrier::Helper, MaskWay::AlphaPng, None)
        );
        // A plain rectangle with neither: a cropped scene item, no file, no filter.
        let plain = new_recipe(
            HD,
            PORTRAIT,
            RegionPreset::MinimapBr,
            PlacementPreset::FloatingCorner,
            false,
        );
        let plan = resolve(&plain, &none);
        assert_eq!((plan.carrier, plan.mask), (Carrier::Item, MaskWay::None));
        assert!(plan.filter_kinds.is_empty());
        // A remote OBS can't read a mask file from here.
        let plan = resolve(
            &rounded(),
            &Caps {
                local_files: false,
                advanced: None,
                ..caps()
            },
        );
        assert_eq!(plan.blocked, Some("cutout.remote_files"));
        // A helper that could start the master's audio, or too small a canvas, is blocked.
        let plan = resolve(
            &rounded(),
            &Caps {
                audio_risk: true,
                ..none.clone()
            },
        );
        assert_eq!(plan.blocked, Some("cutout.audio_risk"));
        let plan = resolve(
            &rounded(),
            &Caps {
                canvas: Some(Size {
                    width: 200,
                    height: 200,
                }),
                ..none
            },
        );
        assert_eq!(plan.blocked, Some("cutout.helper_room"));
    }

    fn names() -> Names {
        Names {
            master: "Game".into(),
            master_uuid: None,
            target: "Vertical".into(),
            owned: "Game cutout 1".into(),
            mask_path: Some("/tmp/mask.png".into()),
            canvas: HD,
        }
    }

    #[test]
    fn clone_steps_never_touch_the_master_and_enable_last() {
        let mut recipe = rounded();
        recipe.backend = Backend::Builtin;
        let plan = resolve(&recipe, &caps());
        let steps = steps(&plan, &recipe, &names());
        let kinds: Vec<_> = steps.iter().map(|s| s.request).collect();
        assert_eq!(
            kinds,
            [
                "CreateInput",
                "CreateSourceFilter",
                "CreateSourceFilter",
                "SetSceneItemTransform",
                "SetSceneItemEnabled"
            ]
        );
        assert_eq!(steps[0].data["sceneItemEnabled"], false);
        assert_eq!(steps[0].data["inputSettings"]["audio"], false);
        assert_eq!(steps[0].data["inputSettings"]["clone"], "Game");
        // Crop edges: left, top, right, bottom.
        let crop = &steps[1].data["filterSettings"];
        assert_eq!(
            (
                crop["left"].as_u64(),
                crop["top"].as_u64(),
                crop["right"].as_u64(),
                crop["bottom"].as_u64()
            ),
            (Some(1498), Some(670), Some(38), Some(22))
        );
        assert_eq!(steps[2].data["filterKind"], "mask_filter_v2");
        assert_eq!(steps[2].data["filterSettings"]["type"], "mask_alpha_filter.effect");
        for s in &steps {
            if s.request == "CreateSourceFilter" {
                assert_ne!(s.data["sourceName"], "Game");
            }
        }
    }

    #[test]
    fn helper_steps_shift_the_master_and_filter_only_the_helper() {
        let none = Caps {
            clone: false,
            advanced: None,
            ..caps()
        };
        let recipe = rounded();
        let plan = resolve(&recipe, &none);
        let steps = steps(&plan, &recipe, &names());
        assert_eq!(steps[0].request, "CreateScene");
        let shift = &steps[2].data["sceneItemTransform"];
        assert_eq!(
            (shift["positionX"].as_f64(), shift["positionY"].as_f64()),
            (Some(-1498.0), Some(-670.0))
        );
        let crop = &steps[3].data["filterSettings"];
        assert_eq!(
            (crop["right"].as_u64(), crop["bottom"].as_u64()),
            (Some(1920 - 384), Some(1080 - 388))
        );
        assert!(steps
            .iter()
            .filter(|s| s.request == "CreateSourceFilter")
            .all(|s| s.data["sourceName"] == "Game cutout 1"));
    }

    /// OBS in memory: answers each request type, fails the one named, and keeps what it was asked.
    #[derive(Default)]
    struct Obs {
        fail: RefCell<Option<&'static str>>,
        seen: RefCell<Vec<(String, Value)>>,
        filters: RefCell<Vec<Value>>,
        items: RefCell<Vec<Value>>,
    }

    impl ObsPort for Obs {
        fn send_request<'a>(
            &'a self,
            _: Option<&'a str>,
            kind: &'a str,
            data: Value,
        ) -> crate::ports::Fut<'a, Result<Value, String>> {
            self.seen.borrow_mut().push((kind.into(), data.clone()));
            let failing = *self.fail.borrow() == Some(kind);
            let reply = if failing {
                Err("denied".to_string())
            } else {
                match kind {
                    "CreateInput" | "CreateSceneItem" => Ok(json!({"sceneItemId": 40 + self.seen.borrow().len()})),
                    "CreateSourceFilter" => {
                        self.filters.borrow_mut().push(json!({"filterName":data["filterName"], "filterKind":data["filterKind"], "filterEnabled":true}));
                        Ok(json!({}))
                    }
                    "GetSourceFilterList" => Ok(json!({"filters": self.filters.borrow().clone()})),
                    "GetSceneList" => Ok(json!({"scenes":[{"sceneName":"Vertical"}]})),
                    "GetSceneItemList" => Ok(json!({"sceneItems": self.items.borrow().clone()})),
                    _ => Ok(json!({})),
                }
            };
            Box::pin(async move { reply })
        }
        fn send_batch<'a>(
            &'a self,
            _: Option<&'a str>,
            _: bool,
            r: Vec<Value>,
        ) -> crate::ports::Fut<'a, Result<Vec<Value>, String>> {
            Box::pin(async move { Ok(r) })
        }
        fn is_connected(&self, _: Option<&str>) -> bool {
            true
        }
        fn connect(&self, _: Option<&str>) {}
        fn disconnect(&self, _: Option<&str>) {}
        fn reload(&self) {}
    }

    fn receipt() -> Receipt {
        Receipt {
            id: "r1".into(),
            revision: 1,
            connection_id: "c1".into(),
            canvas_id: "main".into(),
            canvas_uuid: None,
            scene: "Vertical".into(),
            master: "Game".into(),
            plan_id: "p1".into(),
            state: "applying".into(),
            item: None,
            owned: Vec::new(),
            mask_path: None,
            done: Vec::new(),
            failed: None,
        }
    }

    fn run<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(f)
    }

    #[test]
    fn vertical_clone_and_mask_target_the_canvas_without_filtering_the_master() {
        let obs = Obs::default();
        let recipe = rounded();
        let plan = resolve(&recipe, &caps());
        let mut r = receipt();
        r.canvas_uuid = Some("vertical".into());
        let done = run(apply(&obs, "c1", steps(&plan, &recipe, &names()), r));
        assert_eq!(done.state, "applied");
        let seen = obs.seen.borrow();
        for kind in ["CreateInput", "SetSceneItemTransform", "SetSceneItemEnabled"] {
            assert_eq!(
                seen.iter().find(|(k, _)| k == kind).unwrap().1["canvasUuid"],
                "vertical"
            );
        }
        assert!(seen.iter().all(|(_, d)| d["sourceName"] != "Game"));
        assert_eq!(
            advanced_kind(&[ADVANCED_FAMILY.into(), "advanced_masks_filter_v2".into()]).unwrap(),
            "advanced_masks_filter_v2"
        );
    }

    #[test]
    fn apply_records_what_it_made_and_removes_it_again() {
        let obs = Obs::default();
        let mut recipe = rounded();
        recipe.backend = Backend::Builtin;
        let plan = resolve(&recipe, &caps());
        let done = run(apply(&obs, "c1", steps(&plan, &recipe, &names()), receipt()));
        assert_eq!(done.state, "applied");
        assert!(done.item.is_some());
        assert_eq!(done.owned.len(), 3);
        // The transform and the enable went to the captured item.
        let seen = obs.seen.borrow();
        let enable = seen.iter().find(|s| s.0 == "SetSceneItemEnabled").unwrap();
        assert_eq!(enable.1["sceneItemId"].as_i64(), done.item);
        assert!(seen
            .iter()
            .all(|s| s.1["sourceName"] != "Game" || s.0 == "CreateSceneItem"));
        drop(seen);
        obs.items
            .borrow_mut()
            .push(json!({"sceneItemId": done.item, "sourceName": "Game cutout 1"}));
        obs.seen.borrow_mut().clear();
        let kept = run(remove(&obs, "c1", &done, &[])).unwrap();
        assert!(kept.is_empty());
        let kinds: Vec<String> = obs.seen.borrow().iter().map(|s| s.0.clone()).collect();
        assert_eq!(kinds, ["GetSceneItemList", "GetSourceFilterList", "RemoveSceneItem"]);
    }

    #[test]
    fn a_failure_after_each_write_unwinds_newest_first() {
        for failing in [
            "GetSourceFilterList",
            "CreateSourceFilter",
            "SetSceneItemTransform",
            "SetSceneItemEnabled",
        ] {
            let obs = Obs::default();
            *obs.fail.borrow_mut() = Some(failing);
            let mut recipe = rounded();
            recipe.backend = Backend::Builtin;
            let plan = resolve(&recipe, &caps());
            let done = run(apply(&obs, "c1", steps(&plan, &recipe, &names()), receipt()));
            assert_eq!(done.state, "failed", "{failing}");
            assert_eq!(done.failed.as_deref(), Some(failing));
            assert!(done.owned.is_empty());
            let seen = obs.seen.borrow();
            if failing == "GetSourceFilterList" {
                assert!(!seen.iter().any(|(kind, _)| kind == "SetSceneItemEnabled"));
            }
            let removes: Vec<&str> = seen
                .iter()
                .map(|s| s.0.as_str())
                .filter(|k| k.starts_with("Remove"))
                .collect();
            assert_eq!(removes.first(), Some(&"RemoveSceneItem"), "{failing}");
            assert_eq!(removes, ["RemoveSceneItem"], "{failing}");
            // Nothing on the master.
            assert!(!seen
                .iter()
                .any(|s| s.0.starts_with("Remove") && (s.1["inputName"] == "Game" || s.1["sourceName"] == "Game")));
        }
    }

    #[test]
    fn remove_keeps_an_item_that_changed_since() {
        let obs = Obs::default();
        let mut done = receipt();
        done.item = Some(7);
        done.owned = vec![Owned::Input {
            name: "Game cutout 1".into(),
        }];
        obs.items
            .borrow_mut()
            .push(json!({"sceneItemId": 7, "sourceName": "Something else"}));
        let kept = run(remove(&obs, "c1", &done, &[])).unwrap();
        assert_eq!(kept, ["Something else"]);
        assert!(!obs.seen.borrow().iter().any(|s| s.0.starts_with("Remove")));
    }

    #[test]
    fn profiles_keep_geometry_only_and_need_the_current_revision() {
        let folder = std::env::temp_dir().join(format!("streamerz-hud-{}", crate::engine::uuid()));
        let mut recipe = rounded();
        recipe.shape = Shape {
            kind: ShapeKind::Image,
            radius_px: 0,
            feather_px: 0,
            asset_id: Some("private-asset".into()),
        };
        let p = save_profile(&folder, None, None, "Valorant", &recipe).unwrap();
        assert_eq!(p.recipe.shape.asset_id, None);
        let text = std::fs::read_to_string(folder.join("hud-profiles.json")).unwrap();
        assert!(!text.contains("private-asset"));
        assert!(save_profile(&folder, Some(&p.id), Some(0), "Valorant", &recipe).is_err());
        let p2 = save_profile(&folder, Some(&p.id), Some(1), "Valorant 2", &recipe).unwrap();
        assert_eq!(p2.revision, 2);
        assert_eq!(profiles(&folder).len(), 1);
        let path = mask_file(&folder, &rounded().shape, 40, 30).unwrap();
        assert!(path.starts_with(&folder));
        assert_eq!(&std::fs::read(&path).unwrap()[..4], b"\x89PNG");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
