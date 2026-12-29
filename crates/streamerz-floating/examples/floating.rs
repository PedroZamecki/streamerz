//! The window by itself, for quick work on it: `cargo run -p streamerz-floating --example floating --features
//! test-support`, then JSON lines on stdin. The app runs the same with its own icons (`Streamerz --floating-chat`).
use std::borrow::Cow;

#[path = "../../../assets/lucide.rs"]
#[allow(dead_code)]
mod lucide;
static ICONS: streamerz_common::pack::Pack = streamerz_common::pack::Pack(include_bytes!("../../../assets/icons.pack"));

fn asset(path: &str) -> Option<Cow<'static, [u8]>> {
    // Beside the program, for one taken to another computer. Else where it was built.
    let beside = std::env::current_exe().ok()?.with_file_name("assets");
    let built = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
    let root = if beside.is_dir() { &beside } else { built }.display().to_string();
    let path = match path.split_once('/')? {
        ("brands", name) => format!("{root}/icons/{name}"),
        ("icons", name) => {
            let name = name.trim_end_matches(".svg");
            let Some((_, body)) = lucide::ICONS.iter().find(|(own, _)| *own == name) else {
                return ICONS.get(name).map(Cow::Owned);
            };
            return Some(Cow::Owned(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{body}</svg>").into_bytes()));
        }
        _ => format!("{root}/{path}"),
    };
    std::fs::read(path).ok().map(Cow::Owned)
}

fn main() {
    if let Err(error) = streamerz_floating::run(asset) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
