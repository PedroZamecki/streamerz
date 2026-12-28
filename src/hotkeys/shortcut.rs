//! The recorder offers the same keys as the listener. A form keeps its old field
//! values and indexes, including Keyboard Press's different modifier flags.
use super::{keys, norm, Key, ALT, CTRL, META, SHIFT};
use serde_json::{json, Value};

fn native(key: &Key) -> String {
    if cfg!(windows) {
        // A punctuation code is another sign on another layout, so the sign has to match too.
        let sign = if key.vk >= 0xba { key.name.as_str() } else { "" };
        format!("vk:{}{sign}", key.vk)
    } else {
        format!("xkb:{}", key.keysym)
    }
}

fn model(code: i64, mask: i64) -> Value {
    let options: Vec<_> = keys()
        .iter()
        .map(|k| {
            json!({
                "name":k.name, "native":native(k), "code":k.code
            })
        })
        .collect();
    json!({"keys":options, "code":code, "mask":norm(mask)})
}

pub fn trigger(code: i64, mask: i64) -> Value {
    model(code, mask)
}

pub fn lock(code: i64, mask: i64, masks: &[i64]) -> Value {
    let mut spec = model(code, mask);
    // The two original choices are indexes, starting with None in the key list.
    spec["values"] = json!((1..=keys().len()).collect::<Vec<_>>());
    spec["off"] = 0.into();
    spec["masks"] = json!((0..16).map(|m| masks.iter().position(|&v| v == m)).collect::<Vec<_>>());
    spec
}

pub fn keyboard(name: &str, flags: i64) -> Value {
    let code = keys()
        .iter()
        .find(|k| k.name.eq_ignore_ascii_case(name) || k.keysym.eq_ignore_ascii_case(name))
        .map_or(0, |k| k.code);
    let masks: Vec<_> = (0..16)
        .map(|m| {
            [(ALT, 1), (CTRL, 2), (SHIFT, 4), (META, 8)]
                .iter()
                .filter(|(bit, _)| m & bit != 0)
                .map(|(_, v)| v)
                .sum::<i64>()
                .to_string()
        })
        .collect();
    let mask = masks.iter().position(|m| m == &flags.to_string()).unwrap_or_default();
    let mut spec = model(code, mask as i64);
    spec["values"] = json!(keys().iter().map(|k| &k.name).collect::<Vec<_>>());
    spec["off"] = "".into();
    spec["masks"] = masks.into();
    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_press_uses_sendinput_flags_and_names() {
        let spec = keyboard("F14", 5);
        assert_eq!(spec["code"], -4095);
        assert_eq!(spec["mask"], SHIFT | ALT);
        assert_eq!(spec["masks"][(CTRL | META) as usize], "10");
        let slash = keys().iter().position(|k| k.name == "/").unwrap();
        assert_eq!(
            spec["keys"][slash]["native"],
            if cfg!(windows) { "vk:191/" } else { "xkb:slash" }
        );
        let at = keys().iter().position(|k| k.code == -4095).unwrap();
        assert_eq!(spec["values"][at], "F14");
        assert_eq!(
            spec["keys"][at]["native"],
            if cfg!(windows) { "vk:125" } else { "xkb:F14" }
        );
    }
}
