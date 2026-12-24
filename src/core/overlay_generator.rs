//! Brand color extractor, WCAG 2.2 contrast checker, smart suggestions and local 7-type overlay
//! generator. Runs entirely offline with zero network calls and zero toolkit dependencies.

use super::actions::enc;
use super::overlay_templates::{self, BuildSpec, Colors, Layout, OverlayType, Preset, Role};
use crate::engine::Engine;
use crate::groups;
use crate::i18n::{tr, trf};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use streamerz_common::color::{
    self, composite_over, contrast_f64, fix_contrast as color_fix_contrast, parse_hex, parse_hex_rgba, to_hex, Look,
    Rgb, Tones,
};
use streamerz_common::picture;

pub const DOMAIN: &str = "overlay_generator";

/// Hard safety caps checked before image decoding.
pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: u64 = 24_000_000;
const SCALE_SIDE: u32 = 128;
const MAX_DRAFTS: usize = 8;
const MAX_THUMBS: usize = 16;

/// Supported palette sources in Step 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaletteSource {
    Theme,
    Overlay,
    Image,
}

impl PaletteSource {
    pub fn id(self) -> &'static str {
        match self {
            PaletteSource::Theme => "theme",
            PaletteSource::Overlay => "overlay",
            PaletteSource::Image => "image",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "theme" | "streamerz" => Some(PaletteSource::Theme),
            "overlay" | "existing" | "existing_overlay" => Some(PaletteSource::Overlay),
            "image" | "file" | "picture" => Some(PaletteSource::Image),
            _ => None,
        }
    }
}

/// Wizard step identifiers matching Design Spec Section 6.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Colors,
    Type,
    Customize,
}

impl Step {
    pub fn id(self) -> &'static str {
        match self {
            Step::Colors => "colors",
            Step::Type => "type",
            Step::Customize => "customize",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "colors" | "1" => Some(Step::Colors),
            "type" | "2" => Some(Step::Type),
            "customize" | "3" => Some(Step::Customize),
            _ => None,
        }
    }
}

/// WCAG 2.2 usage class for a evaluated pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContrastUsage {
    Normal,
    Large,
    Graphic,
}

impl ContrastUsage {
    pub fn minimum(self) -> f64 {
        match self {
            ContrastUsage::Normal => 4.5,
            ContrastUsage::Large | ContrastUsage::Graphic => 3.0,
        }
    }
}

/// Result of checking one foreground/background pair under WCAG 2.2.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContrastCheck {
    pub foreground: Role,
    pub background: Role,
    pub usage: ContrastUsage,
    pub ratio: Option<f64>,
    pub minimum: f64,
    pub state: String,
    pub label: String,
}

/// Output of palette extraction from any source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedPalette {
    pub colors: Colors,
    pub filled: Vec<Role>,
    pub detected_clusters: usize,
    pub note: String,
}

/// The colours an overlay starts with: its style's, with the main and second colour of My look when they are set.
pub fn starting_palette(config: &crate::Config, preset: Preset) -> Colors {
    let mut colors = preset.verified_palette();
    let mut own = false;
    for (key, role) in [("main", Role::Primary), ("second", Role::Accent)] {
        if let Some(hex) = config.look.get(key).and_then(Value::as_str) {
            colors.set(role, hex.to_owned());
            own = true;
        }
    }
    match own {
        true => fix_palette_contrast(&colors, preset, preset.default_opacity(), true, Some(Role::Text)),
        false => colors,
    }
}

/// Resolved Streamerz desktop/zinc palette mapped directly to the five overlay roles.
pub fn theme_palette(config: &crate::Config) -> ExtractedPalette {
    let appearance = crate::host::appearance(config);
    palette_from_appearance(&appearance)
}

/// Pure mapping from an appearance JSON snapshot (same `Tones::of` math GPUI uses).
pub fn palette_from_appearance(appearance: &Value) -> ExtractedPalette {
    let look = Look::from_appearance(appearance);
    let tones = Tones::of(&look);
    ExtractedPalette {
        colors: Colors {
            primary: to_hex(tones.primary),
            accent: to_hex(tones.link),
            background: to_hex(tones.background),
            surface: to_hex(tones.muted),
            text: to_hex(tones.foreground),
        },
        filled: Vec::new(),
        detected_clusters: 5,
        note: String::new(),
    }
}

/// Reads declared color settings and saved values from an installed overlay without executing any
/// script. Prefers exact role matches, fills remaining roles in order, and falls back to `fallback`.
pub fn extract_from_overlay(
    config: &crate::Config,
    group: &str,
    fallback: &Colors,
) -> Result<ExtractedPalette, String> {
    if group.trim().is_empty() || !groups::has_overlay(config, group) {
        return Err(format!("no overlay named {group}"));
    }
    let meta = groups::meta(config, group);
    let values = groups::values(config, group);
    let mut exact: HashMap<Role, String> = HashMap::new();
    let mut extras: Vec<String> = Vec::new();

    for def in &meta.variables {
        if def.kind != groups::Kind::Color {
            continue;
        }
        let raw = values
            .get(&def.name)
            .and_then(Value::as_str)
            .or_else(|| def.default.as_str())
            .unwrap_or_default();
        let Some((rgb, _)) = parse_hex_rgba(raw) else {
            continue;
        };
        let hex = to_hex(rgb);
        let role = match_role_name(&def.name).or_else(|| match_role_name(&def.label));
        if let Some(role) = role {
            exact.entry(role).or_insert(hex);
        } else if !extras.contains(&hex) {
            extras.push(hex);
        }
    }

    let mut colors = fallback.clone();
    let mut filled = Vec::new();
    let mut extra_iter = extras.into_iter();
    let mut matched = 0usize;
    for role in Role::ALL {
        if let Some(hex) = exact.get(&role) {
            colors.set(role, hex.clone());
            matched += 1;
        } else if let Some(hex) = extra_iter.next() {
            colors.set(role, hex);
            matched += 1;
        } else {
            filled.push(role);
        }
    }
    let note = if filled.is_empty() {
        String::new()
    } else {
        tr("overlays.generate.filled_note").to_owned()
    };
    Ok(ExtractedPalette {
        colors,
        filled,
        detected_clusters: matched,
        note,
    })
}

fn match_role_name(name: &str) -> Option<Role> {
    let lower = name.trim().to_ascii_lowercase();
    if lower.contains("primary") || lower.contains("brand") || lower.contains("main") {
        Some(Role::Primary)
    } else if lower.contains("accent") || lower.contains("highlight") || lower.contains("secondary") {
        Some(Role::Accent)
    } else if lower.contains("surface") || lower.contains("card") || lower.contains("panel") || lower.contains("box") {
        Some(Role::Surface)
    } else if lower.contains("background") || lower == "bg" || lower.ends_with("bg") || lower.starts_with("bg_") {
        Some(Role::Background)
    } else if lower.contains("text") || lower.contains("foreground") || lower == "fg" || lower.contains("font") {
        Some(Role::Text)
    } else {
        None
    }
}

/// One 4-bit sRGB histogram bin (`16 * 16 * 16 = 4096` bins).
#[derive(Clone, Copy, Debug, Default)]
struct Bin {
    r_bin: u8,
    g_bin: u8,
    b_bin: u8,
    sum_r: f64,
    sum_g: f64,
    sum_b: f64,
    weight: f64,
}

#[derive(Clone, Copy, Debug)]
struct Cluster {
    rgb: Rgb,
    weight: f64,
}

/// Deterministic 4-bit weighted median-cut clustering over an RGBA pixel buffer (already scaled
/// to `<= 128` pixels on the longer side). Ignores pixels with `alpha < 128` (below half opacity).
pub fn extract_from_rgba(width: u32, height: u32, rgba: &[u8], fallback: &Colors) -> Result<ExtractedPalette, String> {
    if width == 0 || height == 0 || rgba.len() < (width as usize) * (height as usize) * 4 {
        return Err("image has no pixels".into());
    }
    let (sw, sh, scaled) = if width.max(height) > SCALE_SIDE {
        picture::downscale_rgba(width, height, rgba, SCALE_SIDE)
    } else {
        (width, height, rgba.to_vec())
    };
    let mut bins = vec![Bin::default(); 4096];
    for r in 0..16u8 {
        for g in 0..16u8 {
            for b in 0..16u8 {
                let idx = ((r as usize) << 8) | ((g as usize) << 4) | (b as usize);
                bins[idx].r_bin = r;
                bins[idx].g_bin = g;
                bins[idx].b_bin = b;
            }
        }
    }
    let mut total_weight = 0.0f64;
    for px in scaled.as_chunks::<4>().0.iter().take((sw * sh) as usize) {
        if px[3] < 128 {
            continue;
        }
        let w = f64::from(px[3]) / 255.0;
        let idx = (((px[0] >> 4) as usize) << 8) | (((px[1] >> 4) as usize) << 4) | ((px[2] >> 4) as usize);
        let bin = &mut bins[idx];
        bin.sum_r += (f64::from(px[0]) / 255.0) * w;
        bin.sum_g += (f64::from(px[1]) / 255.0) * w;
        bin.sum_b += (f64::from(px[2]) / 255.0) * w;
        bin.weight += w;
        total_weight += w;
    }
    let active: Vec<Bin> = bins.into_iter().filter(|b| b.weight > 0.0).collect();
    if active.is_empty() || total_weight <= 0.0 {
        return Err("image has no visible opaque pixels".into());
    }

    // Weighted median-cut into up to 8 clusters.
    let mut boxes: Vec<Vec<Bin>> = vec![active];
    while boxes.len() < 8 {
        // Pick the splittable box with highest weight (ties broken by lowest RGB order).
        let Some((split_idx, _)) = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .max_by(|(_, a), (_, b)| {
                let wa: f64 = a.iter().map(|x| x.weight).sum();
                let wb: f64 = b.iter().map(|x| x.weight).sum();
                wa.total_cmp(&wb).then_with(|| {
                    let ka = (a[0].r_bin, a[0].g_bin, a[0].b_bin);
                    let kb = (b[0].r_bin, b[0].g_bin, b[0].b_bin);
                    kb.cmp(&ka)
                })
            })
        else {
            break;
        };

        let mut target = boxes.swap_remove(split_idx);
        let (mut rmin, mut rmax) = (15u8, 0u8);
        let (mut gmin, mut gmax) = (15u8, 0u8);
        let (mut bmin, mut bmax) = (15u8, 0u8);
        for bin in &target {
            rmin = rmin.min(bin.r_bin);
            rmax = rmax.max(bin.r_bin);
            gmin = gmin.min(bin.g_bin);
            gmax = gmax.max(bin.g_bin);
            bmin = bmin.min(bin.b_bin);
            bmax = bmax.max(bin.b_bin);
        }
        let dr = rmax - rmin;
        let dg = gmax - gmin;
        let db = bmax - bmin;
        // Widest channel, RGB order for ties.
        let channel = if dr >= dg && dr >= db {
            0
        } else if dg >= db {
            1
        } else {
            2
        };
        target.sort_by_key(|bin| match channel {
            0 => (bin.r_bin, bin.g_bin, bin.b_bin),
            1 => (bin.g_bin, bin.r_bin, bin.b_bin),
            _ => (bin.b_bin, bin.r_bin, bin.g_bin),
        });
        let box_weight: f64 = target.iter().map(|b| b.weight).sum();
        let half = box_weight * 0.5;
        let mut acc = 0.0;
        let mut cut = 1usize;
        for (idx, bin) in target.iter().enumerate() {
            acc += bin.weight;
            if acc >= half {
                cut = (idx + 1).clamp(1, target.len() - 1);
                break;
            }
        }
        let right = target.split_off(cut);
        boxes.push(target);
        boxes.push(right);
    }

    let mut clusters: Vec<Cluster> = boxes
        .into_iter()
        .filter_map(|b| {
            let weight: f64 = b.iter().map(|x| x.weight).sum();
            if weight <= 0.0 {
                return None;
            }
            let r = (b.iter().map(|x| x.sum_r).sum::<f64>() / weight).clamp(0.0, 1.0) as f32;
            let g = (b.iter().map(|x| x.sum_g).sum::<f64>() / weight).clamp(0.0, 1.0) as f32;
            let bl = (b.iter().map(|x| x.sum_b).sum::<f64>() / weight).clamp(0.0, 1.0) as f32;
            Some(Cluster {
                rgb: [r, g, bl],
                weight,
            })
        })
        .collect();

    // Rank by weight descending, then RGB ascending.
    let rgb_key = |c: Rgb| -> (u8, u8, u8) {
        (
            (c[0] * 255.0).round() as u8,
            (c[1] * 255.0).round() as u8,
            (c[2] * 255.0).round() as u8,
        )
    };
    clusters.sort_by(|a, b| {
        b.weight
            .total_cmp(&a.weight)
            .then_with(|| rgb_key(a.rgb).cmp(&rgb_key(b.rgb)))
    });

    Ok(assign_roles(&clusters, fallback))
}

