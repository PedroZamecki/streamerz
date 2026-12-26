//! The looks of the face filters: their ids, their groups and a small picture of each on a drawn head (no real
//! person). What they are made of is in the OBS module's own repository.

pub struct Look {
    pub id: &'static str,
    pub group: &'static str,
    /// WebP, 176 points a side.
    pub picture: &'static [u8],
}

macro_rules! looks {
    ($($group:literal: $($id:literal),+;)+) => {
        pub const LOOKS: &[Look] = &[$($(Look {
            id: $id,
            group: $group,
            picture: include_bytes!(concat!("../../../assets/faces/", $id, ".webp")),
        }),+),+];
        pub const IDS: &[&str] = &[$($($id),+),+];
        pub const GROUPS: &[&str] = &[$($group),+];
    };
}
looks! {
    "room": "soft_room", "no_room", "dark_room", "gray_room";
    "animals": "bunny", "cat", "dog", "horns", "unicorn";
    "hats": "cowboy", "crown", "flowers", "party", "top_hat";
    "glasses": "gentleman", "heart_glasses", "shades", "specs";
    "makeup": "glam", "natural", "soft_skin";
    "paint": "butterfly", "tiger";
    "magic": "bubbles", "dragon", "halo", "kisses", "love", "rainbow", "tears", "wink";
    "shape": "alien", "big_eyes", "big_mouth", "chipmunk", "tiny_face";
    "season": "reindeer", "santa", "skull", "snow";
    "colour": "golden", "noir";
}

/// Those with a part that can take a colour of one's own.
pub const COLOURED: &[&str] = &[
    "bunny",
    "butterfly",
    "cat",
    "cowboy",
    "crown",
    "dog",
    "dragon",
    "flowers",
    "gentleman",
    "glam",
    "halo",
    "heart_glasses",
    "horns",
    "kisses",
    "love",
    "natural",
    "party",
    "reindeer",
    "santa",
    "shades",
    "specs",
    "top_hat",
    "unicorn",
    "wink",
];

pub fn look(id: &str) -> Option<&'static Look> {
    LOOKS.iter().find(|look| look.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_has_its_own_small_picture() {
        let files = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/faces")).unwrap();
        assert_eq!(
            files.count(),
            LOOKS.len(),
            "a picture nobody shows, or a look without one"
        );
        for look in LOOKS {
            assert_eq!(
                LOOKS.iter().filter(|other| other.id == look.id).count(),
                1,
                "{}",
                look.id
            );
            assert_eq!(&look.picture[8..12], b"WEBP", "{}", look.id);
            assert!(look.picture.len() < 8000, "{}", look.id);
        }
        assert!(COLOURED.iter().all(|id| look(id).is_some()));
    }
}
