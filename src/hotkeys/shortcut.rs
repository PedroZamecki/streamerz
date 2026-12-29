//! The recorder offers the same keys as the listener. A form keeps its old field
//! values and indexes, including Keyboard Press's different modifier flags.
use super::{by_name, norm, offered, Key, ALT, CTRL, META, SHIFT};
use serde_json::{json, Value};

/// The key as the recorder says it, when it is pressed.
#[cfg(windows)]
fn native(key: &Key) -> String {
    use super::layout::windows::{sign, OEM};
    // A punctuation code is another sign on another layout: it goes along, to tell a layout changed since.
    let sign = OEM.contains(&key.vk).then(|| sign(key.vk)).flatten();
    format!("vk:{}{}", key.vk, sign.map(String::from).unwrap_or_default())
}

#[cfg(not(windows))]
fn native(key: &Key) -> String {
    format!("xkb:{}", key.keysym)
}

fn model(list: &[Key], code: i64, mask: i64) -> Value {
    let options: Vec<_> = list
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
    model(&offered(code), code, mask)
}

pub fn lock(code: i64, mask: i64, masks: &[i64]) -> Value {
    let list = offered(code);
    let mut spec = model(&list, code, mask);
    // The code and not its place in the list, which the keyboard's layout can change before it is saved.
    spec["values"] = list.iter().map(|k| json!({"code":k.code})).collect();
    spec["off"] = json!({"code":0});
    spec["masks"] = json!((0..16).map(|m| masks.iter().position(|&v| v == m)).collect::<Vec<_>>());
    spec
}

pub fn keyboard(name: &str, flags: i64) -> Value {
    let code = by_name(name).map_or(0, |k| k.code);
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
    let list = offered(code);
    let mut spec = model(&list, code, mask as i64);
    spec["values"] = json!(list.iter().map(|k| &k.name).collect::<Vec<_>>());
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
        let list = offered(-4095);
        let slash = list.iter().position(|k| k.name == "/").unwrap();
        assert_eq!(
            spec["keys"][slash]["native"],
            if cfg!(windows) { "vk:191/" } else { "xkb:slash" }
        );
        let at = list.iter().position(|k| k.code == -4095).unwrap();
        assert_eq!(spec["values"][at], "F14");
        assert_eq!(
            spec["keys"][at]["native"],
            if cfg!(windows) { "vk:125" } else { "xkb:F14" }
        );
    }
}