fn chroma(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn sq_dist(a: Rgb, b: Rgb) -> f64 {
    let dr = f64::from(a[0] - b[0]);
    let dg = f64::from(a[1] - b[1]);
    let db = f64::from(a[2] - b[2]);
    dr * dr + dg * dg + db * db
}

/// Assigns up to 8 ranked clusters to the 5 roles per Design Spec Section 4, filling missing roles
/// from `fallback` and recording which roles were filled.
fn assign_roles(clusters: &[Cluster], fallback: &Colors) -> ExtractedPalette {
    let mut colors = fallback.clone();
    let mut filled = Vec::new();
    let mut used = vec![false; clusters.len()];

    // Flat single-cluster image: retain detected color and fill the remaining roles.
    if clusters.len() == 1 {
        let only = clusters[0].rgb;
        if chroma(only) > 0.16 {
            colors.primary = to_hex(only);
            filled.extend([Role::Accent, Role::Background, Role::Surface, Role::Text]);
        } else {
            colors.background = to_hex(only);
            filled.extend([Role::Primary, Role::Accent, Role::Surface, Role::Text]);
        }
        return ExtractedPalette {
            colors,
            filled,
            detected_clusters: 1,
            note: tr("overlays.generate.filled_note").to_owned(),
        };
    }

    // 1. Background: most prevalent neutral (chroma <= 0.16), falling back to the largest cluster.
    let bg_idx = clusters
        .iter()
        .enumerate()
        .find(|(_, c)| chroma(c.rgb) <= 0.16)
        .map(|(i, _)| i)
        .unwrap_or(0);
    used[bg_idx] = true;
    let bg_rgb = clusters[bg_idx].rgb;
    colors.background = to_hex(bg_rgb);

    // 2. Primary: strongest remaining chromatic cluster by weight * channel range.
    let primary_idx = clusters
        .iter()
        .enumerate()
        .filter(|(i, c)| !used[*i] && chroma(c.rgb) > 0.08)
        .max_by(|(_, a), (_, b)| {
            let sa = a.weight * f64::from(chroma(a.rgb));
            let sb = b.weight * f64::from(chroma(b.rgb));
            sa.total_cmp(&sb)
        })
        .map(|(i, _)| i);
    let primary_rgb = if let Some(idx) = primary_idx {
        used[idx] = true;
        colors.primary = to_hex(clusters[idx].rgb);
        clusters[idx].rgb
    } else {
        filled.push(Role::Primary);
        parse_hex(&colors.primary).unwrap_or([0.23, 0.51, 0.96])
    };

    // 3. Accent: remaining cluster farthest from Primary by squared RGB distance.
    let accent_idx = clusters
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .max_by(|(_, a), (_, b)| sq_dist(a.rgb, primary_rgb).total_cmp(&sq_dist(b.rgb, primary_rgb)))
        .map(|(i, _)| i);
    if let Some(idx) = accent_idx {
        used[idx] = true;
        colors.accent = to_hex(clusters[idx].rgb);
    } else {
        filled.push(Role::Accent);
    }

    // 4. Surface: distinct low-chroma cluster nearest to Background.
    let surface_idx = clusters
        .iter()
        .enumerate()
        .filter(|(i, c)| !used[*i] && chroma(c.rgb) <= 0.25 && sq_dist(c.rgb, bg_rgb) > 0.001)
        .min_by(|(_, a), (_, b)| sq_dist(a.rgb, bg_rgb).total_cmp(&sq_dist(b.rgb, bg_rgb)))
        .map(|(i, _)| i);
    let surface_rgb = if let Some(idx) = surface_idx {
        used[idx] = true;
        colors.surface = to_hex(clusters[idx].rgb);
        clusters[idx].rgb
    } else {
        filled.push(Role::Surface);
        // Keep a coherent surface close to the detected background if fallback clashes wildly.
        let fallback_surface = parse_hex(&colors.surface).unwrap_or(bg_rgb);
        if contrast_f64(fallback_surface, bg_rgb) > 4.0 {
            let shift = if color::luminance_f64(bg_rgb) < 0.5 {
                [1.0; 3]
            } else {
                [0.0; 3]
            };
            let derived = color::mix(bg_rgb, shift, 0.12);
            colors.surface = to_hex(derived);
            derived
        } else {
            fallback_surface
        }
    };

    // 5. Text: remaining cluster with highest minimum contrast against Background and Surface.
    let text_idx = clusters
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .max_by(|(_, a), (_, b)| {
            let ca = contrast_f64(a.rgb, bg_rgb).min(contrast_f64(a.rgb, surface_rgb));
            let cb = contrast_f64(b.rgb, bg_rgb).min(contrast_f64(b.rgb, surface_rgb));
            ca.total_cmp(&cb)
        })
        .filter(|(_, c)| contrast_f64(c.rgb, bg_rgb).min(contrast_f64(c.rgb, surface_rgb)) >= 3.0)
        .map(|(i, _)| i);
    if let Some(idx) = text_idx {
        used[idx] = true;
        colors.text = to_hex(clusters[idx].rgb);
    } else {
        filled.push(Role::Text);
        // Use fallback text if readable, else pick crisp light/dark endpoint.
        let fb_text = parse_hex(&colors.text).unwrap_or([0.96; 3]);
        if contrast_f64(fb_text, surface_rgb) < 4.5 {
            let best = color_fix_contrast(fb_text, surface_rgb, 4.5);
            colors.text = to_hex(best);
        }
    }

    let note = if filled.is_empty() {
        String::new()
    } else {
        tr("overlays.generate.filled_note").to_owned()
    };
    ExtractedPalette {
        colors,
        filled,
        detected_clusters: clusters.len(),
        note,
    }
}

/// Validates size (<=16 MiB) and header dimensions (<=24 MP) before decoding PNG or BMP bytes into a
/// palette plus an optional scaled PNG thumbnail.
pub fn extract_from_image_bytes(bytes: &[u8], fallback: &Colors) -> Result<(ExtractedPalette, Vec<u8>), String> {
    if bytes.is_empty() {
        return Err("image file is empty".into());
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(format!("image exceeds {} MiB limit", MAX_IMAGE_BYTES / (1024 * 1024)));
    }
    let Some((format, width, height)) = picture::size(bytes) else {
        return Err("unsupported or broken image format (use PNG, JPEG, WebP or BMP)".into());
    };
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err("image exceeds 24 megapixel limit".into());
    }
    let (_, sw, sh, rgba) = match format {
        picture::Format::Png | picture::Format::Bmp => picture::decode_scaled(bytes, MAX_IMAGE_PIXELS, SCALE_SIDE)
            .map_err(|e| format!("could not decode image: {e}"))?,
        picture::Format::Jpeg | picture::Format::Webp => {
            return Err(format!(
                "{} decoding requires a PNG or BMP image in headless mode",
                format.mime()
            ));
        }
    };
    let extracted = extract_from_rgba(sw, sh, &rgba, fallback)?;
    let thumb = picture::write_png(sw, sh, &rgba);
    Ok((extracted, thumb))
}

/// Async version that also decodes JPEG and WebP via headless Chromium canvas when available,
/// after checking the 16 MiB and 24 MP bounds first.
pub async fn extract_from_image_bytes_async(
    bytes: &[u8],
    fallback: &Colors,
) -> Result<(ExtractedPalette, Vec<u8>), String> {
    if bytes.is_empty() {
        return Err("image file is empty".into());
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(format!("image exceeds {} MiB limit", MAX_IMAGE_BYTES / (1024 * 1024)));
    }
    let Some((format, width, height)) = picture::size(bytes) else {
        return Err("unsupported or broken image format (use PNG, JPEG, WebP or BMP)".into());
    };
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err("image exceeds 24 megapixel limit".into());
    }
    if matches!(format, picture::Format::Png | picture::Format::Bmp) {
        return extract_from_image_bytes(bytes, fallback);
    }
    let png = crate::overlay_shot::transcode_to_png(bytes, format.mime(), SCALE_SIDE).await?;
    extract_from_image_bytes(&png, fallback)
}

/// Evaluates WCAG 2.2 contrast pairs for the current palette, preset, opacity and solid-background
/// choice. Uses unrounded linearized sRGB luminances (`4.5:1` normal, `3:1` large/graphic).
pub fn evaluate_contrast(
    colors: &Colors,
    preset: Preset,
    surface_opacity: f32,
    solid_background: bool,
) -> Vec<ContrastCheck> {
    let rgb = |role: Role| parse_hex(colors.get(role)).unwrap_or([0.0; 3]);
    let bg_rgb = rgb(Role::Background);
    let surface_rgb = rgb(Role::Surface);
    let opacity = surface_opacity.clamp(0.15, 1.0);
    let surface_over_live_video = !solid_background && opacity < 0.995;
    let effective_surface = if solid_background {
        composite_over(surface_rgb, opacity, bg_rgb)
    } else {
        surface_rgb
    };

    let check = |fg: Role, bg: Role, usage: ContrastUsage, unknown_backdrop: bool| -> ContrastCheck {
        let min = usage.minimum();
        if unknown_backdrop {
            let pair_name = format!("{} / {}", role_label(fg), role_label(bg));
            return ContrastCheck {
                foreground: fg,
                background: bg,
                usage,
                ratio: None,
                minimum: min,
                state: "unknown".into(),
                label: trf("overlays.generate.pair_unknown", &[("pair", &pair_name)]),
            };
        }
        let fg_c = rgb(fg);
        let bg_c = if bg == Role::Surface {
            effective_surface
        } else {
            rgb(bg)
        };
        let ratio = contrast_f64(fg_c, bg_c);
        let pass = ratio >= min;
        let state = if pass { "pass" } else { "fail" };
        let shown_ratio = format!("{ratio:.2}");
        let result = if pass {
            "AA"
        } else {
            tr("overlays.generate.needs_contrast")
        };
        let label = trf(
            "overlays.generate.ratio",
            &[
                ("foreground", role_label(fg)),
                ("background", role_label(bg)),
                ("ratio", &shown_ratio),
                ("result", result),
            ],
        );
        ContrastCheck {
            foreground: fg,
            background: bg,
            usage,
            ratio: Some((ratio * 1000.0).round() / 1000.0),
            minimum: min,
            state: state.into(),
            label,
        }
    };

    let mut pairs = vec![
        check(
            Role::Text,
            Role::Surface,
            ContrastUsage::Normal,
            surface_over_live_video,
        ),
        check(Role::Text, Role::Background, ContrastUsage::Normal, false),
        check(
            Role::Accent,
            Role::Surface,
            ContrastUsage::Graphic,
            surface_over_live_video,
        ),
        check(Role::Primary, Role::Background, ContrastUsage::Graphic, false),
    ];
    if preset.has_primary_band() {
        pairs.push(check(Role::Text, Role::Primary, ContrastUsage::Large, false));
    }
    pairs
}

fn role_label(role: Role) -> &'static str {
    match role {
        Role::Primary => tr("overlays.generate.role.primary"),
        Role::Accent => tr("overlays.generate.role.accent"),
        Role::Background => tr("overlays.generate.role.background"),
        Role::Surface => tr("overlays.generate.role.surface"),
        Role::Text => tr("overlays.generate.role.text"),
    }
}

/// Fixes failing contrast pairs by moving only foreground roles (`Text`, `Accent`, `Primary`) toward
/// the better readable endpoint so every provable pair passes its exact WCAG 2.2 threshold.
pub fn fix_palette_contrast(
    colors: &Colors,
    preset: Preset,
    surface_opacity: f32,
    solid_background: bool,
    only_role: Option<Role>,
) -> Colors {
    let mut out = colors.clone();
    let opacity = surface_opacity.clamp(0.15, 1.0);
    let bg_rgb = parse_hex(&out.background).unwrap_or([0.1; 3]);
    let raw_surface = parse_hex(&out.surface).unwrap_or([0.16; 3]);
    let effective_surface = if solid_background {
        composite_over(raw_surface, opacity, bg_rgb)
    } else {
        raw_surface
    };

    let wants = |role: Role| only_role.is_none_or(|r| r == role);

    if wants(Role::Text) {
        let mut text = parse_hex(&out.text).unwrap_or([0.95; 3]);
        // Must satisfy 4.5:1 on both Surface (when opaque/solid) and Background.
        let targets: Vec<Rgb> = if solid_background || opacity >= 0.995 {
            vec![effective_surface, bg_rgb]
        } else {
            vec![bg_rgb]
        };
        let passing = |c: Rgb| targets.iter().all(|bg| contrast_f64(c, *bg) >= 4.5);
        if !passing(text) {
            let fixed = color_fix_contrast(text, targets[0], 4.5);
            text = if passing(fixed) {
                fixed
            } else {
                // Pick white or black whichever has higher minimum contrast across all targets.
                let w_min = targets
                    .iter()
                    .map(|bg| contrast_f64([1.0; 3], *bg))
                    .fold(21.0, f64::min);
                let b_min = targets
                    .iter()
                    .map(|bg| contrast_f64([0.0; 3], *bg))
                    .fold(21.0, f64::min);
                if w_min >= b_min {
                    [1.0; 3]
                } else {
                    [0.0; 3]
                }
            };
            out.text = to_hex(text);
        }
    }

    if wants(Role::Accent) && (solid_background || opacity >= 0.995) {
        let accent = parse_hex(&out.accent).unwrap_or([0.4; 3]);
        if contrast_f64(accent, effective_surface) < 3.0 {
            out.accent = to_hex(color_fix_contrast(accent, effective_surface, 3.0));
        }
    }

    if wants(Role::Primary) {
        let primary = parse_hex(&out.primary).unwrap_or([0.23, 0.51, 0.96]);
        if contrast_f64(primary, bg_rgb) < 3.0 {
            out.primary = to_hex(color_fix_contrast(primary, bg_rgb, 3.0));
        }
        if preset.has_primary_band() {
            let text = parse_hex(&out.text).unwrap_or([0.95; 3]);
            let primary_now = parse_hex(&out.primary).unwrap_or(primary);
            if contrast_f64(text, primary_now) < 3.0 {
                // Adjust primary slightly toward opposite luminance of text if still readable on bg.
                let alt = color_fix_contrast(primary_now, text, 3.0);
                if contrast_f64(alt, bg_rgb) >= 3.0 {
                    out.primary = to_hex(alt);
                }
            }
        }
    }

    out
}

/// Checks installed overlays for an explicit template ID or known example slug (never classifying
/// arbitrary custom pages as a known type).
fn installed_types(config: &crate::Config) -> (HashSet<OverlayType>, bool) {
    let mut found = HashSet::new();
    let mut has_unknown = false;
    for group in groups::all(config) {
        if !groups::has_overlay(config, &group) {
            continue;
        }
        let meta = groups::meta(config, &group);
        let id = meta.template.id.to_ascii_lowercase();
        let matched = if id.contains("gen-page") {
            Some(OverlayType::Page)
        } else if id.contains("gen-alerts") || id.ends_with("alert-box") || id.ends_with(":alerts") {
            Some(OverlayType::Alerts)
        } else if id.contains("gen-chat") || id.ends_with("chat-overlay") || id.ends_with("flying-chat") {
            Some(OverlayType::Chat)
        } else if id.contains("gen-camera") || id.contains("cam-frame") {
            Some(OverlayType::Camera)
        } else if id.contains("gen-goal") || id.ends_with("goal-bar") || id.ends_with("subathon") {
            Some(OverlayType::Goal)
        } else if id.contains("gen-music") || id.ends_with("now-playing") {
            Some(OverlayType::Music)
        } else if id.contains("gen-poll") || id.ends_with(":poll") {
            Some(OverlayType::Poll)
        } else if id.contains("gen-starting") || id.ends_with("starting-soon") {
            Some(OverlayType::Starting)
        } else {
            None
        };
        if let Some(kind) = matched {
            found.insert(kind);
        } else {
            has_unknown = true;
        }
    }
    (found, has_unknown)
}

