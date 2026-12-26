//! Only an open web window gets a web process. Its only output is premultiplied pixels.
use super::*;
use tokio::process::{Child, ChildStdout};

pub(super) struct Page {
    child: Child,
    frames: tokio::io::Lines<BufReader<ChildStdout>>,
    sent: Value,
    until: Option<tokio::time::Instant>,
}

impl Page {
    pub(super) async fn open(e: &Engine, s: &Settings) -> Result<Option<Self>, Trouble> {
        if !s.web() {
            return Ok(None);
        }
        if !cfg!(target_os = "linux") {
            return Err(Trouble::Engine);
        }
        let mut command = tokio::process::Command::new("/usr/bin/python3");
        // No inherited account or service variables. WebKit has a fresh, ephemeral data manager.
        command.env_clear();
        for key in [
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "XDG_RUNTIME_DIR",
            "XAUTHORITY",
            "HOME",
            "LANG",
            "PATH",
            "PULSE_SERVER",
        ] {
            if let Some(v) = std::env::var_os(key) {
                command.env(key, v);
            }
        }
        let mut child = command
            .args(["-I", "-c", include_str!("web.py")])
            .env("GSETTINGS_BACKEND", "memory")
            .env("NO_AT_BRIDGE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| Trouble::Engine)?;
        let frames = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut page = Self {
            child,
            frames,
            sent: Value::Null,
            until: None,
        };
        page.configure(e, s).await?;
        Ok(Some(page))
    }

    pub(super) async fn configure(&mut self, e: &Engine, s: &Settings) -> Result<(), Trouble> {
        let url = if s.content == "overlay" {
            let c = e.config();
            let file = crate::overlays::first_page_of(&c, &s.overlay).ok_or(Trouble::Overlay)?;
            if !c.http.auto_start {
                return Err(Trouble::Overlay);
            }
            crate::overlays::url(&c, &s.overlay, &file)
        } else {
            s.url.clone()
        };
        let options = json!({"url":url,"width":s.width,"height":s.height.saturating_sub(if s.locked {0}else{34}).max(1),
            "zoom":s.zoom,"transparent":s.transparent,"muted":s.muted,"reloadSeconds":s.reload_seconds,
            "css":s.css,"script":s.script});
        if options != self.sent {
            write(self.child.stdin.as_mut().unwrap(), options.clone())
                .await
                .map_err(|_| Trouble::Page)?;
            self.sent = options;
            self.until = Some(tokio::time::Instant::now() + Duration::from_secs(20));
        }
        Ok(())
    }
}

pub(super) async fn next(web: &mut Option<Page>) -> Result<String, Trouble> {
    let page = web.as_mut().ok_or(Trouble::Page)?;
    let read = page.frames.next_line();
    let line = match page.until {
        Some(until) => tokio::time::timeout_at(until, read).await.map_err(|_| Trouble::Page)?,
        None => read.await,
    }
    .map_err(|_| Trouble::Page)?
    .ok_or(Trouble::Page)?;
    if line == "missing" {
        return Err(Trouble::Engine);
    }
    if !line.starts_with('@') || line.len() > 16 << 20 {
        return Err(Trouble::Page);
    }
    page.until = None;
    Ok(line)
}
