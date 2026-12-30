//! Only the extension can dial Streamerz. Give it a chance to reconnect first. A waiting
//! message skips the grace period, but shares the same attempt with the rest of the live.

use super::{set_up, Bridge, Engine, EXTENSION_ID};
use crate::browsers::Browser;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A browser that keeps closing is started once in this long, however often its link comes and goes.
const AGAIN: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Grace,
    Starting,
    Warned,
}

#[derive(Default)]
pub(super) struct Recovery {
    phase: Cell<Phase>,
    task: RefCell<Option<tokio::task::AbortHandle>>,
    /// When a browser was last started, which outlives the outage it was started for.
    woke: Cell<Option<Instant>>,
}

impl Recovery {
    /// Takes the one start allowed for now.
    fn may_start(&self) -> bool {
        let free = self.woke.get().is_none_or(|at| at.elapsed() >= AGAIN);
        if free {
            self.woke.set(Some(Instant::now()));
        }
        free
    }
}

impl Bridge {
    pub(crate) fn stop_recovery(&self) {
        self.trust_page();
        if let Some(task) = self.recovery.task.borrow_mut().take() {
            task.abort();
        }
        if self.recovery.phase.replace(Phase::Idle) == Phase::Warned {
            crate::host::changed();
        }
    }

    pub(crate) fn sending_warning(&self) -> Option<&'static str> {
        (self.recovery.phase.get() == Phase::Warned && !self.is_connected())
            .then(|| crate::i18n::tr("accounts.tiktok_sending.away"))
            .or_else(|| self.page_warning())
    }
}

fn needed(e: &Engine) -> bool {
    !e.tiktok_bridge.is_connected()
        && e.uses("tiktok")
        && set_up(&e.config())
        && (e.chat_connected("tiktok") || e.tiktok_recovering())
}