fn health(state: &str, text: impl Into<String>, reason: impl Into<String>) -> Value {
    json!({"state": state, "text": text.into(), "reason": reason.into()})
}

/// Ranks up to 3 missing high-value overlays first based on connected platforms, music setup and
/// installed overlays (zero network activity), followed by all remaining types without duplicates.
pub fn suggestions(engine: &Rc<Engine>) -> Vec<Value> {
    let config = engine.config();
    let (installed, has_unknown) = installed_types(&config);
    let connected_chats: usize = crate::engine::chatlog::PLATFORMS
        .iter()
        .filter(|p| engine.chat_connected(p))
        .count();
    let any_events = connected_chats > 0
        || engine.twitch_connected()
        || config.youtube.broadcaster.is_some()
        || config.kick.broadcaster.is_some();
    let music_ready =
        config.spotify.enabled || config.spotify.local_monitor || crate::pear::status(engine)["connected"] == true;
    let obs_ready = engine.obs_connected(None);
    let has_portrait_overlay = groups::all(&config).into_iter().any(|g| {
        groups::meta(&config, &g)
            .template
            .pages
            .iter()
            .any(|p| p.height > p.width && p.width > 0)
    });

    struct Scored {
        kind: OverlayType,
        score: u8,
        catalog_idx: usize,
        installed_state: &'static str,
        reason: String,
        sample: String,
        requirements: Vec<Value>,
    }

    let mut items: Vec<Scored> = OverlayType::ALL
        .iter()
        .enumerate()
        .map(|(catalog_idx, &kind)| {
            let is_installed = installed.contains(&kind);
            let installed_state = if is_installed {
                "yes"
            } else if has_unknown {
                "unknown"
            } else {
                "no"
            };
            let (input_match, canvas_match, reason, sample, requirements) = match kind {
                OverlayType::Alerts => (
                    any_events,
                    false,
                    if any_events {
                        tr("overlays.generate.reason.alerts_ready").to_owned()
                    } else {
                        tr("overlays.generate.reason.alerts_offline").to_owned()
                    },
                    tr("overlays.generate.sample.alerts").to_owned(),
                    vec![health(
                        if any_events { "up" } else { "unset" },
                        tr("overlays.generate.req.events"),
                        if any_events {
                            ""
                        } else {
                            tr("overlays.generate.req.events_hint")
                        },
                    )],
                ),
                OverlayType::Chat => (
                    connected_chats >= 2,
                    false,
                    if connected_chats >= 2 {
                        tr("overlays.generate.reason.chat_multi").to_owned()
                    } else {
                        tr("overlays.generate.reason.chat_single").to_owned()
                    },
                    tr("overlays.generate.sample.chat").to_owned(),
                    vec![health(
                        if connected_chats > 0 { "up" } else { "unset" },
                        tr("overlays.generate.req.chat"),
                        if connected_chats > 0 {
                            ""
                        } else {
                            tr("overlays.generate.req.chat_hint")
                        },
                    )],
                ),
                OverlayType::Camera => (
                    obs_ready,
                    has_portrait_overlay,
                    if has_portrait_overlay {
                        tr("overlays.generate.reason.camera_portrait").to_owned()
                    } else {
                        tr("overlays.generate.reason.camera_general").to_owned()
                    },
                    tr("overlays.generate.sample.camera").to_owned(),
                    vec![health(
                        if obs_ready { "up" } else { "standby" },
                        "OBS Studio",
                        if obs_ready {
                            ""
                        } else {
                            tr("overlays.generate.req.obs_hint")
                        },
                    )],
                ),
                OverlayType::Goal => (
                    any_events,
                    false,
                    tr("overlays.generate.reason.goal").to_owned(),
                    tr("overlays.generate.sample.goal").to_owned(),
                    vec![health(
                        if any_events { "up" } else { "unset" },
                        tr("overlays.generate.req.events"),
                        if any_events {
                            ""
                        } else {
                            tr("overlays.generate.req.events_hint")
                        },
                    )],
                ),
                OverlayType::Music => (
                    music_ready,
                    false,
                    if music_ready {
                        tr("overlays.generate.reason.music_ready").to_owned()
                    } else {
                        tr("overlays.generate.reason.music_offline").to_owned()
                    },
                    tr("overlays.generate.sample.music").to_owned(),
                    vec![health(
                        if music_ready { "up" } else { "unset" },
                        tr("overlays.generate.req.music"),
                        if music_ready {
                            ""
                        } else {
                            tr("overlays.generate.req.music_hint")
                        },
                    )],
                ),
                OverlayType::Poll => (
                    connected_chats > 0,
                    false,
                    tr("overlays.generate.reason.poll").to_owned(),
                    tr("overlays.generate.sample.poll").to_owned(),
                    vec![health(
                        if connected_chats > 0 { "up" } else { "unset" },
                        tr("overlays.generate.req.chat"),
                        if connected_chats > 0 {
                            ""
                        } else {
                            tr("overlays.generate.req.chat_hint")
                        },
                    )],
                ),
                OverlayType::Page => (
                    any_events || obs_ready,
                    false,
                    tr("overlays.generate.reason.page").to_owned(),
                    tr("overlays.generate.sample.page").to_owned(),
                    vec![health(
                        if any_events { "up" } else { "unset" },
                        tr("overlays.generate.req.events"),
                        if any_events {
                            ""
                        } else {
                            tr("overlays.generate.req.events_hint")
                        },
                    )],
                ),
                OverlayType::Starting => (
                    true,
                    false,
                    tr("overlays.generate.reason.starting").to_owned(),
                    tr("overlays.generate.sample.starting").to_owned(),
                    vec![health("up", tr("overlays.generate.req.offline"), "")],
                ),
            };
            // Ranking: missing types first, then matching connected input, then canvas, then catalog order.
            // Starting Soon is always available as first fallback when nothing is connected.
            let missing_pts = if is_installed { 0 } else { 8 };
            let input_pts = if input_match {
                if kind == OverlayType::Starting && any_events {
                    1
                } else {
                    4
                }
            } else {
                0
            };
            let canvas_pts = if canvas_match { 2 } else { 0 };
            Scored {
                kind,
                score: missing_pts + input_pts + canvas_pts,
                catalog_idx,
                installed_state,
                reason,
                sample,
                requirements,
            }
        })
        .collect();

    items.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.catalog_idx.cmp(&b.catalog_idx)));

    let mut recommended_count = 0usize;
    items
        .into_iter()
        .map(|item| {
            let recommended = item.installed_state != "yes" && recommended_count < 3;
            if recommended {
                recommended_count += 1;
            }
            json!({
                "type": item.kind.id(),
                "title": tr(item.kind.label_key()),
                "reason": item.reason,
                "installed": item.installed_state,
                "recommended": recommended,
                "requirements": item.requirements,
                "sample": item.sample,
            })
        })
        .collect()
}

/// Collision-safe unique overlay name derived from `wanted`.
pub fn unique_name(config: &crate::Config, wanted: &str) -> Result<String, String> {
    let base = wanted.trim();
    if base.is_empty() {
        return Err(tr("lists.name_required").into());
    }
    if !groups::exists(config, base) {
        return Ok(base.to_owned());
    }
    (2..1000)
        .map(|n| format!("{base} {n}"))
        .find(|candidate| !groups::exists(config, candidate))
        .ok_or_else(|| "no unused overlay name available".into())
}

/// Creates a generated overlay atomically in `engine.config()`. Returns `(group, row_id, checks)`.
pub fn create_overlay(
    engine: &Rc<Engine>,
    spec: &BuildSpec,
    allow_rename_on_collision: bool,
) -> Result<(String, String, Vec<String>), String> {
    let wanted = spec.name.trim();
    if wanted.is_empty() {
        return Err(tr("lists.name_required").into());
    }
    if spec.layout.width == 0 || spec.layout.height == 0 || spec.layout.width > 16_384 || spec.layout.height > 16_384 {
        return Err("dimensions must be between 1 and 16384 pixels".into());
    }
    for role in Role::ALL {
        if parse_hex(spec.colors.get(role)).is_none() {
            return Err(format!("invalid hex color for {}", role.id()));
        }
    }
    let mut final_spec = spec.clone();
    let mut created_group = String::new();
    let mut err: Option<String> = None;
    engine.change(|config| {
        let name = if allow_rename_on_collision {
            match unique_name(config, wanted) {
                Ok(n) => n,
                Err(e) => {
                    err = Some(e);
                    return;
                }
            }
        } else if groups::exists(config, wanted) {
            let suggestion = unique_name(config, wanted).unwrap_or_else(|_| format!("{wanted} 2"));
            err = Some(format!("overlay '{wanted}' already exists (try '{suggestion}')"));
            return;
        } else {
            wanted.to_owned()
        };
        final_spec.name = name.clone();
        let built = overlay_templates::build(&final_spec);
        if let Err(e) = groups::set_meta(config, &name, built.meta) {
            err = Some(e);
            return;
        }
        if let Err(e) = groups::set_values(config, &name, built.values.into_iter().collect()) {
            groups::remove(config, &name);
            err = Some(e);
            return;
        }
        created_group = name;
    });
    if let Some(e) = err {
        return Err(e);
    }
    let checks = crate::package::checks(&engine.config(), &created_group);
    let row_id = format!("{}:{}", enc(&created_group), enc("index.html"));
    Ok((created_group, row_id, checks))
}

/// Safe OBS stage geometry summary for `prepare_ai` (zero pixels, settings, paths or URLs).
pub async fn safe_stage(engine: &Rc<Engine>, fallback_w: u32, fallback_h: u32) -> (Value, bool) {
    let default_stage = json!({
        "connectionRef": Value::Null,
        "sceneRef": Value::Null,
        "width": fallback_w.max(1),
        "height": fallback_h.max(1),
        "items": [],
    });
    if !engine.obs_connected(None) {
        return (default_stage, false);
    }
    let conn_id = engine
        .config()
        .obs
        .connections
        .iter()
        .filter_map(|c| c.get("id").and_then(Value::as_str))
        .find(|id| engine.obs_connected(Some(id)))
        .map(str::to_owned);
    let Some(conn_id) = conn_id else {
        return (default_stage, false);
    };
    let obs = engine.obs_start();
    let ours = super::obs_layout::Ours::of(&engine.config());
    let Ok(layout) = super::obs_layout::read(obs.as_ref(), Some(&conn_id), &json!({"filters": false}), ours).await
    else {
        return (default_stage, false);
    };
    let width = layout["canvas"]["width"]
        .as_u64()
        .unwrap_or(u64::from(fallback_w))
        .max(1);
    let height = layout["canvas"]["height"]
        .as_u64()
        .unwrap_or(u64::from(fallback_h))
        .max(1);
    let mut items = Vec::new();
    collect_stage_items(&layout["items"], None, &mut items);
    (
        json!({
            "connectionRef": format!("obs-conn-{}", short_ref(&conn_id)),
            "sceneRef": layout["scene"].as_str().map(|s| format!("scene-{}", short_ref(s))),
            "width": width,
            "height": height,
            "items": items,
        }),
        true,
    )
}

fn short_ref(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(text.as_bytes());
    format!("{:02x}{:02x}{:02x}{:02x}", hash[0], hash[1], hash[2], hash[3])
}

fn collect_stage_items(source_items: &Value, parent_ref: Option<&str>, out: &mut Vec<Value>) {
    for (idx, item) in source_items.as_array().into_iter().flatten().enumerate() {
        let kind = item["category"].as_str().unwrap_or("other");
        let safe_kind = if kind
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            && kind.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        {
            kind
        } else {
            "other"
        };
        let item_ref = format!("item-{}-{}", out.len() + 1, item["id"].as_u64().unwrap_or(idx as u64));
        let frame = &item["frame"];
        let crop = &item["crop"];
        out.push(json!({
            "ref": item_ref,
            "parentRef": parent_ref,
            "kind": safe_kind,
            "visible": item["visible"] != false,
            "x": frame["x"].as_f64().unwrap_or(0.0),
            "y": frame["y"].as_f64().unwrap_or(0.0),
            "width": frame["width"].as_f64().unwrap_or(0.0),
            "height": frame["height"].as_f64().unwrap_or(0.0),
            "rotation": item["rotation"].as_f64().unwrap_or(0.0),
            "crop": {
                "top": crop["top"].as_u64().unwrap_or(0),
                "right": crop["right"].as_u64().unwrap_or(0),
                "bottom": crop["bottom"].as_u64().unwrap_or(0),
                "left": crop["left"].as_u64().unwrap_or(0),
            }
        }));
        if item["items"].is_array() {
            collect_stage_items(&item["items"], Some(&item_ref), out);
        }
    }
}

/// Persistent in-memory generator draft so switching pages or resizing never loses user work.
#[derive(Clone, Debug)]
struct Draft {
    id: String,
    rev: u64,
    step: Step,
    dirty: bool,
    name: String,
    source: PaletteSource,
    source_ref: Option<String>,
    thumbnail_ref: Option<String>,
    extract_state: String,
    colors: Colors,
    filled: Vec<Role>,
    palette_undo: Vec<(Colors, Vec<Role>)>,
    preset: Preset,
    surface_opacity: f32,
    solid_background: bool,
    kind: Option<OverlayType>,
    layout: Layout,
    extras: BTreeMap<String, Value>,
    sample_id: String,
    preview_rev: u64,
    last_error: Option<Value>,
    created_requests: HashMap<String, String>,
}

impl Draft {
    fn new(id: String, config: &crate::Config) -> Self {
        let preset = Preset::Poster;
        Self {
            id,
            rev: 1,
            step: Step::Colors,
            dirty: false,
            name: String::new(),
            source: PaletteSource::Theme,
            source_ref: None,
            thumbnail_ref: None,
            extract_state: "ready".into(),
            colors: starting_palette(config, preset),
            filled: Vec::new(),
            palette_undo: Vec::new(),
            preset,
            surface_opacity: preset.default_opacity(),
            solid_background: false,
            kind: None,
            layout: Layout::for_type(OverlayType::Alerts, None),
            extras: BTreeMap::new(),
            sample_id: "default".into(),
            preview_rev: 1,
            last_error: None,
            created_requests: HashMap::new(),
        }
    }

