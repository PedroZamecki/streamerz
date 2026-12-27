//! What a chat line is laid out by, wherever it is drawn: the order words are read in, and what a modifier does
//! to an emote's pixels.

/// Which way a word is read: `true` from right to left. None: it goes with the words around it (a number, a picture).
pub fn direction(text: &str) -> Option<bool> {
    text.chars().find_map(|c| match c as u32 {
        0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF => Some(true),
        _ => c.is_alphabetic().then_some(false),
    })
}

/// The pieces of one line from left to right: those of a run read from right to left are turned around.
pub fn visual_order(directions: &[Option<bool>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..directions.len()).collect();
    let mut at = 0;
    while at < order.len() {
        if directions[at] != Some(true) {
            at += 1;
            continue;
        }
        let run = directions[at..].iter().take_while(|d| **d != Some(false)).count();
        let last = directions[at..at + run]
            .iter()
            .rposition(|d| *d == Some(true))
            .unwrap_or(0);
        order[at..=at + last].reverse();
        at += run;
    }
    order
}

/// Modifiers of an emote picture (FFZ's flags).
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct Mods(u8);

impl Mods {
    pub const FLIP_X: u8 = 1 << 0;
    pub const FLIP_Y: u8 = 1 << 1;
    pub const WIDE: u8 = 1 << 2;
    pub const GREY: u8 = 1 << 3;
    pub const SEPIA: u8 = 1 << 4;
    pub const HYPER_RED: u8 = 1 << 5;
    pub const CURSED: u8 = 1 << 6;
    const PIXEL_MASK: u8 = Self::FLIP_X | Self::FLIP_Y | Self::SEPIA | Self::HYPER_RED | Self::CURSED;

    pub fn from_json(value: &serde_json::Value) -> Self {
        let mut bits = 0u8;
        for name in value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
        {
            bits |= match name {
                "flipX" => Self::FLIP_X,
                "flipY" => Self::FLIP_Y,
                "wide" => Self::WIDE,
                "grey" => Self::GREY,
                "sepia" => Self::SEPIA,
                "hyperRed" => Self::HYPER_RED,
                "cursed" => Self::CURSED,
                _ => 0,
            };
        }
        Self(bits)
    }

    pub fn bits(self) -> u8 {
        self.0
    }

    pub fn is_wide(self) -> bool {
        self.0 & Self::WIDE != 0
    }

    pub fn is_grey(self) -> bool {
        self.0 & Self::GREY != 0
    }

    pub fn pixel_bits(self) -> u8 {
        self.0 & Self::PIXEL_MASK
    }

    pub fn without_wide(self) -> Self {
        Self(self.0 & !Self::WIDE)
    }
}

/// A frame of `w` by `h` straight BGRA pixels with the modifiers of `bits` (see `Mods::pixel_bits`).
pub fn modify(raw: &[u8], w: usize, h: usize, bits: u8) -> Vec<u8> {
    let has = |flag: u8| bits & flag != 0;
    let mut out = vec![0u8; w * h * 4];
    if raw.len() < out.len() {
        return out;
    }
    for y in 0..h {
        let sy = if has(Mods::FLIP_Y) { h - 1 - y } else { y };
        for x in 0..w {
            let sx = if has(Mods::FLIP_X) { w - 1 - x } else { x };
            let from = (sy * w + sx) * 4;
            let to = (y * w + x) * 4;
            let [mut b, mut g, mut r] = [raw[from] as f32, raw[from + 1] as f32, raw[from + 2] as f32];
            let a = raw[from + 3];
            if a > 0 {
                if has(Mods::CURSED) {
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    let v = ((lum * 0.7 - 127.5) * 2.5 + 127.5).clamp(0.0, 255.0);
                    [r, g, b] = [v; 3];
                }
                if has(Mods::SEPIA) {
                    [r, g, b] = [
                        (0.393 * r + 0.769 * g + 0.189 * b).clamp(0.0, 255.0),
                        (0.349 * r + 0.686 * g + 0.168 * b).clamp(0.0, 255.0),
                        (0.272 * r + 0.534 * g + 0.131 * b).clamp(0.0, 255.0),
                    ];
                }
                if has(Mods::HYPER_RED) {
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    r = (lum * 1.4 + 60.0).clamp(0.0, 255.0);
                    g = (g * 0.25).clamp(0.0, 255.0);
                    b = (b * 0.25).clamp(0.0, 255.0);
                }
            }
            out[to..to + 4].copy_from_slice(&[b.round() as u8, g.round() as u8, r.round() as u8, a]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_read_from_right_to_left_are_turned_around_and_the_rest_stays() {
        let order = |words: &[&str]| visual_order(&words.iter().map(|w| direction(w)).collect::<Vec<_>>());
        assert_eq!(order(&["good", "luck", "7"]), [0, 1, 2]);
        assert_eq!(order(&["שלום", "עולם"]), [1, 0]);
        // A number between them is inside the run; one after it, and what comes before, stay where they are.
        assert_eq!(order(&["", "مرحبا", "7", "يا", "!"]), [0, 3, 2, 1, 4]);
        assert_eq!(order(&["say", "שלום", "עולם", "now", "עולם"]), [0, 2, 1, 3, 4]);
        assert_eq!(direction("123"), None);
    }

    #[test]
    fn a_flip_turns_the_pixels_and_keeps_their_alpha() {
        let raw = [1, 2, 3, 255, 4, 5, 6, 9];
        assert_eq!(modify(&raw, 2, 1, Mods::FLIP_X), [4, 5, 6, 9, 1, 2, 3, 255]);
        assert_eq!(modify(&raw, 2, 1, Mods::FLIP_Y), raw);
        assert_eq!(modify(&raw[..4], 2, 1, 0), [0; 8], "a frame cut short is left out");
    }
}