pub(crate) fn recover(e: &Rc<Engine>, waiting: bool) {
    let b = &e.tiktok_bridge;
    match b.recovery.phase.get() {
        Phase::Idle => {}
        Phase::Grace if waiting => b.stop_recovery(),
        _ => return,
    }
    if !needed(e) {
        return;
    }
    b.recovery
        .phase
        .set(if waiting { Phase::Starting } else { Phase::Grace });
    let engine = e.clone();
    let task = tokio::task::spawn_local(async move {
        let e = &engine;
        let b = &e.tiktok_bridge;
        if !waiting {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        if needed(e) && b.refused().is_empty() {
            b.recovery.phase.set(Phase::Starting);
            // Off: only the extension's own retries, then the warning.
            if !e.config().tiktok.browser_reopen_off && b.recovery.may_start() && !cfg!(test) && !e.dev() {
                wake(e).await;
            }
            // Allow a sleeping worker's half-minute alarm to fire.
            if !e.dev() || cfg!(test) {
                tokio::time::sleep(Duration::from_millis(if cfg!(test) { 50 } else { 35000 })).await;
            }
        }
        b.recovery.task.borrow_mut().take();
        if !needed(e) {
            b.stop_recovery();
            return;
        }
        b.recovery.phase.set(Phase::Warned);
        let refused = b.refused();
        let why = if refused.is_empty() {
            crate::i18n::tr("accounts.tiktok_sending.reopen")
        } else {
            &refused
        };
        crate::warn(format!("TikTok: {why}"));
        if !cfg!(test) && !e.dev() {
            crate::notify::send(crate::notify::Kind::Login, "Streamerz", why);
        }
        crate::host::changed();
    });
    *b.recovery.task.borrow_mut() = Some(task.abort_handle());
}

// Never guess between accounts or start a disabled copy. Older setups have no saved browser
// name, so use the one enabled installation when it is unambiguous.
fn background_command(
    browsers: Vec<Browser>,
    picked: &str,
    folder: &std::path::Path,
) -> Option<(&'static str, std::process::Command)> {
    let mut found: Option<(&Browser, Option<String>)> = None;
    for b in browsers.iter().filter(|b| picked.is_empty() || b.name == picked) {
        for copy in b.extension_installs(EXTENSION_ID, folder) {
            if copy.state != "enabled" || copy.expected_folder == Some(false) {
                continue;
            }
            let profile = (b.data.file_name() != Some(copy.profile.as_ref())).then_some(copy.profile);
            // Firefox headless takes over the profile, even for the next ordinary launch.
            if b.is_firefox_based() || found.as_ref().is_some_and(|(at, p)| at.name != b.name || *p != profile) {
                return None;
            }
            found = Some((b, profile));
        }
    }
    let (b, profile) = found?;
    Some((b.name, b.profile_command("--no-startup-window", profile.as_deref())))
}

async fn wake(e: &Engine) {
    let picked = e.config().tiktok.bridge_browser.clone();
    let folder = super::folder();
    let scan = tokio::task::spawn_blocking(move || background_command(crate::browsers::installed(), &picked, &folder));
    let Ok(Ok(Some((name, command)))) = tokio::time::timeout(Duration::from_secs(5), scan).await else {
        crate::debug("TikTok: no single enabled browser profile could start in the background".into());
        return;
    };
    if !needed(e) || !e.tiktok_bridge.refused().is_empty() {
        return;
    }
    let quiet = std::process::Stdio::null;
    let started = tokio::process::Command::from(command)
        .stdin(quiet())
        .stdout(quiet())
        .stderr(quiet())
        .spawn();
    match started {
        Ok(_) => crate::say(format!("TikTok: asked {name} to start in the background for chat")),
        Err(err) => crate::warn(format!("TikTok: couldn't start {name} in the background ({err})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browsers::BrowserEngine;
    use crate::tiktok::TikTokHandle;
    use crate::tiktok_bridge::CHROME_STORE_ID;

    #[test]
    fn only_the_enabled_profile_is_started_without_a_window() {
        let dir = std::env::temp_dir().join(format!("streamerz-wake-{}", std::process::id()));
        let browser = |name, engine| Browser {
            name,
            engine,
            exe: "/browser".into(),
            data: dir.join(name),
            extensions_page: "",
        };
        let brave = browser("Brave", BrowserEngine::Chromium);
        let firefox = browser("Firefox", BrowserEngine::Firefox);
        let save = |b: &Browser, profile: &str, enabled: bool| {
            let path = b.data.join(profile);
            std::fs::create_dir_all(&path).unwrap();
            let settings = serde_json::json!({"extensions":{"settings":{CHROME_STORE_ID:{"state":u8::from(enabled)}}}});
            std::fs::write(path.join("Preferences"), settings.to_string()).unwrap();
        };
        save(&brave, "Default", false);
        let wake = |picked| background_command(vec![brave.clone(), firefox.clone()], picked, &dir);
        assert!(wake("").is_none());
        save(&brave, "Profile 2", true);
        let (name, command) = wake("").unwrap();
        assert_eq!(name, "Brave");
        let args: Vec<_> = command.get_args().map(|s| s.to_string_lossy()).collect();
        assert_eq!(args[1..], ["--profile-directory=Profile 2", "--no-startup-window"]);
        save(&firefox, "profile", true);
        std::fs::write(
            firefox.data.join("profile/extensions.json"),
            serde_json::json!({"addons":[{"id":crate::tiktok_bridge::FIREFOX_GECKO_ID,"active":true}]}).to_string(),
        )
        .unwrap();
        assert!(wake("").is_none());
        assert!(wake("Firefox").is_none());
        assert!(wake("Brave").is_some());
        save(&brave, "Default", true);
        assert!(wake("Brave").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn one_attempt_and_one_warning_until_the_browser_returns() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = super::super::tests::paired();
            let b = &e.tiktok_bridge;
            recover(&e, false);
            assert!(b.recovery.task.borrow().is_none());
            e.set_tiktok(TikTokHandle::test_live("42"));
            recover(&e, false);
            assert!(b.recovery.phase.get() == Phase::Grace);
            recover(&e, true);
            let task = b.recovery.task.borrow().as_ref().unwrap().id();
            recover(&e, true);
            assert_eq!(task, b.recovery.task.borrow().as_ref().unwrap().id());
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(b.sending_warning().is_some());
            recover(&e, true);
            assert!(b.recovery.task.borrow().is_none());
            let mut back = super::super::tests::extension(&e, None).await;
            assert!(super::super::tests::asked(&mut back).await.is_some());
            assert!(b.sending_warning().is_none());
            drop(back);
            tokio::time::sleep(Duration::from_millis(30)).await;
            assert!(b.recovery.phase.get() == Phase::Grace);
            // The link came and went: the browser isn't started again so soon, only the warning is back.
            let woke = b.recovery.woke.get();
            assert!(woke.is_some());
            recover(&e, true);
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(b.sending_warning().is_some());
            assert_eq!(b.recovery.woke.get(), woke);
            b.recovery.woke.set(Instant::now().checked_sub(AGAIN));
            assert!(b.recovery.may_start() && !b.recovery.may_start());
            b.stop_recovery();
            assert!(b.recovery.task.borrow().is_none());
            // Switched off: the browser is left alone, and the warning still comes.
            e.change(|c| c.tiktok.browser_reopen_off = true);
            b.recovery.woke.set(None);
            recover(&e, true);
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(b.sending_warning().is_some() && b.recovery.woke.get().is_none());
            b.stop_recovery();
            e.change(|c| c.tiktok.bridge_token.clear());
            recover(&e, true);
            assert!(b.recovery.task.borrow().is_none());
        });
    }
}