    fn push_undo(&mut self) {
        if self.palette_undo.len() >= 10 {
            self.palette_undo.remove(0);
        }
        self.palette_undo.push((self.colors.clone(), self.filled.clone()));
    }

    fn bump(&mut self) {
        self.rev += 1;
        self.preview_rev += 1;
        self.dirty = true;
        self.last_error = None;
    }

    fn brief(&self, stage: Value) -> Result<Value, String> {
        let kind = self.kind.ok_or("choose an overlay type first")?;
        Ok(json!({
            "draftRef": self.id,
            "draftRev": self.rev,
            "colors": self.colors,
            "preset": self.preset.id(),
            "type": kind.id(),
            "layout": self.layout,
            "requires": kind.requires(),
            "stage": stage,
        }))
    }
}

/// Returns locally cached channel avatars for configured channels (zero network activity).
pub fn available_avatars(config: &crate::Config) -> Vec<Value> {
    let candidates: [(&str, String); 4] = [
        (
            "twitch",
            if !config.twitch.channel.trim().is_empty() {
                config.twitch.channel.trim().to_owned()
            } else {
                config
                    .twitch
                    .broadcaster
                    .as_ref()
                    .map(|b| b.login.clone())
                    .unwrap_or_default()
            },
        ),
        (
            "youtube",
            if !config.youtube.channel_id.trim().is_empty() {
                config.youtube.channel_id.trim().to_owned()
            } else {
                config
                    .youtube
                    .broadcaster
                    .as_ref()
                    .map(|b| b.channel_id.clone())
                    .unwrap_or_default()
            },
        ),
        (
            "kick",
            if !config.kick.channel.trim().is_empty() {
                config.kick.channel.trim().to_owned()
            } else {
                config
                    .kick
                    .broadcaster
                    .as_ref()
                    .map(|b| b.username.clone())
                    .unwrap_or_default()
            },
        ),
        ("tiktok", config.tiktok.channel.trim().to_owned()),
    ];
    let mut found = Vec::new();
    for (platform, channel) in candidates {
        if channel.is_empty() {
            continue;
        }
        if super::accounts::cached_channel_picture(platform, &channel).is_some() {
            found.push(json!({
                "platform": platform,
                "channel": channel,
                "ref": format!("avatar:{platform}:{channel}"),
            }));
        }
    }
    found
}

/// Resolves an opaque `avatar:<platform>:<channel>` reference (or first cached avatar) to its local
/// cached file path on disk without performing any network request.
fn resolve_avatar_path(config: &crate::Config, reference: Option<&str>) -> Option<String> {
    if let Some(raw) = reference.filter(|s| !s.is_empty()) {
        let rest = raw.strip_prefix("avatar:").unwrap_or(raw);
        if let Some((platform, channel)) = rest.split_once(':') {
            return super::accounts::cached_channel_picture(platform, channel);
        }
    }
    for item in available_avatars(config) {
        let p = item["platform"].as_str().unwrap_or_default();
        let ch = item["channel"].as_str().unwrap_or_default();
        if let Some(path) = super::accounts::cached_channel_picture(p, ch) {
            return Some(path);
        }
    }
    None
}

/// Exports a generated `BuildSpec` directly as a `.streamerz` zip archive without mutating the
/// user's installed overlays.
pub fn export_package_bytes(spec: &BuildSpec) -> Result<Vec<u8>, String> {
    let name = spec.name.trim();
    if name.is_empty() {
        return Err(tr("lists.name_required").into());
    }
    let mut scratch = crate::Config::default();
    let built = overlay_templates::build(spec);
    groups::set_meta(&mut scratch, name, built.meta)?;
    groups::set_values(&mut scratch, name, built.values.into_iter().collect())?;
    crate::package::pack(&scratch, name, true)
}

/// Spawns an async decode for JPEG/WebP images in desktop mode, guarded by `expected_rev` so a
/// late decode never overwrites subsequent manual color edits.
fn spawn_async_image_extract(draft_id: String, expected_rev: u64, bytes: Vec<u8>, mime: String, fallback: Colors) {
    tokio::task::spawn_local(async move {
        let decoded = match crate::overlay_shot::transcode_to_png(&bytes, &mime, SCALE_SIDE).await {
            Ok(png) => extract_from_image_bytes(&png, &fallback),
            Err(e) => Err(e),
        };
        DRAFTS.with_borrow_mut(|m| {
            let Some(d) = m.get_mut(&draft_id) else { return };
            if d.rev != expected_rev {
                return;
            }
            match decoded {
                Ok((extracted, thumb)) => {
                    let thumb_ref = store_thumbnail(thumb);
                    let opaque_source = next_id("img");
                    d.push_undo();
                    d.source = PaletteSource::Image;
                    d.source_ref = Some(opaque_source);
                    d.thumbnail_ref = Some(thumb_ref);
                    d.colors = extracted.colors;
                    d.filled = extracted.filled;
                    d.extract_state = "ready".into();
                    d.bump();
                }
                Err(msg) => {
                    d.extract_state = "error".into();
                    d.last_error = Some(json!({
                        "code": "image_decode",
                        "title": tr("overlays.generate.image_failed"),
                        "detail": msg,
                        "retry": tr("overlays.generate.browse_again"),
                    }));
                }
            }
        });
        crate::host::changed();
    });
}

thread_local! {
    static DRAFTS: std::cell::RefCell<BTreeMap<String, Draft>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    static ACTIVE_DRAFT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static NEXT_ID: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    static THUMBNAILS: std::cell::RefCell<BTreeMap<String, Vec<u8>>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    static PENDING_HANDOFF: std::cell::RefCell<Option<Value>> = const { std::cell::RefCell::new(None) };
}

/// Returns the latest pending handoff payload built by [`customize_overlay_with_ai`], if any.
pub fn pending_ai_handoff() -> Option<Value> {
    PENDING_HANDOFF.with_borrow(|slot| slot.clone())
}

/// Takes and clears the pending handoff payload built by [`customize_overlay_with_ai`].
pub fn take_ai_handoff() -> Option<Value> {
    PENDING_HANDOFF.with_borrow_mut(|slot| slot.take())
}

/// Core handoff hook for the generator's MCP customization action (also callable with an
/// installed overlay row ID or group name). Produces the safe `Brief` and editable starter prompt,
/// stores the pending handoff, and publishes an `OverlayGenerator.CustomizeWithAi` engine event.
pub fn customize_overlay_with_ai(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    let clean = id.trim();
    let draft = DRAFTS.with_borrow(|m| m.get(clean).cloned());
    let (entity_id, rev, brief, prompt) = if let Some(draft) = draft {
        let kind = draft.kind.ok_or("choose an overlay type first")?;
        let stage = json!({
            "connectionRef": Value::Null,
            "sceneRef": Value::Null,
            "width": draft.layout.width,
            "height": draft.layout.height,
            "items": [],
        });
        let brief = draft.brief(stage)?;
        let prompt = format!(
            "Refine this {} overlay using my palette and {} style. Keep it clear of my camera and show a preview before adding it to OBS.",
            kind.default_name().to_ascii_lowercase(),
            draft.preset.id()
        );
        (draft.id, draft.rev, brief, prompt)
    } else {
        // Resolve an installed overlay by encoded `<group>:<file>` row ID or plain group name.
        let config = engine.config();
        let group = if let Some((g, _)) = clean.split_once(':') {
            super::actions::dec(g)
        } else {
            clean.to_owned()
        };
        if group.is_empty() || !groups::has_overlay(&config, &group) {
            return Err("generator draft or overlay not found".into());
        }
        let fallback = theme_palette(&config).colors;
        let extracted = extract_from_overlay(&config, &group, &fallback)?;
        let meta = groups::meta(&config, &group);
        let page = meta.template.pages.first();
        let width = page.map(|p| p.width).filter(|w| *w > 0).unwrap_or(1920);
        let height = page.map(|p| p.height).filter(|h| *h > 0).unwrap_or(1080);
        let stage = json!({
            "connectionRef": Value::Null,
            "sceneRef": Value::Null,
            "width": width,
            "height": height,
            "items": [],
        });
        let layout = Layout {
            width,
            height,
            ..Layout::for_type(OverlayType::Alerts, Some((width, height)))
        };
        let brief = json!({
            "draftRef": clean,
            "draftRev": 1,
            "colors": extracted.colors,
            "preset": Preset::Poster.id(),
            "type": OverlayType::Alerts.id(),
            "layout": layout,
            "requires": meta.template.requires,
            "stage": stage,
        });
        let prompt = format!(
            "Refine the '{}' overlay using its palette. Keep it clear of my camera and show a preview before adding it to OBS.",
            group
        );
        (clean.to_owned(), 1, brief, prompt)
    };
    let handoff = super::ai_assistant::open_with_context(engine, &prompt, brief.clone())?;
    let payload = json!({
        "id": entity_id,
        "brief": brief,
        "prompt": prompt,
        "obsLayoutAvailable": false,
    });
    PENDING_HANDOFF.with_borrow_mut(|slot| *slot = Some(payload.clone()));
    engine.emit("OverlayGenerator", "CustomizeWithAi", || payload.clone());
    let mut out = action_ok("done", rev, None, Some(entity_id));
    out["brief"] = payload["brief"].clone();
    out["prompt"] = payload["prompt"].clone();
    out["obsLayoutAvailable"] = false.into();
    out["assistantDraftId"] = handoff["draftId"].clone();
    out["intent"] = handoff["intent"].clone();
    if handoff["draftId"].is_u64() {
        out["message"] = tr("overlays.generate.handoff_ready").into();
    }
    Ok(out)
}

fn next_id(prefix: &str) -> String {
    let n = NEXT_ID.get();
    NEXT_ID.set(n + 1);
    format!("{prefix}-{n}")
}

fn store_thumbnail(png: Vec<u8>) -> String {
    let id = next_id("thumb");
    THUMBNAILS.with_borrow_mut(|map| {
        while map.len() >= MAX_THUMBS {
            if let Some(oldest) = map.keys().next().cloned() {
                map.remove(&oldest);
            } else {
                break;
            }
        }
        map.insert(id.clone(), png);
    });
    id
}

/// Returns a stored opaque thumbnail PNG (for local UI preview only, never sent externally).
pub fn thumbnail_png(reference: &str) -> Option<Vec<u8>> {
    THUMBNAILS.with_borrow(|map| map.get(reference).cloned())
}

pub fn supports(domain: &str) -> bool {
    domain == DOMAIN
}

fn ensure_draft(engine: &Rc<Engine>, wanted: Option<&str>) -> String {
    if let Some(id) = wanted.filter(|id| !id.is_empty()) {
        if DRAFTS.with_borrow(|map| map.contains_key(id)) {
            ACTIVE_DRAFT.with_borrow_mut(|active| *active = Some(id.to_owned()));
            return id.to_owned();
        }
    }
    if let Some(active) = ACTIVE_DRAFT.with_borrow(|a| a.clone()) {
        if DRAFTS.with_borrow(|map| map.contains_key(&active)) {
            return active;
        }
    }
    let id = next_id("draft");
    let draft = Draft::new(id.clone(), &engine.config());
    DRAFTS.with_borrow_mut(|map| {
        while map.len() >= MAX_DRAFTS {
            if let Some(oldest) = map.keys().next().cloned() {
                map.remove(&oldest);
            } else {
                break;
            }
        }
        map.insert(id.clone(), draft);
    });
    ACTIVE_DRAFT.with_borrow_mut(|active| *active = Some(id.clone()));
    id
}

fn presets_model() -> Vec<Value> {
    Preset::ALL
        .iter()
        .map(|preset| {
            json!({
                "id": preset.id(),
                "label": tr(preset.label_key()),
                "thumbnailRef": format!("preset:{}", preset.id()),
                "colors": preset.verified_palette(),
            })
        })
        .collect()
}

