//! The fonts that come with Streamerz, for overlays: they look the same in OBS on any computer, with nothing to
//! install. Made by `dev/fonts.py`, whose list this one follows; licences in `assets/overlays/fonts/LICENSES.txt`.

pub struct Font {
    /// As CSS and the font list write it.
    pub name: &'static str,
    /// Its file, `/overlays/-/fonts/<id>.woff2`.
    pub id: &'static str,
    /// One weight, or from the lightest to the heaviest.
    pub weight: &'static str,
    /// What it looks like, to choose by: "hand", "pixel", "gothic"...
    pub look: &'static str,
    pub italic: bool,
    bytes: &'static [u8],
}

macro_rules! font {
    ($name:literal, $id:literal, $weight:literal, $look:literal) => {
        font!(@ $name, $id, $weight, $look, false)
    };
    ($name:literal, $id:literal, $weight:literal, $look:literal, italic) => {
        font!(@ $name, $id, $weight, $look, true)
    };
    (@ $name:literal, $id:literal, $weight:literal, $look:literal, $italic:literal) => {
        Font {
            name: $name,
            id: $id,
            weight: $weight,
            look: $look,
            italic: $italic,
            bytes: include_bytes!(concat!("../../assets/overlays/fonts/", $id, ".woff2")),
        }
    };
}

pub const ALL: &[Font] = &[
    font!("Barlow Condensed", "barlow-condensed", "600", "plain"),
    font!("Bowlby One", "bowlby-one", "400", "poster"),
    font!("Bungee", "bungee", "400", "poster"),
    font!("Caveat Brush", "caveat-brush", "400", "hand"),
    font!("Chewy", "chewy", "400", "round"),
    font!("Cinzel Decorative", "cinzel-decorative", "700", "old print"),
    font!("Courier Prime", "courier-prime", "400", "typewriter"),
    font!("Covered By Your Grace", "covered-by-your-grace", "400", "hand"),
    font!("Creepster", "creepster", "400", "horror"),
    font!("Damion", "damion", "400", "script"),
    font!("DynaPuff", "dynapuff", "400 700", "round"),
    font!("Fraunces", "fraunces", "400 900", "serif"),
    font!("Fraunces", "fraunces-italic", "400 900", "serif", italic),
    font!("Gabarito", "gabarito", "400 900", "plain"),
    font!("Gloock", "gloock", "400", "serif"),
    font!("Grenze Gotisch", "grenze-gotisch", "400 800", "gothic"),
    font!("IM Fell English", "im-fell-english", "400", "old print"),
    font!("IM Fell English", "im-fell-english-italic", "400", "old print", italic),
    font!("Jacquard 24", "jacquard-24", "400", "gothic"),
    font!("Jersey 10", "jersey-10", "400", "pixel"),
    font!("Knewave", "knewave", "400", "brush"),
    font!("Lilita One", "lilita-one", "400", "round"),
    font!("Limelight", "limelight", "400", "deco"),
    font!("Mansalva", "mansalva", "400", "hand"),
    font!("Monoton", "monoton", "400", "neon"),
    font!("Nunito", "nunito", "400 900", "plain"),
    font!("Permanent Marker", "permanent-marker", "400", "hand"),
    font!("Reenie Beanie", "reenie-beanie", "400", "hand"),
    font!("Rye", "rye", "400", "western"),
    font!("Silkscreen", "silkscreen", "400", "pixel"),
    font!("Special Elite", "special-elite", "400", "typewriter"),
    font!("Titan One", "titan-one", "400", "round"),
    font!("VT323", "vt323", "400", "pixel"),
    font!("Yellowtail", "yellowtail", "400", "script"),
];

/// The names alone, each once, by name.
pub fn names() -> impl Iterator<Item = &'static str> {
    ALL.iter().filter(|font| !font.italic).map(|font| font.name)
}

/// The font list of a form: the ones that come with Streamerz first. `empty` names the first line (none chosen).
pub fn widget(empty: Option<&str>) -> serde_json::Value {
    let mut widget = serde_json::json!({"kind": "font", "own": names().collect::<Vec<_>>()});
    if let Some(empty) = empty {
        widget["empty"] = empty.into();
    }
    widget
}

/// A file of `/overlays/-/fonts/`.
pub fn file(name: &str) -> Option<&'static [u8]> {
    let id = name.strip_suffix(".woff2")?;
    ALL.iter().find(|font| font.id == id).map(|font| font.bytes)
}

/// The style sheet every overlay gets. A browser loads only the fonts a page uses.
pub fn css() -> String {
    let mut out = String::with_capacity(ALL.len() * 170);
    for Font {
        name,
        id,
        weight,
        italic,
        ..
    } in ALL
    {
        let style = if *italic { "italic" } else { "normal" };
        out += &format!(
            "@font-face{{font-family:\"{name}\";font-style:{style};font-weight:{weight};font-display:block;src:url(fonts/{id}.woff2) format(\"woff2\")}}\n"
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_the_one_the_fonts_were_made_from() {
        let made = include_str!("../../dev/fonts.py");
        let (_, list) = made.split_once("FONTS = {").unwrap();
        let mut made: Vec<_> = list
            .split_once("\n}")
            .unwrap()
            .0
            .lines()
            .filter_map(|line| line.split('"').nth(1))
            .collect();
        made.sort();
        let mut here: Vec<_> = ALL
            .iter()
            .map(|font| format!("{}{}", font.name, if font.italic { " Italic" } else { "" }))
            .collect();
        here.sort();
        assert_eq!(here, made);
        let licences = include_str!("../../assets/overlays/fonts/LICENSES.txt");
        for name in here {
            assert!(licences.contains(&format!("\n{name}: ")), "{name} has no licence");
        }
    }

    #[test]
    fn every_font_is_served_and_named_in_the_style_sheet() {
        let css = css();
        for font in ALL {
            assert!(
                file(&format!("{}.woff2", font.id)).unwrap().starts_with(b"wOF2"),
                "{}",
                font.id
            );
            assert!(css.contains(&format!("url(fonts/{}.woff2)", font.id)));
        }
        assert!(file("../client.js").is_none() && file("bungee").is_none());
        assert_eq!(names().count(), 32);
    }
}
