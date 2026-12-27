//! What a page paints behind its text goes away, and its text stays readable over a game. Both engines run the same
//! script before the page does, and again in the page there is when an option changes: nothing is loaded again.
use serde_json::{json, Value};

pub fn script(page: &Value) -> String {
    let options = json!({
        // An overlay is made to be laid over things: it paints only what it means to.
        "clear": page["transparent"] == true && page["overlay"] != true,
        "locked": page["locked"] == true,
        "messages": page["onlyMessages"] != false,
        "chat": page["chat"],
        "opacity": page["opacity"].as_u64().unwrap_or(100).min(100) as f32 / 100.,
        "css": page["css"].as_str().unwrap_or_default(),
    });
    format!("if(window===window.top)({})({options})", include_str!("backdrop.js"))
}

/// What `script` says of these two is not the same.
pub fn changed(old: &Value, new: &Value) -> bool {
    ["transparent", "onlyMessages", "locked", "chat", "opacity"]
        .iter()
        .any(|key| old[*key] != new[*key])
}