fn fields_for_draft(draft: &Draft) -> Vec<Value> {
    let mut fields = vec![
        json!({"key": "name", "label": tr("dialogs.name"), "value": draft.name, "dirty": !draft.name.is_empty()}),
        json!({"key": "surfaceOpacity", "label": tr("overlays.generate.opacity"), "value": (draft.surface_opacity * 100.0).round(), "dirty": (draft.surface_opacity - draft.preset.default_opacity()).abs() > 0.01}),
        json!({"key": "solidBackground", "label": tr("overlays.generate.solid_bg"), "value": draft.solid_background, "dirty": draft.solid_background}),
        json!({"key": "font", "label": tr("overlays.generate.font"), "value": draft.layout.font, "dirty": false}),
        json!({"key": "fontSize", "label": tr("overlays.generate.font_size"), "value": draft.layout.font_size, "dirty": false}),
        json!({"key": "width", "label": tr("overlays.page.width"), "value": draft.layout.width, "dirty": false}),
        json!({"key": "height", "label": tr("overlays.page.height"), "value": draft.layout.height, "dirty": false}),
        json!({"key": "anchor", "label": tr("overlays.generate.anchor"), "value": draft.layout.anchor, "dirty": false}),
        json!({"key": "margin", "label": tr("overlays.generate.margin"), "value": draft.layout.margin, "dirty": false}),
        json!({"key": "align", "label": tr("overlays.generate.align"), "value": draft.layout.align, "dirty": false}),
    ];
    if let Some(kind) = draft.kind {
        let extra = |key: &str, default: Value| draft.extras.get(key).cloned().unwrap_or(default);
        match kind {
            OverlayType::Alerts => {
                fields.push(json!({"key": "headline", "label": "Headline", "value": extra("headline", json!("New Stream Event")), "dirty": draft.extras.contains_key("headline")}));
                fields.push(json!({"key": "durationSecs", "label": "Display seconds", "value": extra("durationSecs", json!(5)), "dirty": draft.extras.contains_key("durationSecs")}));
            }
            OverlayType::Chat => {
                fields.push(json!({"key": "maxMessages", "label": "Max visible lines", "value": extra("maxMessages", json!(12)), "dirty": draft.extras.contains_key("maxMessages")}));
                fields.push(json!({"key": "showPlatform", "label": "Show platform badges", "value": extra("showPlatform", json!(true)), "dirty": draft.extras.contains_key("showPlatform")}));
            }
            OverlayType::Camera => {
                fields.push(json!({"key": "frameLabel", "label": "Camera label", "value": extra("frameLabel", json!("LIVE CAM")), "dirty": draft.extras.contains_key("frameLabel")}));
                fields.push(json!({"key": "borderWidth", "label": "Border width", "value": extra("borderWidth", json!(4)), "dirty": draft.extras.contains_key("borderWidth")}));
            }
            OverlayType::Goal => {
                fields.push(json!({"key": "goalTitle", "label": "Goal title", "value": extra("goalTitle", json!("Follower Goal")), "dirty": draft.extras.contains_key("goalTitle")}));
                fields.push(json!({"key": "goalTarget", "label": "Target value", "value": extra("goalTarget", json!(100)), "dirty": draft.extras.contains_key("goalTarget")}));
            }
            OverlayType::Music => {
                fields.push(json!({"key": "idleText", "label": "Idle text", "value": extra("idleText", json!("Waiting for music")), "dirty": draft.extras.contains_key("idleText")}));
                fields.push(json!({"key": "showProgress", "label": "Show progress bar", "value": extra("showProgress", json!(true)), "dirty": draft.extras.contains_key("showProgress")}));
            }
            OverlayType::Poll => {
                fields.push(json!({"key": "pollQuestion", "label": "Poll question", "value": extra("pollQuestion", json!("What should we play next?")), "dirty": draft.extras.contains_key("pollQuestion")}));
                fields.push(json!({"key": "optionOne", "label": "Option 1", "value": extra("optionOne", json!("Ranked match")), "dirty": draft.extras.contains_key("optionOne")}));
                fields.push(json!({"key": "optionTwo", "label": "Option 2", "value": extra("optionTwo", json!("Viewer games")), "dirty": draft.extras.contains_key("optionTwo")}));
            }
            OverlayType::Page => {
                let on: Vec<&str> = overlay_templates::page_widgets(&draft.extras)
                    .into_iter()
                    .map(OverlayType::id)
                    .collect();
                fields.push(json!({"key": "widgets", "label": tr("overlays.generate.widgets"), "value": on, "dirty": draft.extras.contains_key("widgets")}));
            }
            OverlayType::Starting => {
                fields.push(json!({"key": "heading", "label": "Title", "value": extra("heading", json!("Starting Soon")), "dirty": draft.extras.contains_key("heading")}));
                fields.push(json!({"key": "countdownMinutes", "label": "Countdown minutes", "value": extra("countdownMinutes", json!(5)), "dirty": draft.extras.contains_key("countdownMinutes")}));
            }
        }
    }
    fields
}

/// `core_view` for `domain: "overlay_generator"`. Strictly read-only, zero network activity.
pub fn read(engine: &Rc<Engine>, view: &Value) -> Result<Value, String> {
    let draft_id = ensure_draft(engine, view["draftId"].as_str());
    let draft = DRAFTS
        .with_borrow(|map| map.get(&draft_id).cloned())
        .ok_or("generator draft not found")?;
    let step = view["step"]
        .as_str()
        .and_then(Step::parse)
        .filter(|s| *s != Step::Customize || draft.kind.is_some())
        .unwrap_or(draft.step);
    let contrast = evaluate_contrast(
        &draft.colors,
        draft.preset,
        draft.surface_opacity,
        draft.solid_background,
    );
    let has_fail = contrast.iter().any(|c| c.state == "fail");
    let has_unknown = contrast.iter().any(|c| c.state == "unknown");
    let config = engine.config();
    let overlays_list: Vec<String> = groups::all(&config)
        .into_iter()
        .filter(|g| groups::has_overlay(&config, g))
        .collect();
    let avatars = available_avatars(&config);
    let suggestions = suggestions(engine);
    let requires: Vec<&str> = draft.kind.map(|k| k.requires().to_vec()).unwrap_or_default();
    // A full page lists every widget it can hold, which are on and where each sits.
    let widgets: Vec<Value> = if draft.kind == Some(OverlayType::Page) {
        let on = overlay_templates::page_widgets(&draft.extras);
        OverlayType::WIDGETS
            .iter()
            .map(|&w| {
                let (x, y, bw, bh) = overlay_templates::widget_place(w, draft.layout.width, draft.layout.height);
                json!({"id": w.id(), "label": tr(w.label_key()), "on": on.contains(&w), "box": [x, y, bw, bh]})
            })
            .collect()
    } else {
        Vec::new()
    };
    let can_create = draft.kind.is_some() && !draft.name.trim().is_empty();
    let mut actions = vec![
        json!({"id": "fix_contrast", "label": tr("overlays.generate.fix"), "icon": "sparkles", "enabled": has_fail, "reason": if has_fail { "" } else { tr("overlays.generate.contrast_ok") }}),
        json!({"id": "add_solid_bg", "label": tr("overlays.generate.add_solid_bg"), "icon": "layers", "enabled": has_unknown && !draft.solid_background, "reason": ""}),
        json!({"id": "undo_palette", "label": tr("btn.undo"), "icon": "rotate-ccw", "enabled": !draft.palette_undo.is_empty(), "reason": ""}),
        json!({"id": "create", "label": tr("overlays.generate.create"), "icon": "check", "enabled": can_create, "reason": if can_create { "" } else { tr("overlays.generate.pick_type_first") }}),
    ];
    if super::ai_assistant::enabled(engine) {
        actions.push(json!({"id": "prepare_ai", "label": tr("overlays.generate.ai"), "icon": "sparkles", "enabled": draft.kind.is_some(), "reason": if draft.kind.is_some() { "" } else { tr("overlays.generate.pick_type_first") }}));
    }
    let samples = vec![
        json!({"id": "default", "label": tr("overlays.test.short")}),
        json!({"id": "long_name", "label": tr("overlays.generate.sample_long_name")}),
        json!({"id": "burst", "label": tr("overlays.generate.sample_burst")}),
    ];
    let filled: Vec<&str> = draft.filled.iter().map(|r| r.id()).collect();
    let thumbnail_b64 = draft
        .thumbnail_ref
        .as_deref()
        .and_then(thumbnail_png)
        .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes));

    Ok(json!({
        "domain": DOMAIN,
        "version": 1,
        "rev": draft.rev,
        "draftId": draft.id,
        "step": step.id(),
        "dirty": draft.dirty,
        "name": draft.name,
        "source": draft.source.id(),
        "sourceRef": draft.source_ref,
        "thumbnailRef": draft.thumbnail_ref,
        "thumbnailPng": thumbnail_b64,
        "extract": draft.extract_state,
        "colors": draft.colors,
        "filled": filled,
        "contrast": contrast,
        "preset": draft.preset.id(),
        "presets": presets_model(),
        "surfaceOpacity": (draft.surface_opacity * 100.0).round(),
        "solidBackground": draft.solid_background,
        "canUndo": !draft.palette_undo.is_empty(),
        "sourceOverlays": overlays_list,
        "avatars": avatars,
        "suggestions": suggestions,
        "type": draft.kind.map(OverlayType::id),
        "layout": draft.layout,
        "fields": fields_for_draft(&draft),
        "requires": requires,
        "widgets": widgets,
        "preview": {
            "state": "ready",
            "scope": "preview",
            "revision": draft.preview_rev,
            "renderId": format!("render-{}-{}", draft.id, draft.preview_rev),
            "sampleId": draft.sample_id,
            "samples": samples,
            "error": Value::Null,
        },
        "actions": actions,
        "error": draft.last_error,
    }))
}

fn action_ok(state: &str, rev: u64, request_id: Option<String>, entity_id: Option<String>) -> Value {
    json!({
        "state": state,
        "rev": rev,
        "requestId": request_id,
        "entityId": entity_id,
        "promptId": Value::Null,
        "error": Value::Null,
    })
}

