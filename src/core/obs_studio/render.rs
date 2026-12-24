//! Local video and HTML layers on the private preview pipe. One muted browser, one
//! bounded screencast per visible source. Static pages wait for a repaint; the last picture is
//! kept, so a window that lost its copy gets it back at once.
//!
//! A layer lives while the Stream page shows it: a scene change, a resize or another layer's change
//! leaves it alone, so a page keeps what it shows (a counter, a queue of alerts).
use super::*;
use crate::{overlay_preview as preview, overlay_shot as shot};
use std::path::Path;
use tokio::sync::{mpsc, oneshot, Mutex};

struct Layer {
    frames: Rc<Mutex<mpsc::Receiver<String>>>,
    input: mpsc::UnboundedSender<preview::Command>,
    _stop: oneshot::Sender<()>,
    started: bool,
    /// The source size the page was opened at, and the longest side its pictures may have.
    size: (u32, u32),
    edge: u32,
    last: Rc<RefCell<Option<String>>>,
}

thread_local! {
    /// Kept while the Stream page shows, so a scene change or a resize opens no new browser.
    static BROWSER: RefCell<Option<Rc<shot::Browser>>> = RefCell::default();
    static LAYERS: RefCell<HashMap<String, Option<Layer>>> = RefCell::default();
    static EPOCH: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn clear() {
    EPOCH.set(EPOCH.get().wrapping_add(1));
    LAYERS.with_borrow_mut(HashMap::clear);
}

/// Closes the layers whose sources are no longer on the stage; the rest keep running.
pub(super) fn retain(names: &[&str]) {
    LAYERS.with_borrow_mut(|m| m.retain(|name, _| names.contains(&name.as_str())));
}

/// Closes one layer, opened again with its new settings when next asked for.
pub(super) fn forget(name: &str) {
    LAYERS.with_borrow_mut(|m| {
        m.remove(name);
    });
}

/// The Stream page is gone: its layers and the browser drawing them close.
pub(super) fn close() {
    clear();
    BROWSER.take();
}

pub(super) fn command(name: &str, op: Option<&str>) {
    let cmd = match op {
        Some("play") => preview::Command::Media("play"),
        Some("restart") => preview::Command::Media("restart"),
        Some("stop") => preview::Command::Media("stop"),
        Some("pause") => preview::Command::Media("pause"),
        None => preview::Command::Reload,
        _ => return,
    };
    LAYERS.with_borrow(|layers| {
        if let Some(Some(layer)) = layers.get(name) {
            let _ = layer.input.send(cmd);
        }
    });
}

fn local_file(value: &Value, extensions: &[&str]) -> Option<String> {
    let path = Path::new(value.as_str()?);
    (path.is_absolute()
        && extensions.contains(&path.extension()?.to_str()?.to_ascii_lowercase().as_str())
        && path.is_file())
    .then(|| crate::browsers::file_url(path))
}

/// Keep appearance overrides on a local preview. Never forward the complete OBS query,
/// which can include credentials, a preview flag, or parameters that trigger side effects.
pub(super) fn safe_choice(value: &str) -> bool {
    (1..=48).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn stage_url(mut local: String, source: &str) -> String {
    local.push_str("?stage=1");
    let Some((_, query)) = source.split('#').next().unwrap_or_default().split_once('?') else {
        return local;
    };
    for key in ["style", "plate"] {
        let Some(value) = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(k, v)| (k == key).then_some(v))
        else {
            continue;
        };
        if safe_choice(value) {
            local.push('&');
            local.push_str(key);
            local.push('=');
            local.push_str(value);
        }
    }
    local
}

fn target(config: &crate::Config, kind: &str, s: &Value) -> Option<(String, Option<bool>)> {
    match kind {
        "ffmpeg_source" if s["is_local_file"] != false => {
            let url = local_file(&s["local_file"], &["mp4", "webm", "m4v", "ogv", "mov"])?;
            Some((url, Some(s["looping"] == true)))
        }
        "browser_source" if s["is_local_file"] == true => Some((local_file(&s["local_file"], &["html", "htm"])?, None)),
        "browser_source" => {
            let url = s["url"].as_str()?;
            if let Some(group) = super::super::obs_layout::overlay_of(url, &super::super::obs_layout::Ours::of(config))
            {
                // Use our own server and the installed page, even for a marked remote address.
                let path = url.split(['?', '#']).next()?.split_once("/overlays/")?.1;
                let file = crate::commands::url_decode(path.split_once('/').map_or("", |(_, f)| f));
                let (_, file) = crate::overlays::list(config)
                    .into_iter()
                    .find(|(g, f)| g == &group && (file.is_empty() || *f == file))?;
                if !config.http.auto_start {
                    return None;
                }
                return Some((stage_url(crate::overlays::url(config, &group, &file), url), None));
            }
            (config.window.studio_view.web_pages && (url.starts_with("https://") || url.starts_with("http://")))
                .then(|| (url.to_owned(), None))
        }
        _ => None,
    }
}

fn open(engine: &Engine, data: &Value, size: (u32, u32), edge: u32) -> Option<Layer> {
    let (width, height) = size;
    if width.max(height) > 4096 || width * height > 8_294_400 {
        return None;
    }
    let (url, video) = target(&engine.config(), data["inputKind"].as_str()?, &data["inputSettings"])?;
    let browser = BROWSER.with_borrow_mut(|kept| {
        if let Some(browser) = kept {
            return Some(browser.clone());
        }
        let browser = Rc::new(shot::launch(640, 360, true).ok()?);
        *kept = Some(browser.clone());
        Some(browser)
    })?;
    let (send, frames) = mpsc::channel(1);
    let (input, commands) = mpsc::unbounded_channel();
    let (stop, stopped) = oneshot::channel();
    let ask = preview::Ask {
        width,
        height,
        url,
        background: if video.is_some() { "#000000" } else { "transparent" }.into(),
    };
    let stage = preview::Stage {
        browser,
        frames: send,
        video,
        edge,
        gap: every(if video.is_some() { 30 } else { 15 }),
    };
    tokio::task::spawn_local(async move {
        if let Err(error) = preview::run(ask, stopped, commands, Some(stage)).await {
            crate::warn(format!("Stream preview: {error}"));
            // The browser may be gone: the next layer starts a new one.
            BROWSER.take();
        }
    });
    Some(Layer {
        frames: Rc::new(Mutex::new(frames)),
        input,
        _stop: stop,
        started: false,
        size,
        edge,
        last: Rc::default(),
    })
}

/// Whether an open layer can't serve this request: another source size, or drawn much larger now.
fn outgrown(layer: &Layer, size: (u32, u32), edge: u32) -> bool {
    layer.size != size || edge > layer.edge + layer.edge / 4
}

/// The next picture of one layer. `have`: the window still shows one, so only a new picture is
/// worth sending; without one it gets the last picture at once.
pub(super) async fn picture(
    engine: &Engine,
    conn: &str,
    name: &str,
    size: (u32, u32),
    edge: u32,
    have: bool,
) -> Option<Value> {
    let epoch = EPOCH.get();
    let skipped = || Some(json!({"skipped":true}));
    LAYERS.with_borrow_mut(|m| {
        if m.get(name)
            .is_some_and(|l| l.as_ref().is_some_and(|l| outgrown(l, size, edge)))
        {
            m.remove(name);
        }
    });
    if !LAYERS.with_borrow(|m| m.contains_key(name)) {
        if LAYERS.with_borrow(|m| m.len() >= 12 || m.values().flatten().count() >= 6)
            || !connections(engine).iter().any(|c| c.local && c.id == conn)
        {
            return None;
        }
        let port = connected(engine, conn).ok()?;
        let data = window_read(ask(port.as_ref(), conn, "GetInputSettings", json!({"inputName":name}))).await?;
        if epoch != EPOCH.get() || !active() {
            return skipped();
        }
        LAYERS.with_borrow_mut(|m| {
            m.entry(name.to_owned())
                .or_insert_with(|| data.ok().and_then(|v| open(engine, &v, size, edge)));
        });
    }
    let (frames, started, last) = LAYERS.with_borrow(|m| {
        let layer = m.get(name)?.as_ref()?;
        Some((layer.frames.clone(), layer.started, layer.last.clone()))
    })?;
    let answer = |data: String| Some(json!({"image":data,"source":name,"rendered":true}));
    if !have {
        if let Some(data) = last.borrow().clone() {
            return answer(data);
        }
    }
    let mut rx = frames.lock().await;
    let image = if started {
        rx.recv().await
    } else {
        tokio::time::timeout(Duration::from_secs(6), rx.recv())
            .await
            .ok()
            .flatten()
    };
    // Closed or opened again meanwhile: this answer belongs to no layer.
    let same = LAYERS.with_borrow(|m| {
        m.get(name)
            .and_then(Option::as_ref)
            .is_some_and(|l| Rc::ptr_eq(&l.frames, &frames))
    });
    if epoch != EPOCH.get() || !active() || !same {
        return skipped();
    }
    LAYERS.with_borrow_mut(|m| {
        if image.is_none() {
            m.insert(name.to_owned(), None);
        } else if let Some(Some(layer)) = m.get_mut(name) {
            layer.started = true;
        }
    });
    let data = image?;
    last.replace(Some(data.clone()));
    answer(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_reopens_only_for_another_size_or_a_much_larger_drawing() {
        let (input, _) = mpsc::unbounded_channel();
        let (stop, _) = oneshot::channel();
        let layer = Layer {
            frames: Rc::new(Mutex::new(mpsc::channel(1).1)),
            input,
            _stop: stop,
            started: true,
            size: (1920, 1080),
            edge: 640,
            last: Rc::default(),
        };
        assert!(!outgrown(&layer, (1920, 1080), 640));
        assert!(!outgrown(&layer, (1920, 1080), 320));
        assert!(!outgrown(&layer, (1920, 1080), 800));
        assert!(outgrown(&layer, (1920, 1080), 960));
        assert!(outgrown(&layer, (1280, 720), 640));
    }

    #[test]
    fn local_stage_keeps_style_and_plate_without_forwarding_other_query_values() {
        let local = "http://127.0.0.1:7474/overlays/Studio/frame.html";
        for (query, suffix) in [
            (
                "?streamerz=opaque&style=Minecraft&plate=bottom&preview=1&stage=0",
                "&style=Minecraft&plate=bottom",
            ),
            ("?style=dark_blue-2&style=ignored#more", "&style=dark_blue-2"),
            ("?style=a%26b&plate=one/two", ""),
            ("#?style=Minecraft", ""),
        ] {
            let source = format!("https://example.test/overlays/Studio/frame.html{query}");
            assert_eq!(stage_url(local.into(), &source), format!("{local}?stage=1{suffix}"));
        }
    }

    #[test]
    fn external_pages_are_opt_in_and_media_needs_a_local_file() {
        let mut cfg: crate::Config = serde_json::from_value(json!({})).unwrap();
        let web = json!({"url":"https://example.test/widget"});
        assert!(target(&cfg, "browser_source", &web).is_none());
        cfg.window.studio_view.web_pages = true;
        assert!(target(&cfg, "browser_source", &web).is_some());
        assert!(target(&cfg, "browser_source", &json!({"url":"file:///etc/passwd"})).is_none());
        assert!(target(
            &cfg,
            "ffmpeg_source",
            &json!({"is_local_file":false,"local_file":"/a.mp4"})
        )
        .is_none());
        assert!(target(
            &cfg,
            "browser_source",
            &json!({"is_local_file":true,"local_file":"/etc/passwd"})
        )
        .is_none());
    }
}