/// `core_action` handler for `domain: "overlay_generator"`.
pub fn act(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let action = req["action"].as_str().unwrap_or_default();
    let value = &req["value"];
    let req_id = value["requestId"].as_str().map(str::to_owned);
    if action == "begin" {
        let id = next_id("draft");
        let draft = Draft::new(id.clone(), &engine.config());
        let rev = draft.rev;
        DRAFTS.with_borrow_mut(|map| {
            while map.len() >= MAX_DRAFTS {
                if let Some(oldest) = map.keys().next().cloned() {
                    map.remove(&oldest);
                } else {
                    break;
                }
            }
            map.insert(id.clone(), draft);
        });
        ACTIVE_DRAFT.with_borrow_mut(|active| *active = Some(id.clone()));
        return Ok(action_ok("done", rev, req_id, Some(id)));
    }

    let draft_id = ensure_draft(
        engine,
        req["itemId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| value["draftId"].as_str()),
    );

    if let Some(expected) = value["expectedRev"].as_u64() {
        let current_rev = DRAFTS.with_borrow(|m| m.get(&draft_id).map(|d| d.rev)).unwrap_or(0);
        if current_rev != expected {
            return Ok(json!({
                "state": "conflict",
                "rev": current_rev,
                "requestId": req_id,
                "entityId": draft_id,
                "promptId": Value::Null,
                "error": {"code": "conflict", "title": "Draft changed", "detail": "The generator draft changed before this edit.", "retry": "Reload the draft and try again."},
            }));
        }
    }

    match action {
        "discard" => {
            let rev = DRAFTS
                .with_borrow_mut(|m| m.remove(&draft_id).map(|d| d.rev))
                .unwrap_or(0);
            ACTIVE_DRAFT.with_borrow_mut(|active| {
                if active.as_deref() == Some(draft_id.as_str()) {
                    *active = None;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "source" => {
            let source = value["source"]
                .as_str()
                .and_then(PaletteSource::parse)
                .ok_or("source must be theme, overlay or image")?;
            let source_ref = value["sourceRef"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let fallback = theme_palette(&engine.config());
            match source {
                PaletteSource::Theme => {
                    let mut rev = 0;
                    DRAFTS.with_borrow_mut(|m| {
                        if let Some(d) = m.get_mut(&draft_id) {
                            d.push_undo();
                            d.source = PaletteSource::Theme;
                            d.source_ref = None;
                            d.thumbnail_ref = None;
                            d.colors = fallback.colors;
                            d.filled = fallback.filled;
                            d.extract_state = "ready".into();
                            d.bump();
                            rev = d.rev;
                        }
                    });
                    Ok(action_ok("done", rev, req_id, Some(draft_id)))
                }
                PaletteSource::Overlay => {
                    let group = source_ref.ok_or("choose an installed overlay")?;
                    let extracted = extract_from_overlay(&engine.config(), group, &fallback.colors)?;
                    let mut rev = 0;
                    DRAFTS.with_borrow_mut(|m| {
                        if let Some(d) = m.get_mut(&draft_id) {
                            d.push_undo();
                            d.source = PaletteSource::Overlay;
                            d.source_ref = Some(group.to_owned());
                            d.thumbnail_ref = None;
                            d.colors = extracted.colors;
                            d.filled = extracted.filled;
                            d.extract_state = "ready".into();
                            d.bump();
                            rev = d.rev;
                        }
                    });
                    Ok(action_ok("done", rev, req_id, Some(draft_id)))
                }
                PaletteSource::Image => {
                    let path_owned = if let Some(sr) = source_ref.filter(|s| s.starts_with("avatar:")) {
                        resolve_avatar_path(&engine.config(), Some(sr))
                            .ok_or_else(|| tr("overlays.generate.no_avatar").to_owned())?
                    } else if let Some(sr) = source_ref {
                        sr.to_owned()
                    } else {
                        return Err("choose an image file".into());
                    };
                    let meta = std::fs::metadata(&path_owned).map_err(|e| format!("cannot read image: {e}"))?;
                    if meta.len() > MAX_IMAGE_BYTES as u64 {
                        return Err(format!("image exceeds {} MiB limit", MAX_IMAGE_BYTES / (1024 * 1024)));
                    }
                    let bytes = std::fs::read(&path_owned).map_err(|e| format!("cannot read image: {e}"))?;
                    let Some((format, width, height)) = picture::size(&bytes) else {
                        return Err("unsupported or broken image format (use PNG, JPEG, WebP or BMP)".into());
                    };
                    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
                        return Err("image exceeds 24 megapixel limit".into());
                    }
                    if matches!(format, picture::Format::Jpeg | picture::Format::Webp) {
                        let mut expected_rev = 0;
                        DRAFTS.with_borrow_mut(|m| {
                            if let Some(d) = m.get_mut(&draft_id) {
                                d.extract_state = "loading".into();
                                d.last_error = None;
                                d.rev += 1;
                                expected_rev = d.rev;
                            }
                        });
                        spawn_async_image_extract(
                            draft_id.clone(),
                            expected_rev,
                            bytes,
                            format.mime().to_owned(),
                            fallback.colors,
                        );
                        return Ok(action_ok("accepted", expected_rev, req_id, Some(draft_id)));
                    }
                    let (extracted, thumb) = extract_from_image_bytes(&bytes, &fallback.colors)?;
                    let thumb_ref = store_thumbnail(thumb);
                    let opaque_source = next_id("img");
                    let mut rev = 0;
                    DRAFTS.with_borrow_mut(|m| {
                        if let Some(d) = m.get_mut(&draft_id) {
                            d.push_undo();
                            d.source = PaletteSource::Image;
                            d.source_ref = Some(opaque_source);
                            d.thumbnail_ref = Some(thumb_ref);
                            d.colors = extracted.colors;
                            d.filled = extracted.filled;
                            d.extract_state = "ready".into();
                            d.bump();
                            rev = d.rev;
                        }
                    });
                    Ok(action_ok("done", rev, req_id, Some(draft_id)))
                }
            }
        }
        "apply_preset_palette" => {
            let preset_opt = value["preset"].as_str().and_then(Preset::parse);
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    let chosen = preset_opt.unwrap_or(d.preset);
                    d.push_undo();
                    d.preset = chosen;
                    d.colors = chosen.verified_palette();
                    d.filled.clear();
                    d.surface_opacity = chosen.default_opacity();
                    d.bump();
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "aspect" => {
            let vertical = matches!(
                value["aspect"]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
                    .as_str(),
                "9:16" | "vertical" | "portrait"
            );
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    let kind = d.kind.unwrap_or(OverlayType::Alerts);
                    let (w, h) = kind.aspect_dimensions(vertical);
                    d.layout.width = w;
                    d.layout.height = h;
                    d.bump();
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "export" => {
            let draft = DRAFTS
                .with_borrow(|m| m.get(&draft_id).cloned())
                .ok_or("generator draft not found")?;
            let kind = draft.kind.ok_or("choose an overlay type first")?;
            let name = if draft.name.trim().is_empty() {
                kind.default_name().to_owned()
            } else {
                draft.name.trim().to_owned()
            };
            let spec = BuildSpec {
                name: name.clone(),
                kind,
                preset: draft.preset,
                colors: draft.colors.clone(),
                layout: draft.layout.clone(),
                solid_background: draft.solid_background,
                surface_opacity: draft.surface_opacity,
                extras: draft.extras.clone(),
            };
            let bytes = export_package_bytes(&spec)?;
            let raw_path = value["path"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let path = match raw_path {
                Some(p) => crate::package::export_path(p),
                None => {
                    let safe: String = name
                        .chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                                c
                            } else {
                                '-'
                            }
                        })
                        .collect();
                    let home = std::env::var_os("HOME")
                        .or_else(|| std::env::var_os("USERPROFILE"))
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(std::env::temp_dir);
                    crate::package::export_path(&home.join(safe).display().to_string())
                }
            };
            crate::fileio::write_atomic(&path, &bytes).map_err(|error| {
                trf(
                    "dialogs.export.cant_save",
                    &[("file", &path.display().to_string()), ("error", &error.to_string())],
                )
            })?;
            let mut out = action_ok("done", draft.rev, req_id, Some(draft_id));
            out["path"] = path.display().to_string().into();
            out["bytes"] = bytes.len().into();
            out["message"] = trf("overlays.export.saved", &[("file", &path.display().to_string())]).into();
            Ok(out)
        }
        "import_image" => {
            let b64 = value["base64"].as_str().ok_or("base64 is required")?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|_| "image base64 is invalid".to_owned())?;
            if bytes.is_empty() {
                return Err("image file is empty".into());
            }
            if bytes.len() > MAX_IMAGE_BYTES {
                return Err(format!("image exceeds {} MiB limit", MAX_IMAGE_BYTES / (1024 * 1024)));
            }
            let Some((format, width, height)) = picture::size(&bytes) else {
                return Err("unsupported or broken image format (use PNG, JPEG, WebP or BMP)".into());
            };
            if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
                return Err("image exceeds 24 megapixel limit".into());
            }
            let fallback = theme_palette(&engine.config());
            if matches!(format, picture::Format::Jpeg | picture::Format::Webp) {
                let mut expected_rev = 0;
                DRAFTS.with_borrow_mut(|m| {
                    if let Some(d) = m.get_mut(&draft_id) {
                        d.extract_state = "loading".into();
                        d.last_error = None;
                        d.rev += 1;
                        expected_rev = d.rev;
                    }
                });
                spawn_async_image_extract(
                    draft_id.clone(),
                    expected_rev,
                    bytes,
                    format.mime().to_owned(),
                    fallback.colors,
                );
                return Ok(action_ok("accepted", expected_rev, req_id, Some(draft_id)));
            }
            let (extracted, thumb) = extract_from_image_bytes(&bytes, &fallback.colors)?;
            let thumb_ref = store_thumbnail(thumb);
            let opaque_source = next_id("img");
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    d.push_undo();
                    d.source = PaletteSource::Image;
                    d.source_ref = Some(opaque_source);
                    d.thumbnail_ref = Some(thumb_ref);
                    d.colors = extracted.colors;
                    d.filled = extracted.filled;
                    d.extract_state = "ready".into();
                    d.bump();
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "patch" => {
            let changes = value.get("changes").unwrap_or(value);
            let mut rev = 0;
            let mut err: Option<String> = None;
            let config = engine.config();
            DRAFTS.with_borrow_mut(|m| {
                let Some(d) = m.get_mut(&draft_id) else {
                    err = Some("generator draft not found".into());
                    return;
                };
                let mut color_changed = false;
                let prev_colors = d.colors.clone();
                let prev_filled = d.filled.clone();
                if let Some(colors_obj) = changes.get("colors").and_then(Value::as_object) {
                    for (k, v) in colors_obj {
                        let Some(role) = Role::parse(k) else {
                            err = Some(format!("unknown color role {k}"));
                            return;
                        };
                        let Some(hex) = v.as_str().and_then(parse_hex).map(to_hex) else {
                            err = Some(format!("invalid hex color for {k}"));
                            return;
                        };
                        if d.colors.get(role) != hex {
                            d.colors.set(role, hex);
                            d.filled.retain(|r| *r != role);
                            color_changed = true;
                        }
                    }
                }
                if color_changed {
                    if d.palette_undo.len() >= 10 {
                        d.palette_undo.remove(0);
                    }
                    d.palette_undo.push((prev_colors, prev_filled));
                }
                if let Some(preset_str) = changes["preset"].as_str() {
                    match Preset::parse(preset_str) {
                        Some(preset) => {
                            // The colours come with the style until the person picks their own.
                            if d.colors == starting_palette(&config, d.preset) {
                                d.colors = starting_palette(&config, preset);
                            }
                            d.preset = preset;
                            if changes.get("surfaceOpacity").is_none() {
                                d.surface_opacity = preset.default_opacity();
                            }
                        }
                        None => {
                            err = Some(format!("unknown preset {preset_str}"));
                            return;
                        }
                    }
                }
                if let Some(opacity) = changes["surfaceOpacity"].as_f64() {
                    let normalized = if opacity > 1.0 { opacity / 100.0 } else { opacity };
                    d.surface_opacity = (normalized as f32).clamp(0.15, 1.0);
                }
                if let Some(solid) = changes["solidBackground"].as_bool() {
                    d.solid_background = solid;
                }
                if let Some(type_str) = changes["type"].as_str() {
                    match OverlayType::parse(type_str) {
                        Some(kind) => {
                            let changed_kind = d.kind != Some(kind);
                            d.kind = Some(kind);
                            if changed_kind {
                                if d.name.trim().is_empty()
                                    || OverlayType::ALL.iter().any(|k| k.default_name() == d.name)
                                {
                                    d.name = kind.default_name().to_owned();
                                }
                                let prev_font = d.layout.font.clone();
                                d.layout = Layout::for_type(kind, None);
                                d.layout.font = prev_font;
                            }
                        }
                        None => {
                            err = Some(format!("unknown overlay type {type_str}"));
                            return;
                        }
                    }
                }
                if let Some(name) = changes["name"].as_str() {
                    d.name = name.to_owned();
                }
                if let Some(layout_obj) = changes.get("layout").and_then(Value::as_object) {
                    if let Some(w) = layout_obj.get("width").and_then(Value::as_u64) {
                        d.layout.width = (w as u32).clamp(64, 16_384);
                    }
                    if let Some(h) = layout_obj.get("height").and_then(Value::as_u64) {
                        d.layout.height = (h as u32).clamp(64, 16_384);
                    }
                    if let Some(f) = layout_obj.get("font").and_then(Value::as_str) {
                        if !f.trim().is_empty() {
                            d.layout.font = f.trim().to_owned();
                        }
                    }
                    if let Some(sz) = layout_obj.get("fontSize").and_then(Value::as_u64) {
                        d.layout.font_size = (sz as u32).clamp(10, 144);
                    }
                    if let Some(a) = layout_obj.get("anchor").and_then(Value::as_str) {
                        d.layout.anchor = a.to_owned();
                    }
                    if let Some(x) = layout_obj.get("x").and_then(Value::as_i64) {
                        d.layout.x = x.clamp(-4096, 4096) as i32;
                    }
                    if let Some(y) = layout_obj.get("y").and_then(Value::as_i64) {
                        d.layout.y = y.clamp(-4096, 4096) as i32;
                    }
                    if let Some(m) = layout_obj.get("margin").and_then(Value::as_u64) {
                        d.layout.margin = (m as u32).clamp(0, 240);
                    }
                    if let Some(al) = layout_obj.get("align").and_then(Value::as_str) {
                        if matches!(al, "left" | "center" | "right") {
                            d.layout.align = al.to_owned();
                        }
                    }
                }
                if let Some(extras) = changes.get("extras").and_then(Value::as_object) {
                    for (k, v) in extras {
                        d.extras.insert(k.clone(), v.clone());
                    }
                }
                d.bump();
                rev = d.rev;
            });
            if let Some(e) = err {
                return Err(e);
            }
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "step" => {
            let target = value["step"]
                .as_str()
                .and_then(Step::parse)
                .ok_or("step must be colors, type or customize")?;
            let mut rev = 0;
            let mut err: Option<String> = None;
            DRAFTS.with_borrow_mut(|m| {
                let Some(d) = m.get_mut(&draft_id) else {
                    err = Some("generator draft not found".into());
                    return;
                };
                if target == Step::Customize && d.kind.is_none() {
                    err = Some(tr("overlays.generate.pick_type_first").into());
                    return;
                }
                d.step = target;
                d.rev += 1;
                rev = d.rev;
            });
            if let Some(e) = err {
                return Err(e);
            }
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "fix_contrast" => {
            let only = value["role"].as_str().and_then(Role::parse);
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    let fixed = fix_palette_contrast(&d.colors, d.preset, d.surface_opacity, d.solid_background, only);
                    if fixed != d.colors {
                        d.push_undo();
                        d.colors = fixed;
                        d.bump();
                    }
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "add_solid_bg" => {
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    d.solid_background = true;
                    d.bump();
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "reset_role" => {
            let role = value["role"]
                .as_str()
                .and_then(Role::parse)
                .ok_or("role must be primary, accent, background, surface or text")?;
            let theme = theme_palette(&engine.config());
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    d.push_undo();
                    d.colors.set(role, theme.colors.get(role).to_owned());
                    d.filled.retain(|r| *r != role);
                    d.bump();
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "undo_palette" => {
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    if let Some((colors, filled)) = d.palette_undo.pop() {
                        d.colors = colors;
                        d.filled = filled;
                        d.bump();
                    }
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "test" => {
            let sample_id = value["sampleId"].as_str().unwrap_or("default").to_owned();
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    d.sample_id = sample_id;
                    d.preview_rev += 1;
                    d.rev += 1;
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "reset_sample" => {
            let mut rev = 0;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    d.sample_id = "default".into();
                    d.preview_rev += 1;
                    d.rev += 1;
                    rev = d.rev;
                }
            });
            Ok(action_ok("done", rev, req_id, Some(draft_id)))
        }
        "prepare_ai" => {
            let mut out = customize_overlay_with_ai(engine, &draft_id)?;
            if let Some(rid) = req_id {
                out["requestId"] = rid.into();
            }
            Ok(out)
        }
        "create" => {
            let draft = DRAFTS
                .with_borrow(|m| m.get(&draft_id).cloned())
                .ok_or("generator draft not found")?;
            if let Some(ref rid) = req_id {
                if let Some(existing) = draft.created_requests.get(rid) {
                    return Ok(action_ok("done", draft.rev, req_id, Some(existing.clone())));
                }
            }
            let kind = draft.kind.ok_or("choose an overlay type first")?;
            let name = if draft.name.trim().is_empty() {
                kind.default_name().to_owned()
            } else {
                draft.name.trim().to_owned()
            };
            let spec = BuildSpec {
                name,
                kind,
                preset: draft.preset,
                colors: draft.colors.clone(),
                layout: draft.layout.clone(),
                solid_background: draft.solid_background,
                surface_opacity: draft.surface_opacity,
                extras: draft.extras.clone(),
            };
            let (group, row_id, checks) = create_overlay(engine, &spec, true)?;
            DRAFTS.with_borrow_mut(|m| {
                if let Some(d) = m.get_mut(&draft_id) {
                    if let Some(ref rid) = req_id {
                        d.created_requests.insert(rid.clone(), row_id.clone());
                    }
                    d.dirty = false;
                }
            });
            let mut out = action_ok("done", draft.rev, req_id, Some(row_id.clone()));
            out["group"] = group.into();
            out["saved"] = row_id.into();
            out["checks"] = checks.into();
            out["message"] = tr("overlays.generate.created").into();
            Ok(out)
        }
        other => Err(format!("unknown overlay_generator action {other}")),
    }
}

/// Async MCP handler for `overlay_palette`: extracts a 5-role palette from `theme`, `overlay`,
/// `image` (local file path or `base64`), evaluates WCAG 2.2 contrast, and optionally fixes
/// contrast.
pub async fn mcp_palette(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let raw_source = req["source"].as_str().unwrap_or("theme").trim().to_ascii_lowercase();
    let preset = req["preset"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| Preset::parse(s).ok_or_else(|| format!("unknown preset {s}")))
        .transpose()?
        .unwrap_or(Preset::Poster);
    let solid = req["solidBackground"].as_bool().unwrap_or(false);
    let opacity = req["surfaceOpacity"]
        .as_f64()
        .map(|v| (if v > 1.0 { v / 100.0 } else { v }) as f32)
        .unwrap_or_else(|| preset.default_opacity())
        .clamp(0.15, 1.0);
    let fallback = theme_palette(&engine.config());
    let (source_id, mut extracted) = match raw_source.as_str() {
        "" | "theme" | "streamerz" => ("theme", fallback),
        "preset" => (
            "preset",
            ExtractedPalette {
                colors: preset.verified_palette(),
                filled: Vec::new(),
                detected_clusters: 5,
                note: String::new(),
            },
        ),
        "avatar" => {
            let reference = match (
                req["platform"].as_str().filter(|s| !s.is_empty()),
                req["channel"].as_str().filter(|s| !s.is_empty()),
            ) {
                (Some(p), Some(c)) => Some(format!("avatar:{p}:{c}")),
                _ => req["sourceRef"].as_str().map(str::to_owned),
            };
            let path = resolve_avatar_path(&engine.config(), reference.as_deref())
                .ok_or_else(|| "no cached channel avatar available locally".to_owned())?;
            let meta = std::fs::metadata(&path).map_err(|e| format!("cannot read avatar: {e}"))?;
            if meta.len() > MAX_IMAGE_BYTES as u64 {
                return Err(format!("image exceeds {} MiB limit", MAX_IMAGE_BYTES / (1024 * 1024)));
            }
            let bytes = std::fs::read(&path).map_err(|e| format!("cannot read avatar: {e}"))?;
            (
                "avatar",
                extract_from_image_bytes_async(&bytes, &fallback.colors).await?.0,
            )
        }
        "overlay" | "existing" | "existing_overlay" => {
            let group = req["overlay"]
                .as_str()
                .or_else(|| req["sourceRef"].as_str())
                .unwrap_or_default()
                .trim();
            (
                "overlay",
                extract_from_overlay(&engine.config(), group, &fallback.colors)?,
            )
        }
        "image" | "file" | "picture" => {
            let bytes = if let Some(b64) = req["base64"].as_str().filter(|s| !s.is_empty()) {
                base64::engine::general_purpose::STANDARD
                    .decode(b64.trim())
                    .map_err(|_| "invalid base64 image data".to_owned())?
            } else if let Some(path) = req["path"]
                .as_str()
                .or_else(|| req["sourceRef"].as_str())
                .filter(|s| !s.is_empty())
            {
                let meta = std::fs::metadata(path).map_err(|e| format!("cannot read image: {e}"))?;
                if meta.len() > MAX_IMAGE_BYTES as u64 {
                    return Err(format!("image exceeds {} MiB limit", MAX_IMAGE_BYTES / (1024 * 1024)));
                }
                std::fs::read(path).map_err(|e| format!("cannot read image: {e}"))?
            } else {
                return Err("provide path or base64 for image palette extraction".into());
            };
            (
                "image",
                extract_from_image_bytes_async(&bytes, &fallback.colors).await?.0,
            )
        }
        other => return Err(format!("unknown source {other}")),
    };
    if req["applyPresetColors"] == true {
        extracted.colors = preset.verified_palette();
        extracted.filled.clear();
    }
    if let Some(overrides) = req.get("colors").and_then(Value::as_object) {
        for (k, v) in overrides {
            let role = Role::parse(k).ok_or_else(|| format!("unknown color role {k}"))?;
            let hex = v
                .as_str()
                .and_then(parse_hex)
                .map(to_hex)
                .ok_or_else(|| format!("invalid hex color for {k}"))?;
            extracted.colors.set(role, hex);
            extracted.filled.retain(|r| *r != role);
        }
    }
    let adjusted = req["fixContrast"] == true;
    if adjusted {
        extracted.colors = fix_palette_contrast(&extracted.colors, preset, opacity, solid, None);
    }
    let contrast = evaluate_contrast(&extracted.colors, preset, opacity, solid);
    Ok(json!({
        "source": source_id,
        "preset": preset.id(),
        "solidBackground": solid,
        "surfaceOpacity": (opacity * 100.0).round(),
        "colors": extracted.colors,
        "filled": extracted.filled.iter().map(|r| r.id()).collect::<Vec<_>>(),
        "detectedClusters": extracted.detected_clusters,
        "contrast": contrast,
        "adjusted": adjusted,
    }))
}

/// Async MCP handler for `overlay_generate`: lists smart suggestions or generates a complete local
/// overlay (optionally attaching safe `obs_layout` stage brief).
pub async fn mcp_generate(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    if req["suggestionsOnly"] == true {
        return Ok(json!({
            "suggestions": suggestions(engine),
            "presets": presets_model(),
            "palette": theme_palette(&engine.config()).colors,
        }));
    }
    let kind_raw = req["type"].as_str().unwrap_or_default();
    let kind = OverlayType::parse(kind_raw).ok_or_else(|| {
        format!("unknown overlay type '{kind_raw}': use page, alerts, chat, camera, goal, music, poll or starting")
    })?;
    let preset = req["preset"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| Preset::parse(s).ok_or_else(|| format!("unknown preset {s}")))
        .transpose()?
        .unwrap_or(Preset::Poster);
    let mut colors = starting_palette(&engine.config(), preset);
    if let Some(c_obj) = req.get("colors").and_then(Value::as_object) {
        for (k, v) in c_obj {
            let role = Role::parse(k).ok_or_else(|| format!("unknown color role {k}"))?;
            let hex = v
                .as_str()
                .and_then(parse_hex)
                .map(to_hex)
                .ok_or_else(|| format!("invalid hex color for {k}"))?;
            colors.set(role, hex);
        }
    }
    let solid = req["solidBackground"].as_bool().unwrap_or(false);
    let opacity = req["surfaceOpacity"]
        .as_f64()
        .map(|v| (if v > 1.0 { v / 100.0 } else { v }) as f32)
        .unwrap_or_else(|| preset.default_opacity())
        .clamp(0.15, 1.0);
    if req["fixContrast"] == true {
        colors = fix_palette_contrast(&colors, preset, opacity, solid, None);
    }
    let mut layout = Layout::for_type(kind, None);
    if let Some(aspect) = req["aspect"].as_str().filter(|s| !s.is_empty()) {
        let vertical = matches!(
            aspect.trim().to_ascii_lowercase().as_str(),
            "9:16" | "vertical" | "portrait"
        );
        let (w, h) = kind.aspect_dimensions(vertical);
        layout.width = w;
        layout.height = h;
    }
    if let Some(w) = req["width"].as_u64() {
        layout.width = (w as u32).clamp(64, 16_384);
    }
    if let Some(h) = req["height"].as_u64() {
        layout.height = (h as u32).clamp(64, 16_384);
    }
    if let Some(font) = req["font"].as_str().filter(|s| !s.trim().is_empty()) {
        layout.font = font.trim().to_owned();
    }
    if let Some(fs) = req["fontSize"].as_u64() {
        layout.font_size = (fs as u32).clamp(10, 144);
    }
    if let Some(align) = req["align"]
        .as_str()
        .filter(|a| matches!(*a, "left" | "center" | "right"))
    {
        layout.align = align.to_owned();
    }
    let mut extras = BTreeMap::new();
    if let Some(obj) = req.get("options").and_then(Value::as_object) {
        for (k, v) in obj {
            extras.insert(k.clone(), v.clone());
        }
    }
    let name = req["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| kind.default_name())
        .to_owned();
    let spec = BuildSpec {
        name,
        kind,
        preset,
        colors: colors.clone(),
        layout: layout.clone(),
        solid_background: solid,
        surface_opacity: opacity,
        extras,
    };
    let contrast = evaluate_contrast(&colors, preset, opacity, solid);
    if req["dryRun"] == true {
        let (stage, obs_available) = safe_stage(engine, layout.width, layout.height).await;
        return Ok(json!({
            "dryRun": true,
            "type": kind.id(),
            "preset": preset.id(),
            "name": unique_name(&engine.config(), &spec.name)?,
            "colors": colors,
            "layout": layout,
            "permissions": kind.permissions(),
            "contrast": contrast,
            "stage": stage,
            "obsLayoutAvailable": obs_available,
        }));
    }
    let (group, row_id, checks) = create_overlay(engine, &spec, req["uniqueName"] != false)?;
    let (stage, obs_available) = safe_stage(engine, layout.width, layout.height).await;
    let url = crate::overlays::url(&engine.config(), &group, "index.html");
    Ok(json!({
        "created": true,
        "overlay": group,
        "rowId": row_id,
        "url": url,
        "type": kind.id(),
        "preset": preset.id(),
        "colors": colors,
        "layout": layout,
        "permissions": kind.permissions(),
        "contrast": contrast,
        "checks": checks,
        "stage": stage,
        "obsLayoutAvailable": obs_available,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{engine, run};

    fn make_png(w: u32, h: u32, fill_fn: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                rgba.extend(fill_fn(x, y));
            }
        }
        picture::write_png(w, h, &rgba)
    }

    #[test]
    fn exact_wcag_thresholds_distinguish_4_499_from_4_5_and_handle_transparency() {
        // Compute exact pair just below 4.5 and just at/above 4.5 on pure black (#000000, L=0).
        // For L_bg = 0, ratio = (L_fg + 0.05) / 0.05 = 4.5 => L_fg = 0.175.
        // sRGB gray 116/255 = 0.4549 -> L = 0.174647 -> ratio = 4.4929 (< 4.5 -> fail)
        // sRGB gray 117/255 = 0.4588 -> L = 0.177888 -> ratio = 4.5578 (>= 4.5 -> pass)
        let fail_colors = Colors {
            primary: "#3b82f6".into(),
            accent: "#93c5fd".into(),
            background: "#000000".into(),
            surface: "#000000".into(),
            text: "#747474".into(), // 116 -> ~4.49:1 on #000000
        };
        let checks = evaluate_contrast(&fail_colors, Preset::Comic, 1.0, true);
        let text_on_bg = checks
            .iter()
            .find(|c| c.foreground == Role::Text && c.background == Role::Background)
            .unwrap();
        assert_eq!(
            text_on_bg.state, "fail",
            "4.49 must fail normal 4.5 threshold: {text_on_bg:?}"
        );
        assert!(text_on_bg.ratio.unwrap() < 4.5);

        let pass_colors = Colors {
            text: "#757575".into(), // 117 -> ~4.56:1 on #000000
            ..fail_colors.clone()
        };
        let checks_pass = evaluate_contrast(&pass_colors, Preset::Comic, 1.0, true);
        let text_on_bg_pass = checks_pass
            .iter()
            .find(|c| c.foreground == Role::Text && c.background == Role::Background)
            .unwrap();
        assert_eq!(text_on_bg_pass.state, "pass");
        assert!(text_on_bg_pass.ratio.unwrap() >= 4.5);

        // Translucent glass over live video (solid_background = false) must report "unknown" (Depends on scene).
        let glass_checks = evaluate_contrast(&pass_colors, Preset::Poster, 0.78, false);
        let text_on_surface = glass_checks
            .iter()
            .find(|c| c.foreground == Role::Text && c.background == Role::Surface)
            .unwrap();
        assert_eq!(text_on_surface.state, "unknown");
        assert!(text_on_surface.ratio.is_none());

        // Solid background composites surface and proves contrast.
        let solid_checks = evaluate_contrast(&pass_colors, Preset::Poster, 0.78, true);
        let text_on_solid = solid_checks
            .iter()
            .find(|c| c.foreground == Role::Text && c.background == Role::Surface)
            .unwrap();
        assert_eq!(text_on_solid.state, "pass");
        assert!(text_on_solid.ratio.is_some());

        // Fix contrast resolves the failing pair cleanly.
        let fixed = fix_palette_contrast(&fail_colors, Preset::Comic, 1.0, true, None);
        let after = evaluate_contrast(&fixed, Preset::Comic, 1.0, true);
        assert!(
            after.iter().all(|c| c.state == "pass"),
            "all pairs pass after fix: {after:?}"
        );
    }

    #[test]
    fn image_extractor_handles_dark_light_transparent_flat_huge_and_invalid_inputs() {
        let fallback = palette_from_appearance(&json!({"dark": true})).colors;

        // Multi-color deterministic image: dark neutral bg, bright blue primary, magenta accent, crisp white text.
        let rich = make_png(32, 32, |x, y| {
            if y < 18 {
                [18, 20, 24, 255] // dark neutral background
            } else if x < 16 {
                [30, 120, 250, 255] // chromatic primary
            } else if y < 26 {
                [240, 40, 160, 255] // distant accent
            } else {
                [245, 245, 248, 255] // bright text
            }
        });
        let (p1, thumb) = extract_from_image_bytes(&rich, &fallback).unwrap();
        let (p2, _) = extract_from_image_bytes(&rich, &fallback).unwrap();
        assert_eq!(p1.colors, p2.colors, "extraction is deterministic");
        assert!(thumb.starts_with(b"\x89PNG"));
        assert!(p1.detected_clusters >= 4);

        // Flat single-color image retains detected color and marks filled roles.
        let flat = make_png(8, 8, |_, _| [220, 40, 40, 255]);
        let (pf, _) = extract_from_image_bytes(&flat, &fallback).unwrap();
        assert_eq!(pf.detected_clusters, 1);
        assert_eq!(pf.colors.primary, "#dc2828");
        assert_eq!(pf.filled.len(), 4);

        // Fully transparent image is refused.
        let empty = make_png(8, 8, |_, _| [255, 0, 0, 10]);
        assert!(extract_from_image_bytes(&empty, &fallback).is_err());

        // Broken / invalid image is refused.
        assert!(extract_from_image_bytes(b"not an image", &fallback).is_err());

        // Oversized header (>24 MP) is refused before decoding.
        let mut huge = make_png(2, 2, |_, _| [0, 0, 0, 255]);
        huge[16..20].copy_from_slice(&6000u32.to_be_bytes());
        huge[20..24].copy_from_slice(&5000u32.to_be_bytes()); // 30 MP
        assert!(extract_from_image_bytes(&huge, &fallback).is_err());
    }

    #[test]
    fn all_overlay_types_and_six_presets_create_clean_atomic_overlays() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            let colors = theme_palette(&e.config()).colors;
            for (i, &kind) in OverlayType::ALL.iter().enumerate() {
                let preset = Preset::ALL[i % Preset::ALL.len()];
                let spec = BuildSpec {
                    name: kind.default_name().into(),
                    kind,
                    preset,
                    colors: colors.clone(),
                    layout: Layout::for_type(kind, None),
                    solid_background: true,
                    surface_opacity: preset.default_opacity(),
                    extras: BTreeMap::new(),
                };
                let (group, row_id, _checks) = create_overlay(&e, &spec, true).unwrap();
                assert!(!group.is_empty() && !row_id.is_empty());
                let meta = groups::meta(&e.config(), &group);
                assert!(meta.files.iter().any(|f| f.name == "index.html"));
                assert!(meta.files.iter().any(|f| f.name == "style.css"));
                assert!(meta.files.iter().any(|f| f.name == "overlay.js"));
                assert_eq!(meta.permissions, kind.permissions());
                // Creating again with the same name gets a collision-safe suffix.
                let (copy_group, _, _) = create_overlay(&e, &spec, true).unwrap();
                assert_ne!(copy_group, group);
            }
            // Smart suggestions return every type with no duplicates.
            let ranked = suggestions(&e);
            assert_eq!(ranked.len(), OverlayType::ALL.len());
            let unique: HashSet<&str> = ranked.iter().filter_map(|s| s["type"].as_str()).collect();
            assert_eq!(unique.len(), OverlayType::ALL.len());
        });
    }

    fn decoded(file: &groups::File) -> Vec<u8> {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(&file.content).unwrap()
    }

    /// Writes every style's pages for `dev/styles.mjs` to photograph: `STYLES_OUT=dir cargo test write_the_styles -- --ignored`.
    #[test]
    #[ignore = "writes files for dev/styles.mjs"]
    fn write_the_styles() {
        let out = std::path::PathBuf::from(std::env::var_os("STYLES_OUT").expect("STYLES_OUT says where"));
        for (preset, kind) in Preset::ALL
            .iter()
            .flat_map(|preset| OverlayType::ALL.map(|kind| (*preset, kind)))
        {
            let mut layout = Layout::for_type(kind, None);
            (layout.width, layout.height) = kind.aspect_dimensions(false);
            let built = overlay_templates::build(&BuildSpec {
                name: kind.default_name().into(),
                kind,
                preset,
                colors: preset.verified_palette(),
                layout,
                solid_background: kind == OverlayType::Starting,
                surface_opacity: preset.default_opacity(),
                extras: BTreeMap::new(),
            });
            let folder = out.join(format!("{}-{}", preset.id(), kind.id()));
            std::fs::create_dir_all(&folder).unwrap();
            for file in &built.meta.files {
                std::fs::write(folder.join(&file.name), decoded(file)).unwrap();
            }
            let page = &built.meta.template.pages[0];
            let about = json!({"settings": built.values, "width": page.width, "height": page.height});
            std::fs::write(folder.join("about.json"), about.to_string()).unwrap();
        }
    }

    #[test]
    fn an_overlay_starts_in_its_style_s_colours_and_my_look_s() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            let begun = act(&e, &json!({"action": "begin", "value": {}})).unwrap();
            let id = begun["entityId"].as_str().unwrap().to_owned();
            let after = |changes: Value| {
                let patch = json!({"action": "patch", "value": {"draftId": id, "changes": changes}});
                act(&e, &patch).unwrap();
                read(&e, &json!({"draftId": id})).unwrap()["colors"].clone()
            };
            let colours = |preset: Preset| serde_json::to_value(preset.verified_palette()).unwrap();
            assert_eq!(after(json!({"preset": "deco"})), colours(Preset::Deco));
            assert_eq!(
                after(json!({"preset": "neon"})),
                colours(Preset::Arcade),
                "the old names work"
            );
            // Colours the person picked stay when the style changes.
            let mine = after(json!({"colors": {"primary": "#ff00aa"}}));
            assert_eq!(after(json!({"preset": "comic"})), mine);
            // My look's colours go in, and what is written over them stays readable.
            e.change(|config| config.look = json!({"main": "#101010"}).as_object().unwrap().clone());
            let own = starting_palette(&e.config(), Preset::Poster);
            assert_eq!(own.primary, "#101010");
            assert_eq!(own.accent, Preset::Poster.verified_palette().accent);
        });
    }

    #[test]
    fn a_font_goes_into_the_page_as_one_name_and_empty_is_the_style_s() {
        let css = |font: &str| {
            let mut layout = Layout::for_type(OverlayType::Goal, None);
            layout.font = font.into();
            let spec = BuildSpec {
                name: "Goal".into(),
                kind: OverlayType::Goal,
                preset: Preset::Arcade,
                colors: Preset::Arcade.verified_palette(),
                layout,
                solid_background: false,
                surface_opacity: 1.0,
                extras: BTreeMap::new(),
            };
            let files = overlay_templates::build(&spec).meta.files;
            let file = files.iter().find(|f| f.name == "style.css").unwrap();
            String::from_utf8(decoded(file)).unwrap()
        };
        assert!(!css("").contains("--sz-title:"));
        assert!(css("Jersey 10").contains("--sz-title: \"Jersey 10\";"));
        assert!(css("Inter, sans-serif").contains("--sz-title: Inter, sans-serif;"));
        assert!(!css("x;} body{display:none").contains("body{display"));
        // The lettering of every style comes with Streamerz.
        let known: Vec<&str> = crate::core::fonts::names().collect();
        for line in css("").lines().filter(|line| line.contains("--own-")) {
            for name in line.split('"').skip(1).step_by(2) {
                assert!(known.contains(&name), "{name} is not in the font library");
            }
        }
    }

    #[test]
    fn a_full_page_holds_its_widgets_each_in_its_own_box_with_its_own_switch() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            let mut extras = BTreeMap::new();
            // Unknown widgets, repeats and the full-canvas Starting Soon are left out.
            extras.insert("widgets".into(), json!(["goal", "chat", "nope", "chat", "starting"]));
            let spec = BuildSpec {
                name: "Layout".into(),
                kind: OverlayType::Page,
                preset: Preset::Arcade,
                colors: theme_palette(&e.config()).colors,
                layout: Layout::for_type(OverlayType::Page, None),
                solid_background: false,
                surface_opacity: 0.8,
                extras,
            };
            let (group, _, _) = create_overlay(&e, &spec, true).unwrap();
            let config = e.config();
            let meta = groups::meta(&config, &group);
            let file = |name: &str| String::from_utf8(groups::read_file(&config, &group, name).unwrap()).unwrap();
            let html = file("index.html");
            assert!(html.contains(r#"<div id="w-goal" class="widget" data-widget="goal" style="left:600px;top:940px;width:720px;height:110px">"#));
            assert!(html.contains(r#"id="w-chat""#) && html.contains(r#"id="chat-list""#));
            assert!(!html.contains("w-camera") && !html.contains("start-clock"));
            // Each widget's script runs in its own block, then the page places and shows them.
            let js = file("overlay.js");
            assert!(js.contains("sz.preview && list") && js.contains("streamerz.chat("));
            assert!(crate::package::checks(&config, &group).is_empty());
            assert!(js.contains(r#"const widgets = ["goal", "chat"];"#));
            assert_eq!(js.matches("\n  {\n").count(), 2);
            // Every widget gets its own settings, box and switch, and the page asks only for what they need.
            let names: Vec<&str> = meta.variables.iter().map(|v| v.name.as_str()).collect();
            for want in [
                "goalTitle",
                "goalX",
                "goalY",
                "goalW",
                "goalH",
                "maxMessages",
                "chatX",
                "chatH",
            ] {
                assert!(names.contains(&want), "{want} missing");
            }
            assert!(!names.contains(&"frameLabel"));
            let controls: Vec<&str> = meta.template.controls.iter().map(|c| c.name.as_str()).collect();
            assert_eq!(
                controls,
                ["visible", "showGoal", "addOne", "resetGoal", "showChat", "clear"]
            );
            assert_eq!(meta.permissions, ["alerts.read", "values.write", "chat.read"]);
            assert_eq!(meta.template.requires, ["twitch"]);
            assert_eq!(meta.template.pages[0].width, 1920);
            assert_eq!(groups::values(&config, &group).get("chatW"), Some(&json!(460.0)));
        });
    }

    #[test]
    fn the_generator_turns_a_page_s_widgets_on_and_off() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            let begun = act(&e, &json!({"action": "begin", "value": {}})).unwrap();
            let id = begun["entityId"].as_str().unwrap().to_owned();
            let patch = |changes: Value| {
                act(
                    &e,
                    &json!({"action": "patch", "value": {"draftId": id, "changes": changes}}),
                )
                .unwrap();
            };
            patch(json!({"type": "page"}));
            let on = |view: &Value| -> Vec<String> {
                view["widgets"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|w| w["on"] == true)
                    .map(|w| w["id"].as_str().unwrap().to_owned())
                    .collect()
            };
            let view = read(&e, &json!({"draftId": id})).unwrap();
            assert_eq!(view["name"], "Stream Layout");
            assert_eq!(view["widgets"].as_array().unwrap().len(), 6);
            assert_eq!(on(&view), ["camera", "chat", "alerts", "goal"]);
            assert_eq!(view["widgets"][0]["box"], json!([1400, 40, 480, 270]));
            patch(json!({"extras": {"widgets": ["chat", "poll"]}}));
            let view = read(&e, &json!({"draftId": id})).unwrap();
            assert_eq!(on(&view), ["chat", "poll"]);
            // Another type lists no widgets.
            patch(json!({"type": "chat"}));
            assert!(read(&e, &json!({"draftId": id})).unwrap()["widgets"]
                .as_array()
                .unwrap()
                .is_empty());
        });
    }

    #[test]
    fn widgets_stay_inside_any_page_size() {
        for (w, h) in [
            (1920, 1080),
            (1080, 1920),
            (1280, 720),
            (720, 1280),
            (400, 300),
            (64, 64),
        ] {
            for kind in OverlayType::WIDGETS {
                let (x, y, bw, bh) = overlay_templates::widget_place(kind, w, h);
                assert!(x + bw <= w && y + bh <= h && bw > 0 && bh > 0, "{kind:?} at {w}x{h}");
            }
        }
        let mut extras = BTreeMap::new();
        assert_eq!(overlay_templates::page_widgets(&extras).len(), 4);
        extras.insert("widgets".into(), json!([]));
        assert!(overlay_templates::page_widgets(&extras).is_empty());
    }

    #[test]
    fn generator_draft_round_trip_and_undo_work_without_network() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            let begun = act(&e, &json!({"action": "begin", "value": {}})).unwrap();
            let draft_id = begun["entityId"].as_str().unwrap().to_owned();
            let view = read(&e, &json!({"draftId": draft_id})).unwrap();
            assert_eq!(view["domain"], DOMAIN);
            assert_eq!(view["step"], "colors");
            assert_eq!(view["presets"].as_array().unwrap().len(), 6);
            assert_eq!(view["suggestions"].as_array().unwrap().len(), 8);

            // Cannot jump to customize before choosing a type.
            assert!(act(
                &e,
                &json!({"action": "step", "itemId": draft_id, "value": {"step": "customize"}})
            )
            .is_err());

            // Patch color + undo restores prior color.
            let orig_primary = view["colors"]["primary"].as_str().unwrap().to_owned();
            act(
                &e,
                &json!({"action": "patch", "itemId": draft_id, "value": {"changes": {"colors": {"primary": "#ff00aa"}, "type": "alerts", "preset": "arcade"}}}),
            )
            .unwrap();
            let edited = read(&e, &json!({"draftId": draft_id})).unwrap();
            assert_eq!(edited["colors"]["primary"], "#ff00aa");
            assert_eq!(edited["type"], "alerts");
            assert_eq!(edited["canUndo"], true);

            act(&e, &json!({"action": "undo_palette", "itemId": draft_id, "value": {}})).unwrap();
            let undone = read(&e, &json!({"draftId": draft_id})).unwrap();
            assert_eq!(undone["colors"]["primary"], orig_primary);

            // Handoff action is omitted while the assistant is disabled.
            assert!(!undone["actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["id"] == "prepare_ai"));

            // Enabling the assistant exposes prepare_ai and populates the assistant draft context.
            e.change(|config| config.ai_assistant.enabled = true);
            let with_assistant = read(&e, &json!({"draftId": draft_id})).unwrap();
            assert!(with_assistant["actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["id"] == "prepare_ai"));
            let prepared = act(&e, &json!({"action": "prepare_ai", "itemId": draft_id, "value": {}})).unwrap();
            assert_eq!(prepared["brief"]["type"], "alerts");
            assert_eq!(prepared["brief"]["preset"], "arcade");
            assert_eq!(prepared["intent"]["op"], "ask");
            let assistant_view = crate::core::ai_assistant::read(&e, &json!({}));
            assert_eq!(assistant_view["draft"]["brief"], true);
            assert!(assistant_view["draft"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("arcade")));

            // Create overlay cleanly.
            let created = act(
                &e,
                &json!({"action": "create", "itemId": draft_id, "value": {"requestId": "req-1"}}),
            )
            .unwrap();
            assert_eq!(created["state"], "done");
            let saved_id = created["saved"].as_str().unwrap().to_owned();
            // Idempotent retry by requestId returns the same row ID without creating a duplicate.
            let retry = act(
                &e,
                &json!({"action": "create", "itemId": draft_id, "value": {"requestId": "req-1"}}),
            )
            .unwrap();
            assert_eq!(retry["entityId"], saved_id);

            // Export .streamerz package directly from draft.
            let export_file = std::env::temp_dir().join(format!("streamerz-gen-{}.streamerz", std::process::id()));
            let exported = act(
                &e,
                &json!({"action": "export", "itemId": draft_id, "value": {"path": export_file.display().to_string()}}),
            )
            .unwrap();
            assert_eq!(exported["state"], "done");
            let raw_zip = std::fs::read(&export_file).unwrap();
            let unpacked = crate::package::open(&raw_zip).unwrap();
            assert!(unpacked.meta.files.iter().any(|file| file.name == "index.html"));
            let _ = std::fs::remove_file(&export_file);

            // Handoff hook works on both draft IDs and installed overlay row IDs.
            let handoff = customize_overlay_with_ai(&e, &saved_id).unwrap();
            assert_eq!(handoff["state"], "done");
            assert_eq!(handoff["intent"]["op"], "ask");
            assert!(pending_ai_handoff().is_some());
            assert!(take_ai_handoff().is_some());
            assert!(pending_ai_handoff().is_none());
            let _ = crate::core::ai_assistant::set_enabled(&e, false);
        });
    }

    #[test]
    fn all_six_preset_palettes_pass_wcag_aa_contrast_and_aspect_dimensions_toggle() {
        for preset in Preset::ALL {
            let palette = preset.verified_palette();
            let checks = evaluate_contrast(&palette, preset, 1.0, true);
            assert!(
                checks.iter().all(|c| c.state == "pass"),
                "preset {} must pass WCAG AA: {checks:?}",
                preset.id()
            );
        }
        for kind in OverlayType::ALL {
            let (lw, lh) = kind.aspect_dimensions(false);
            let (pw, ph) = kind.aspect_dimensions(true);
            assert!(lw > 0 && lh > 0 && pw > 0 && ph > 0);
        }
    }
}
