//! The Hotkey Press and Mouse Click triggers. Streamer.bot catches them with SharpHook (libuiohook)
//! and its triggers keep SharpHook's key code (`keyCode`) and modifier mask (`modifierMask`), so a
//! trigger here is the same. Listening starts only while an enabled action uses one of them, and asks
//! for the least access that works:
//! - Windows: RegisterHotKey with the keyboards' own events for what it misses (`presses`), and a low-level
//!   mouse hook while a Mouse Click trigger is used.
//! - Linux on X11: the X server itself (key grabs, XInput2's raw clicks). Nothing to set up.
//! - Linux on Wayland, keys: the desktop's Global Shortcuts portal over D-Bus (KDE and GNOME ask the
//!   user to allow each shortcut; on Hyprland, Streamerz binds them through Hyprland's socket while it
//!   runs). Without the portal, the keyboards themselves, once the user allows it (`devinput`).
//! - Linux on Wayland, clicks: the mice themselves (`devinput`), once the user allows it: Wayland gives
//!   no program the clicks made in other windows.

mod layout;
mod presses;
pub mod shortcut;

#[cfg(not(windows))]
pub use layout::Layout;
pub use layout::{by_code, by_name, offered};

use crate::engine::Engine;
use crate::model::Obj;
use serde_json::{json, Value};
use std::rc::Rc;
use std::sync::OnceLock;

pub const T_KEY_PRESS: u32 = 16001;
pub const T_MOUSE_CLICK: u32 = 16002;

/// SharpHook's modifier bits (left ones; right ones are these << 4).
pub const SHIFT: i64 = 1;
pub const CTRL: i64 = 2;
pub const META: i64 = 4;
pub const ALT: i64 = 8;

/// A key: SharpHook's code, its name, its X keysym name (the portal's and Hyprland's), the
/// Windows virtual key, and the Linux evdev code (a key's place on the keyboard, read from
/// the device where nothing else can give the key). `layout` says what this keyboard prints on it.
#[derive(Clone)]
pub struct Key {
    pub code: i64,
    pub name: String,
    pub keysym: String,
    pub vk: u16,
    pub evdev: u16,
}

pub fn keys() -> &'static [Key] {
    static K: OnceLock<Vec<Key>> = OnceLock::new();
    K.get_or_init(|| {
        let k = |code: i64, name: &str, keysym: &str, vk: u16, evdev: u16| Key {
            code,
            name: name.into(),
            keysym: keysym.into(),
            vk,
            evdev,
        };
        // evdev's codes for a to z, 0 to 9 and the keypad's 0 to 9.
        const LETTERS: [u16; 26] = [
            30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44,
        ];
        const DIGITS: [u16; 10] = [11, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        const KEYPAD: [u16; 10] = [82, 79, 80, 81, 75, 76, 77, 71, 72, 73];
        let mut v = Vec::new();
        for i in 0..26u8 {
            let c = (b'a' + i) as char;
            v.push(k(
                65 + i64::from(i),
                &c.to_ascii_uppercase().to_string(),
                &c.to_string(),
                0x41 + u16::from(i),
                LETTERS[usize::from(i)],
            ));
        }
        for i in 0..10u8 {
            let c = (b'0' + i) as char;
            v.push(k(
                48 + i64::from(i),
                &c.to_string(),
                &c.to_string(),
                0x30 + u16::from(i),
                DIGITS[usize::from(i)],
            ));
            let n = format!("KP_{i}");
            v.push(k(
                96 + i64::from(i),
                &format!("Num {i}"),
                &n,
                0x60 + u16::from(i),
                KEYPAD[usize::from(i)],
            ));
        }
        for i in 0..24u16 {
            let n = format!("F{}", i + 1);
            let code = if i < 12 {
                112 + i64::from(i)
            } else {
                -4096 + i64::from(i - 12)
            };
            // F1 to F10 are 59 to 68, F11 and F12 87 and 88, F13 to F24 183 to 194.
            let evdev = match i {
                0..10 => 59 + i,
                10 | 11 => 77 + i,
                _ => 171 + i,
            };
            v.push(k(code, &n, &n, 0x70 + i, evdev));
        }
        for (code, name, keysym, vk, evdev) in [
            (27, "Esc", "Escape", 0x1b, 1),
            (192, "`", "grave", 0xc0, 41),
            (45, "-", "minus", 0xbd, 12),
            (61, "=", "equal", 0xbb, 13),
            (8, "Backspace", "BackSpace", 0x08, 14),
            (9, "Tab", "Tab", 0x09, 15),
            (91, "[", "bracketleft", 0xdb, 26),
            (92, "]", "bracketright", 0xdd, 27),
            (93, "\\", "backslash", 0xdc, 43),
            (59, ";", "semicolon", 0xba, 39),
            (222, "'", "apostrophe", 0xde, 40),
            (10, "Enter", "Return", 0x0d, 28),
            (44, ",", "comma", 0xbc, 51),
            (46, ".", "period", 0xbe, 52),
            (47, "/", "slash", 0xbf, 53),
            (32, "Space", "space", 0x20, 57),
            (154, "Print Screen", "Print", 0x2c, 99),
            (145, "Scroll Lock", "Scroll_Lock", 0x91, 70),
            (19, "Pause", "Pause", 0x13, 119),
            (155, "Insert", "Insert", 0x2d, 110),
            (127, "Delete", "Delete", 0x2e, 111),
            (36, "Home", "Home", 0x24, 102),
            (35, "End", "End", 0x23, 107),
            (33, "Page Up", "Prior", 0x21, 104),
            (34, "Page Down", "Next", 0x22, 109),
            (38, "Up", "Up", 0x26, 103),
            (37, "Left", "Left", 0x25, 105),
            (39, "Right", "Right", 0x27, 106),
            (40, "Down", "Down", 0x28, 108),
            (111, "Num /", "KP_Divide", 0x6f, 98),
            (106, "Num *", "KP_Multiply", 0x6a, 55),
            (109, "Num -", "KP_Subtract", 0x6d, 74),
            (107, "Num +", "KP_Add", 0x6b, 78),
            (110, "Num .", "KP_Decimal", 0x6e, 83),
            (125, "Num Enter", "KP_Enter", 0x0d, 96),
            (525, "Menu", "Menu", 0x5d, 127),
            (-8158, "Play/Pause", "XF86AudioPlay", 0xb3, 164),
            (-8156, "Stop", "XF86AudioStop", 0xb2, 166),
            (-8176, "Previous", "XF86AudioPrev", 0xb1, 165),
            (-8167, "Next", "XF86AudioNext", 0xb0, 163),
            (-8160, "Mute", "XF86AudioMute", 0xad, 113),
            (-8144, "Volume Down", "XF86AudioLowerVolume", 0xae, 114),
            (-8146, "Volume Up", "XF86AudioRaiseVolume", 0xaf, 115),
            // Known by their place, without a keysym: on Linux the sign there is the key. The last two are the
            // Brazilian keyboard's own, which SharpHook has no code for.
            (153, "Key 102", "", 0xe2, 86),
            (3585, "Key 8", "", 0xdf, 0),
            (0x30c1, "Key C1", "", 0xc1, 89),
            (0x30c2, "Num C2", "", 0xc2, 121),
        ] {
            v.push(k(code, name, keysym, vk, evdev));
        }
        v
    })
}

/// The mask with right-hand modifiers counted as left ones.
pub fn norm(mask: i64) -> i64 {
    (mask | mask >> 4) & 15
}

const MODS: [(i64, &str, &str, &str); 4] = [
    (CTRL, "Ctrl", "CTRL", "CTRL"),
    (ALT, "Alt", "ALT", "ALT"),
    (SHIFT, "Shift", "SHIFT", "SHIFT"),
    (META, "Win", "LOGO", "SUPER"),
];

/// The form's check boxes for the modifiers: each one's key, name and bit.
const BOXES: [(&str, &str, i64); 4] = [
    ("ctrl", "Ctrl", CTRL),
    ("alt", "Alt", ALT),
    ("shift", "Shift", SHIFT),
    ("win", "Win", META),
];

/// The mask the check boxes ticked in `value` make.
pub fn mask_of(value: &Value) -> u64 {
    let ticked = BOXES.iter().filter(|(key, ..)| value[*key] == true);
    ticked.map(|(.., bit)| *bit as u64).sum()
}

/// How a Key Press trigger's form asks for its combination: the modifiers' check boxes over the list of
/// keys. Returns what is drawn and its value.
pub fn keys_field(code: i64, mask: i64) -> (Value, Value) {
    use crate::i18n::tr;
    let mut value = json!({"key": if code == 0 { String::new() } else { code.to_string() }});
    let mut parts: Vec<Value> = BOXES
        .iter()
        .map(|(key, name, bit)| {
            let on = norm(mask) & bit != 0;
            value[*key] = on.into();
            json!({"key": key, "label": name, "widget": {"kind": "bool"}, "value": on, "line": 0})
        })
        .collect();
    let list: Vec<Value> = offered(code)
        .iter()
        .map(|k| json!({"id": k.code.to_string(), "label": k.name}))
        .collect();
    parts.push(
        json!({"key": "key", "label": tr("field.key"), "widget": {"kind": "text"}, "value": value["key"],
        "choices": list, "strict": true, "allowEmpty": code == 0, "line": 1}),
    );
    (
        json!({"kind": "parts", "parts": parts, "shortcut":shortcut::trigger(code,mask)}),
        value,
    )
}

/// The part of a trigger's form that says how it is caught here, with the button that allows reading
/// the devices or takes it back.
pub fn access_field(mouse: bool) -> Value {
    use crate::i18n::tr;
    let (note, fix) = access_note(mouse);
    let mut field = json!({"widget": {"kind": "button"}, "note": note, "press": null, "tip": null});
    #[cfg(not(windows))]
    if let Some(fix) = fix {
        let allow = fix == Fix::Allow;
        field["widget"]["icon"] = if allow { "lock-open" } else { "lock" }.into();
        field["buttonLabel"] = tr(if allow { "btn.allow_access" } else { "btn.remove_access" }).into();
        field["busyLabel"] = tr("input.asking").into();
        field["tip"] = crate::i18n::trf("input.allow_tip", &[("file", &kind(mouse).file())]).into();
        field["press"] = json!({"wait": true, "request": {"request": "StreamerzInputAccess",
            "mouse": mouse, "allow": allow}});
    }
    #[cfg(windows)]
    let _ = fix;
    field["label"] = tr("field.access").into();
    field
}

#[cfg(not(windows))]
fn kind(mouse: bool) -> crate::devinput::Kind {
    if mouse {
        crate::devinput::Kind::Mice
    } else {
        crate::devinput::Kind::Keyboards
    }
}

/// `StreamerzInputAccess`, the form's button: asks for the password, then answers with the field as it
/// is now. The devices are read as soon as they can be (`devinput::run` hears of it).
#[cfg(not(windows))]
pub async fn change_access(req: &Value) -> Result<Value, String> {
    let (Some(mouse), Some(allow)) = (req["mouse"].as_bool(), req["allow"].as_bool()) else {
        return Err("mouse and allow are true or false".into());
    };
    tokio::task::spawn_blocking(move || crate::devinput::grant(kind(mouse), allow))
        .await
        .map_err(|e| e.to_string())??;
    let mut field = access_field(mouse);
    if !allow {
        field["note"] = crate::i18n::tr("input.removed").into();
    }
    Ok(json!({"field": field}))
}

/// "Ctrl+Shift+F14", as the form shows it.
pub fn label(code: i64, mask: i64) -> String {
    if code == 0 {
        return crate::i18n::tr("floating.off").to_owned();
    }
    let key = by_code(code).map_or_else(|| format!("key {code}"), |k| k.name);
    let mut parts: Vec<String> = MODS
        .iter()
        .filter(|m| norm(mask) & m.0 != 0)
        .map(|m| m.1.to_string())
        .collect();
    parts.push(key);
    parts.join("+")
}

/// The portal's id for a combination.
fn id(code: i64, mask: i64) -> String {
    format!("k{code}m{}", norm(mask))
}

#[cfg_attr(windows, allow(dead_code))] // the portal (Linux) uses it
fn parse_id(id: &str) -> Option<(i64, i64)> {
    let (k, m) = id.strip_prefix('k')?.split_once('m')?;
    Some((k.parse().ok()?, m.parse().ok()?))
}

/// The shortcut as the portal's `preferred_trigger` ("CTRL+SHIFT+F14").
#[cfg_attr(windows, allow(dead_code))] // the portal (Linux) uses it
fn portal_trigger(code: i64, mask: i64) -> Option<String> {
    let k = by_code(code)?;
    let mut parts: Vec<&str> = MODS.iter().filter(|m| norm(mask) & m.0 != 0).map(|m| m.2).collect();
    parts.push(&k.keysym);
    Some(parts.join("+"))
}

/// A mouse button's name, as the Mouse Click trigger's form shows it (0: any).
pub fn button_name(n: i64) -> &'static str {
    crate::i18n::tr(match n {
        1 => "input.button_left",
        2 => "input.button_right",
        3 => "input.button_middle",
        4 => "input.button_back",
        5 => "input.button_forward",
        _ => "input.button_any",
    })
}

/// What the Press the Keys dialog says about how the shortcut is caught here.
pub fn how_keys() -> &'static str {
    use crate::i18n::tr;
    if cfg!(windows) {
        return tr("dialogs.keys.windows");
    }
    #[cfg(not(windows))]
    {
        if crate::x11input::session() {
            return tr("dialogs.keys.x11");
        }
        if PORTAL.load(Ordering::Relaxed) == 2 {
            return tr("dialogs.keys.no_portal");
        }
        if hyprland_socket().is_some() {
            return tr("dialogs.keys.hyprland");
        }
    }
    tr("dialogs.keys.desktop")
}

/// The button under a trigger's access note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    Allow,
    Remove,
}

/// What a Key Press (`mouse` false) or Mouse Click trigger's form says about catching it here, and the
/// button that changes it, if any.
pub fn access_note(mouse: bool) -> (String, Option<Fix>) {
    use crate::i18n::tr;
    #[cfg(windows)]
    {
        (
            tr(if mouse {
                "input.windows_mouse"
            } else {
                "dialogs.keys.windows"
            })
            .into(),
            None,
        )
    }
    #[cfg(not(windows))]
    {
        use crate::devinput::{access, rule_installed, Access, Kind};
        if crate::x11input::session() {
            return (
                tr(if mouse { "input.x11_mouse" } else { "dialogs.keys.x11" }).into(),
                None,
            );
        }
        let kind = if mouse { Kind::Mice } else { Kind::Keyboards };
        let ours = rule_installed(kind);
        // Keys need the keyboards only without the portal (or to take back an earlier allow).
        if !mouse && PORTAL.load(Ordering::Relaxed) != 2 && !ours {
            return (how_keys().into(), None);
        }
        let place = if mouse && hyprland_socket().is_none() {
            format!(" {}", tr("input.no_position"))
        } else {
            String::new()
        };
        match (access(kind), ours) {
            (Access::Ready, true) => (
                format!(
                    "{}{place}",
                    tr(if mouse {
                        "input.mice_allowed"
                    } else {
                        "input.keys_allowed"
                    })
                ),
                Some(Fix::Remove),
            ),
            (Access::Ready, false) => (
                format!(
                    "{}{place}",
                    tr(if mouse { "input.mice_group" } else { "input.keys_group" })
                ),
                None,
            ),
            (Access::NoDevice, _) => (
                tr(if mouse { "input.no_mouse" } else { "input.no_keyboard" }).into(),
                ours.then_some(Fix::Remove),
            ),
            // Allowed but not yet in effect (the session isn't a local one, or udev hasn't caught up).
            (Access::Blocked, true) => (tr("input.pending").into(), Some(Fix::Remove)),
            (Access::Blocked, false) => (
                tr(if mouse { "input.mice_why" } else { "input.keys_why" }).into(),
                Some(Fix::Allow),
            ),
        }
    }
}

/// Whether Hyprland's config is Lua (hyprland.lua) rather than hyprland.conf.
pub fn hyprland_lua() -> bool {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .is_some_and(|c| c.join("hypr/hyprland.lua").exists())
}

/// Running listeners.
#[derive(Default)]
pub struct Live {
    recording: bool,
    combos: Vec<(i64, i64)>,
    mouse: bool,
    #[cfg(not(windows))]
    task: Option<crate::emote_events::Abort>,
    #[cfg(windows)]
    thread: Option<win::Listener>,
    /// Times the listener failed to start in a row.
    #[cfg(windows)]
    tries: u32,
}

/// Owned by one renderer pipe. Even a cancelled serve future puts the shortcuts back.
pub struct Recording(Rc<Engine>);

impl Recording {
    pub fn start(engine: &Rc<Engine>) -> Self {
        engine.hotkeys.borrow_mut().recording = true;
        engine.hotkeys_sync();
        Self(engine.clone())
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.0.hotkeys.borrow_mut().recording = false;
        self.0.hotkeys_sync();
    }
}

impl Engine {
    /// The combinations the enabled Hotkey Press triggers want, and whether a Mouse Click one is used.
    fn hotkeys_wanted(&self) -> (Vec<(i64, i64)>, bool) {
        let c = self.config();
        let mut combos: Vec<(i64, i64)> = c
            .actions
            .actions
            .iter()
            .filter(|a| a.enabled && !crate::groups::template_off(&c, &a.group))
            .flat_map(|a| a.triggers.iter())
            .filter(|t| t.get("type").and_then(Value::as_u64) == Some(u64::from(T_KEY_PRESS)))
            .filter(|t| t.get("enabled").and_then(Value::as_bool).unwrap_or(true))
            .filter_map(|t| {
                let n = |k: &str| t.get(k).and_then(Value::as_i64);
                Some((n("keyCode").filter(|c| *c != 0)?, norm(n("modifierMask").unwrap_or(0))))
            })
            .collect();
        for s in c
            .window
            .floating_windows
            .iter()
            .filter(|s| s.enabled && s.key_code != 0)
        {
            combos.push((s.key_code, norm(s.modifier_mask)));
        }
        combos.sort_unstable();
        combos.dedup();
        drop(c);
        (combos, self.uses_trigger(T_MOUSE_CLICK))
    }

    /// Start, change or stop listening to match the triggers (cheap when nothing changed).
    pub fn hotkeys_sync(self: &Rc<Self>) {
        let (combos, mouse) = if self.hotkeys.borrow().recording {
            (Vec::new(), self.uses_trigger(T_MOUSE_CLICK))
        } else {
            self.hotkeys_wanted()
        };
        let mut live = self.hotkeys.borrow_mut();
        if live.combos == combos && live.mouse == mouse {
            return;
        }
        #[cfg(windows)]
        if let Some(old) = live.thread.take() {
            if let Err(old) = old.stop() {
                live.thread = Some(old);
                crate::warn("Hotkeys: could not stop the previous listener".into());
                return;
            }
        }
        live.combos.clone_from(&combos);
        live.mouse = mouse;
        #[cfg(not(windows))]
        {
            live.task = None;
            if !combos.is_empty() || mouse {
                let h = tokio::task::spawn_local(linux(self.clone(), combos, mouse));
                live.task = Some(crate::emote_events::Abort(h));
            }
        }
        #[cfg(windows)]
        {
            if !combos.is_empty() || mouse {
                match win::start(self.clone(), combos, mouse) {
                    Ok(listener) => {
                        live.thread = Some(listener);
                        live.tries = 0;
                    }
                    Err(error) => {
                        if live.tries == 0 {
                            crate::error(format!("Hotkeys: could not start listening ({error}). Trying again."));
                        }
                        // Nothing listens, so the next look at the settings starts it too.
                        live.combos.clear();
                        live.mouse = false;
                        let wait = crate::http::reconnect_delay(&mut live.tries, 300);
                        let e = self.clone();
                        tokio::task::spawn_local(async move {
                            tokio::time::sleep(wait).await;
                            e.hotkeys_sync();
                        });
                    }
                }
            }
        }
    }

    /// A combination was pressed: the Hotkey Press triggers for it.
    pub fn fire_hotkey(self: &Rc<Self>, code: i64, mask: i64) {
        // A press already queued by the old listener must not run an action during capture.
        if self.hotkeys.borrow().recording {
            return;
        }
        let n = norm(mask);
        let targets: Vec<_> = self
            .config()
            .window
            .floating_windows
            .iter()
            .filter(|s| s.enabled && s.key_code != 0 && s.key_code == code && norm(s.modifier_mask) == n)
            .map(|s| s.id.clone())
            .collect();
        for id in targets {
            if let Err(error) =
                crate::core::floating::request(self, &serde_json::json!({"window":id,"op":"toggleLock"}))
            {
                crate::warn(error);
            }
        }
        let mut args = Obj::new();
        args.insert("key".into(), code.into());
        args.insert("modifier".into(), mask.into());
        args.insert("hasCtrl".into(), (n & CTRL != 0).into());
        args.insert("hasAlt".into(), (n & ALT != 0).into());
        args.insert("hasShift".into(), (n & SHIFT != 0).into());
        self.fire(T_KEY_PRESS, "Key Press", "Core/Inputs", "inputs", &args, |t| {
            let g = |k: &str| t.get(k).and_then(Value::as_i64).unwrap_or(0);
            g("keyCode") == code && norm(g("modifierMask")) == n
        });
        self.emit("Inputs", "InputKeyPress", || &args);
    }

    /// A mouse button was clicked (SharpHook's numbers: 1 left, 2 right, 3 middle, 4 back, 5 forward).
    /// A trigger's `button` (Streamerz's own; 0 or missing: any) picks one.
    pub fn fire_mouse(self: &Rc<Self>, button: i64, clicks: i64, x: i64, y: i64) {
        let mut args = Obj::new();
        args.insert("mouse.button".into(), button.into());
        args.insert("mouse.clicks".into(), clicks.into());
        args.insert("mouse.x".into(), x.into());
        args.insert("mouse.y".into(), y.into());
        self.fire(T_MOUSE_CLICK, "Mouse Click", "Core/Inputs", "inputs", &args, |t| {
            matches!(t.get("button").and_then(Value::as_i64), None | Some(0))
                || t.get("button").and_then(Value::as_i64) == Some(button)
        });
        self.emit("Inputs", "InputMouseClick", || &args);
    }
}

/// How Linux listens: see the module's notes.
#[cfg(not(windows))]
async fn linux(e: Rc<Engine>, combos: Vec<(i64, i64)>, mouse: bool) {
    if crate::x11input::session() {
        let (k, c) = (e.clone(), e.clone());
        let on_key = move |code, mask| k.fire_hotkey(code, mask);
        let on_click = move |b, n, x, y| c.fire_mouse(b, n, x, y);
        if let Err(err) = crate::x11input::run(&combos, mouse, on_key, on_click).await {
            crate::error(format!("Hotkeys: {err}"));
        }
        return;
    }
    let _mice =
        mouse.then(|| crate::emote_events::Abort(tokio::task::spawn_local(devices(e.clone(), true, Vec::new()))));
    let mut tries = 0;
    while !combos.is_empty() {
        let started = std::time::Instant::now();
        match portal_run(&e, &combos, tries == 0).await {
            // The portal (or the desktop) started again and forgot the shortcuts: given to it anew.
            Ok(()) => {}
            Err(Portal::Missing(why)) => {
                PORTAL.store(2, Ordering::Relaxed);
                use crate::devinput::{access, Access, Kind};
                if access(Kind::Keyboards) == Access::Ready {
                    crate::say(
                        "Hotkeys: no Global Shortcuts portal; reading the keyboards (allowed in the trigger)".into(),
                    );
                } else {
                    crate::error(format!(
                        "Hotkeys: this desktop has no Global Shortcuts portal ({why}). Open the Key Press trigger \
                         to let Streamerz read the keyboards instead."
                    ));
                }
                // Starts reading as soon as it's allowed.
                return devices(e.clone(), false, combos).await;
            }
            // Only the person can change that: asking again would only bother them.
            Err(Portal::Refused(err)) => {
                crate::error(format!("Hotkeys: {err}"));
                break;
            }
            Err(Portal::Failed(err)) if tries == 0 => crate::error(format!("Hotkeys: {err}. Trying again.")),
            Err(Portal::Failed(_)) => {}
        }
        if started.elapsed().as_secs() > 60 {
            tries = 0;
        }
        tokio::time::sleep(crate::http::reconnect_delay(&mut tries, 300)).await;
    }
    std::future::pending::<()>().await;
}

/// Mouse clicks and, with `combos`, key presses read from the devices (Wayland).
#[cfg(not(windows))]
async fn devices(e: Rc<Engine>, mouse: bool, combos: Vec<(i64, i64)>) {
    use crate::devinput::{access, Access, Ev, Kind};
    let keyboard = !combos.is_empty();
    if mouse {
        match access(Kind::Mice) {
            Access::Ready => crate::say("Mouse Click: reading the mice".into()),
            Access::NoDevice => crate::warn("Mouse Click: no mouse found; listening for one".into()),
            Access::Blocked => crate::warn(
                "Mouse Click: Streamerz isn't allowed to read the mice yet. Open the Mouse Click trigger to allow it."
                    .into(),
            ),
        }
    }
    // Clicks wait for the pointer's place (asked of Hyprland); one at a time, in order.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(i64, i64)>();
    let on: Rc<dyn Fn(Ev)> = Rc::new({
        let e = e.clone();
        move |ev| match ev {
            Ev::Click(b, n) => drop(tx.send((b, n))),
            Ev::Key(code, mods) => {
                // A form's key is the sign on it, so the layout says which one was pressed.
                let hit = |&&(c, m): &&(i64, i64)| norm(m) == mods && layout::evdev_is(c, code);
                if let Some(&(c, m)) = combos.iter().find(hit) {
                    e.fire_hotkey(c, m);
                }
            }
        }
    });
    let clicks = async {
        while let Some((b, n)) = rx.recv().await {
            let (x, y) = hyprland_cursor().await.unwrap_or((0, 0));
            e.fire_mouse(b, n, x, y);
        }
    };
    let read = crate::devinput::run(mouse, keyboard, on);
    tokio::select! {
        r = read => if let Err(err) = r { crate::error(format!("Input devices: {err}")) },
        () = clicks => {}
    }
}

/// The portal's state, for the trigger's form: 0 not tried, 1 there, 2 missing.
#[cfg(not(windows))]
pub static PORTAL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
#[cfg(not(windows))]
use std::sync::atomic::Ordering;

#[cfg(not(windows))]
enum Portal {
    Missing(String),
    /// The person or the desktop said no.
    Refused(String),
    Failed(String),
}

#[cfg(not(windows))]
impl From<String> for Portal {
    fn from(s: String) -> Self {
        Portal::Failed(s)
    }
}

#[cfg(not(windows))]
impl From<&str> for Portal {
    fn from(s: &str) -> Self {
        Portal::Failed(s.into())
    }
}

/// Hyprland's control socket, when this is Hyprland.
#[cfg(not(windows))]
fn hyprland_socket() -> Option<std::path::PathBuf> {
    let sig = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let run = std::env::var_os("XDG_RUNTIME_DIR")?;
    let p = std::path::PathBuf::from(run)
        .join("hypr")
        .join(sig)
        .join(".socket.sock");
    p.exists().then_some(p)
}

/// One request to Hyprland's socket, blocking (it answers at once); its reply.
#[cfg(not(windows))]
fn hyprland(cmd: &str) -> Option<String> {
    use std::io::{Read, Write};
    let mut s = std::os::unix::net::UnixStream::connect(hyprland_socket()?).ok()?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(2))).ok()?;
    s.write_all(cmd.as_bytes()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    Some(out)
}

/// Hyprland's word that it loaded its settings again, from the socket where it tells what happens.
#[cfg(not(windows))]
struct HyprlandReloads(Option<tokio::io::BufReader<tokio::net::UnixStream>>, Vec<u8>);

#[cfg(not(windows))]
impl HyprlandReloads {
    async fn listen() -> Self {
        let events = hyprland_socket().map(|control| control.with_file_name(".socket2.sock"));
        Self::from(events).await
    }

    async fn from(events: Option<std::path::PathBuf>) -> Self {
        let stream = match events {
            Some(path) => tokio::net::UnixStream::connect(path).await.ok(),
            None => None,
        };
        Self(stream.map(tokio::io::BufReader::new), Vec::new())
    }

    /// Waits for the next one; forever when there is no Hyprland, or no longer.
    async fn next(&mut self) {
        use tokio::io::AsyncBufReadExt;
        while let Some(events) = &mut self.0 {
            // What was read of a line stays when another event comes first.
            match events.read_until(b'\n', &mut self.1).await {
                Ok(n) if n > 0 => {
                    let line = std::mem::take(&mut self.1);
                    if line.starts_with(b"configreloaded>>") {
                        return;
                    }
                }
                _ => self.0 = None,
            }
        }
        std::future::pending().await
    }
}

/// Where the pointer is, from Hyprland (other Wayland desktops don't tell).
#[cfg(not(windows))]
async fn hyprland_cursor() -> Option<(i64, i64)> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::UnixStream::connect(hyprland_socket()?).await.ok()?;
    s.write_all(b"j/cursorpos").await.ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).await.ok()?;
    let v: Value = serde_json::from_str(&out).ok()?;
    Some((v.get("x")?.as_i64()?, v.get("y")?.as_i64()?))
}

/// A combination's modifiers as Hyprland's binds list shows them (SHIFT 1, CTRL 4, ALT 8, SUPER 64).
#[cfg_attr(windows, allow(dead_code))]
fn hyprland_modmask(mask: i64) -> i64 {
    let m = norm(mask);
    [(SHIFT, 1), (CTRL, 4), (ALT, 8), (META, 64)]
        .iter()
        .filter(|(b, _)| m & b != 0)
        .fold(0, |a, (_, h)| a | h)
}

/// The requests that add and remove Streamerz's bind for a combination on Hyprland's socket: Lua's
/// `eval` for a hyprland.lua config, else `keyword`. The bind doesn't take the key from other programs
/// (non-consuming), as Streamer.bot's hook doesn't.
#[cfg_attr(windows, allow(dead_code))]
fn hyprland_requests(code: i64, mask: i64, lua: bool) -> Option<(String, String)> {
    let k = by_code(code)?;
    let mods: Vec<&str> = MODS.iter().filter(|m| norm(mask) & m.0 != 0).map(|m| m.3).collect();
    let id = id(code, mask);
    let what = format!("Streamerz: {}", label(code, mask)).replace(['"', ','], "");
    Some(if lua {
        let mut keys = mods.clone();
        keys.push(&k.keysym);
        let keys = keys.join(" + ");
        (
            format!(
                "eval hl.bind(\"{keys}\", hl.dsp.global(\"streamerz:{id}\"), {{description = \"{what}\", non_consuming = true}})"
            ),
            format!("eval hl.unbind(\"{keys}\")"),
        )
    } else {
        let mods = mods.join(" ");
        (
            format!("keyword bindnd {mods}, {}, {what}, global, streamerz:{id}", k.keysym),
            format!("keyword unbind {mods}, {}", k.keysym),
        )
    })
}

/// Streamerz's binds on Hyprland (the requests that remove them), removed when listening stops or
/// Streamerz quits (`release`).
#[cfg(not(windows))]
struct HyprlandBinds(Vec<String>);

#[cfg(not(windows))]
static HYPRLAND_UNDO: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// On quit: take Streamerz's binds back from the desktop (the tasks that hold them aren't dropped).
pub fn release() {
    #[cfg(not(windows))]
    for r in HYPRLAND_UNDO
        .lock()
        .map(|mut u| std::mem::take(&mut *u))
        .unwrap_or_default()
    {
        let _ = hyprland(&r);
    }
}

#[cfg(not(windows))]
impl HyprlandBinds {
    /// Bind each combination Hyprland doesn't already bind to something else.
    fn add(combos: &[(i64, i64)]) -> Self {
        let lua = hyprland_lua();
        let list: Vec<Value> = hyprland("j/binds")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut undo = Vec::new();
        for &(code, mask) in combos {
            let (Some(k), Some((add, remove))) = (by_code(code), hyprland_requests(code, mask, lua)) else {
                continue;
            };
            let same: Vec<&Value> = list
                .iter()
                .filter(|b| {
                    b.get("modmask").and_then(Value::as_i64) == Some(hyprland_modmask(mask))
                        && b.get("key")
                            .and_then(Value::as_str)
                            .is_some_and(|x| x.eq_ignore_ascii_case(&k.keysym))
                        && b.get("submap").and_then(Value::as_str).unwrap_or("").is_empty()
                })
                .collect();
            let ours = |b: &&Value| {
                b.get("description")
                    .and_then(Value::as_str)
                    .is_some_and(|d| d.starts_with("Streamerz:"))
            };
            if same.iter().any(|b| !ours(b)) {
                crate::warn(format!(
                    "Hotkeys: Hyprland already binds {} to something else; change one of them",
                    label(code, mask)
                ));
                continue;
            }
            // One left by an earlier run that ended without removing it.
            if !same.is_empty() {
                let _ = hyprland(&remove);
            }
            match hyprland(&add) {
                Some(r) if r.trim() == "ok" => {
                    if let Ok(mut u) = HYPRLAND_UNDO.lock() {
                        u.push(remove.clone());
                    }
                    undo.push(remove);
                }
                r => crate::warn(format!(
                    "Hotkeys: Hyprland didn't take {} ({})",
                    label(code, mask),
                    r.unwrap_or_default().trim()
                )),
            }
        }
        Self(undo)
    }
}

#[cfg(not(windows))]
impl Drop for HyprlandBinds {
    fn drop(&mut self) {
        if let Ok(mut u) = HYPRLAND_UNDO.lock() {
            u.retain(|r| !self.0.contains(r));
        }
        for r in &self.0 {
            let _ = hyprland(r);
        }
    }
}

/// Bind the combinations through the Global Shortcuts portal, then fire them as they're pressed.
/// The session ends when this stops (the D-Bus connection closes). It returns when the portal is gone or
/// another took its place, which knows nothing of the shortcuts.
#[cfg(not(windows))]
async fn portal_run(e: &Rc<Engine>, combos: &[(i64, i64)], first: bool) -> Result<(), Portal> {
    use futures_util::StreamExt;
    use std::collections::HashMap;
    use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
    use zbus::{Connection, Proxy};
    const DEST: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    let err = |x: zbus::Error| x.to_string();

    let c = Connection::session().await.map_err(err)?;
    // The portal wants an app id; an app outside Flatpak names itself (portal 1.19+), and the name
    // must be a desktop file: a hidden one (not in the menus) is written when missing.
    // In Flatpak, the portal knows the app by its sandbox: nothing to register.
    let entry = if crate::sandbox::flatpak() {
        None
    } else {
        Some(desktop_file().map_err(|x| format!("can't write streamerz.desktop ({x})"))?)
    };
    if let (Some(entry), Ok(r)) = (
        &entry,
        Proxy::new(&c, DEST, PATH, "org.freedesktop.host.portal.Registry").await,
    ) {
        if let Err(x) = r
            .call_method("Register", &("streamerz", HashMap::<&str, Value>::new()))
            .await
        {
            crate::warn(format!(
                "Hotkeys: the portal didn't take the app id ({x}); {}",
                entry.display()
            ));
        }
    }
    let gs = Proxy::new(&c, DEST, PATH, "org.freedesktop.portal.GlobalShortcuts")
        .await
        .map_err(err)?;
    let sender = c
        .unique_name()
        .map(|n| n.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    // A portal call answers on a Request object, listened to before the call.
    let request = |token: &'static str| {
        let (c, sender) = (c.clone(), sender.clone());
        async move {
            let path = format!("{PATH}/request/{sender}/{token}");
            let p = Proxy::new(&c, DEST, path, "org.freedesktop.portal.Request")
                .await
                .map_err(err)?;
            p.receive_signal("Response").await.map_err(err)
        }
    };
    let answer = |m: Option<zbus::Message>| -> Result<HashMap<String, OwnedValue>, Portal> {
        let m = m.ok_or("the portal went away")?;
        let (code, results): (u32, HashMap<String, OwnedValue>) = m.body().deserialize().map_err(err)?;
        match code {
            0 => Ok(results),
            1 => Err(Portal::Refused("the shortcuts weren't allowed".into())),
            _ => Err(Portal::Refused("the desktop refused the shortcuts".into())),
        }
    };

    let mut r = request("szsession").await?;
    let opts = HashMap::from([
        ("handle_token", Value::from("szsession")),
        ("session_handle_token", Value::from("streamerz")),
    ]);
    gs.call_method("CreateSession", &(opts,))
        .await
        .map_err(|x| Portal::Missing(x.to_string()))?;
    PORTAL.store(1, Ordering::Relaxed);
    let got = answer(r.next().await)?;
    let mut owners = gs.receive_owner_changed().await.map_err(err)?;
    let session: String = got
        .get("session_handle")
        .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
        .ok_or("the portal gave no session")?;
    let session = OwnedObjectPath::try_from(session).map_err(|x| x.to_string())?;

    let shortcuts: Vec<(String, HashMap<&str, Value>)> = combos
        .iter()
        .map(|&(k, m)| {
            let mut o = HashMap::from([("description", Value::from(format!("Streamerz: {}", label(k, m))))]);
            if let Some(t) = portal_trigger(k, m) {
                o.insert("preferred_trigger", Value::from(t));
            }
            (id(k, m), o)
        })
        .collect();
    let mut r = request("szbind").await?;
    let mut activated = gs.receive_signal("Activated").await.map_err(err)?;
    let opts = HashMap::from([("handle_token", Value::from("szbind"))]);
    gs.call_method("BindShortcuts", &(ObjectPath::from(&session), shortcuts, "", opts))
        .await
        .map_err(err)?;
    let got = answer(r.next().await)?;
    let bound = got.get("shortcuts").map(|v| format!("{v:?}")).unwrap_or_default();
    // Hyprland's portal takes the shortcuts but doesn't bind keys to them: Streamerz does, while it runs.
    let mut binds = hyprland_socket().map(|_| HyprlandBinds::add(combos));
    let mut reloads = HyprlandReloads::listen().await;
    if first {
        crate::say(format!(
            "Hotkeys: {} shortcut(s) given to the desktop{}",
            combos.len(),
            if binds.is_some() {
                " (bound in Hyprland)"
            } else if bound.contains("trigger_description") {
                ""
            } else {
                " (bind them in the desktop's settings)"
            }
        ));
    }
    loop {
        let m = tokio::select! {
            m = activated.next() => match m {
                Some(m) => m,
                None => return Ok(()),
            },
            _ = owners.next() => return Ok(()),
            // Hyprland forgets what was bound while it ran each time its settings load (a theme does it).
            () = reloads.next() => {
                drop(binds.take());
                binds = Some(HyprlandBinds::add(combos));
                continue;
            }
        };
        let Ok((_, which, _, _)) = m
            .body()
            .deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
        else {
            continue;
        };
        if let Some((k, mask)) = parse_id(&which) {
            e.fire_hotkey(k, mask);
        }
    }
}

/// `~/.local/share/applications/streamerz.desktop`, the portal's app id: written (hidden from menus)
/// when missing or pointing at another streamerz.
#[cfg(not(windows))]
fn desktop_file() -> std::io::Result<std::path::PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))
        .ok_or(std::io::ErrorKind::NotFound)?;
    let file = data.join("applications/streamerz.desktop");
    let body = format!(
        "[Desktop Entry]\nType=Application\nName=Streamerz\nExec={}\nNoDisplay=true\n",
        crate::update::launch_line().ok_or(std::io::ErrorKind::NotFound)?
    );
    if std::fs::read_to_string(&file).ok().as_deref() != Some(body.as_str()) {
        std::fs::create_dir_all(data.join("applications"))?;
        std::fs::write(&file, body)?;
    }
    Ok(file)
}

#[cfg(windows)]
mod win {
    use super::presses::{Event, Presses};
    use super::*;
    use std::sync::Mutex;
    use std::time::Instant;
    use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetDoubleClickTime, RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK,
        RID_INPUT, RIM_TYPEKEYBOARD,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetMessageW, PostThreadMessageW,
        SetWindowsHookExW, UnhookWindowsHookEx, HWND_MESSAGE, MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_HOTKEY, WM_INPUT,
        WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_XBUTTONDOWN,
    };

    enum Ev {
        /// Which one, and whether Windows told of it (else a keyboard did).
        Key(usize, bool),
        Mouse(i64, i64, i64),
    }

    static MOUSE: Mutex<Option<UnboundedSender<Ev>>> = Mutex::new(None);
    /// The last click (button, time) and its count, for double clicks.
    static LAST: Mutex<(i64, u32, i64)> = Mutex::new((0, 0, 0));

    unsafe extern "system" fn hook(code: i32, w: usize, l: isize) -> isize {
        if code >= 0 {
            let m = &*(l as *const MSLLHOOKSTRUCT);
            let button = match w as u32 {
                WM_LBUTTONDOWN => 1,
                WM_RBUTTONDOWN => 2,
                WM_MBUTTONDOWN => 3,
                WM_XBUTTONDOWN => 3 + i64::from((m.mouseData >> 16) as u16),
                _ => 0,
            };
            if button != 0 {
                let clicks = LAST.lock().map_or(1, |mut last| {
                    let n = if last.0 == button && m.time.wrapping_sub(last.1) <= GetDoubleClickTime() {
                        last.2 + 1
                    } else {
                        1
                    };
                    *last = (button, m.time, n);
                    n
                });
                if let Ok(s) = MOUSE.lock() {
                    if let Some(s) = s.as_ref() {
                        let _ = s.send(Ev::Mouse(
                            button,
                            clicks,
                            (i64::from(m.pt.x) << 32) | i64::from(m.pt.y as u32),
                        ));
                    }
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, w, l)
    }

    /// Asks for every keyboard's events, whatever program is in front.
    unsafe fn watch_keyboards(window: HWND) -> std::io::Result<()> {
        let keyboards = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 6,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: window,
        };
        if RegisterRawInputDevices(&keyboards, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    /// The key event a WM_INPUT carries.
    unsafe fn key_event(input: isize) -> Option<Event> {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        let read = GetRawInputData(input as HRAWINPUT, RID_INPUT, (&raw mut raw).cast(), &mut size, header);
        if read == u32::MAX || read == 0 || raw.header.dwType != RIM_TYPEKEYBOARD {
            return None;
        }
        let key = raw.data.keyboard;
        // 255 only pads another key's code.
        (key.VKey < 255).then_some(Event {
            vk: key.VKey,
            scan: key.MakeCode,
            up: key.Flags & 1 != 0,
            extended: key.Flags & 2 != 0,
        })
    }

    unsafe fn modifiers() -> i64 {
        [
            (VK_CONTROL, CTRL),
            (VK_MENU, ALT),
            (VK_SHIFT, SHIFT),
            (VK_LWIN, META),
            (VK_RWIN, META),
        ]
        .into_iter()
        .filter(|(key, _)| GetAsyncKeyState(i32::from(*key)) < 0)
        .fold(0, |mask, (_, bit)| mask | bit)
    }

    pub struct Listener {
        id: u32,
        worker: std::thread::JoinHandle<()>,
    }

    impl Listener {
        pub fn stop(self) -> Result<(), Self> {
            if !self.worker.is_finished() {
                // SAFETY: the worker has created its message queue, and the message takes no pointers.
                let posted = unsafe { PostThreadMessageW(self.id, WM_QUIT, 0, 0) };
                if posted == 0 && !self.worker.is_finished() {
                    return Err(self);
                }
            }
            // Windows releases the worker's shortcuts when it exits. Join before registering again.
            let _ = self.worker.join();
            Ok(())
        }
    }

    /// Hotkeys and mouse hooks need a Windows message loop of their own.
    pub fn start(e: Rc<Engine>, combos: Vec<(i64, i64)>, mouse: bool) -> std::io::Result<Listener> {
        let (tx, mut rx) = unbounded_channel::<Ev>();
        let (id_tx, id_rx) = std::sync::mpsc::channel();
        let list = combos.clone();
        let worker = std::thread::Builder::new()
            .name("shortcuts".into())
            .spawn(move || unsafe {
                // The hotkeys belong to a message-only window of this thread (not to the thread itself, which
                // Wine's server crashes on when input is injected); its WM_HOTKEY still comes through GetMessageW.
                let class: Vec<u16> = "STATIC".encode_utf16().chain([0]).collect();
                let window = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    GetModuleHandleW(std::ptr::null()),
                    std::ptr::null(),
                );
                if window.is_null() {
                    let _ = id_tx.send(Err(std::io::Error::last_os_error()));
                    return;
                }
                if id_tx.send(Ok(GetCurrentThreadId())).is_err() {
                    DestroyWindow(window);
                    return;
                }
                let mut presses = Presses::new(&list);
                let watched = !list.is_empty()
                    && watch_keyboards(window)
                        .inspect_err(|error| crate::warn(format!("Hotkeys: can't watch the keyboards ({error})")))
                        .is_ok();
                let mut asked = 0;
                for (i, &(k, m)) in list.iter().enumerate() {
                    let Some(key) = by_code(k) else { continue };
                    if key.vk == 0 {
                        crate::warn(format!("Hotkeys: this keyboard has no {}", key.name));
                        continue;
                    }
                    let vk = match presses.to_ask(i) {
                        Some(vk) => vk,
                        None if watched => continue,
                        None => key.vk,
                    };
                    let mut mods = MOD_NOREPEAT;
                    for (bit, flag) in [(CTRL, MOD_CONTROL), (ALT, MOD_ALT), (SHIFT, MOD_SHIFT), (META, MOD_WIN)] {
                        if norm(m) & bit != 0 {
                            mods |= flag;
                        }
                    }
                    if RegisterHotKey(window, i as i32 + 1, mods, u32::from(vk)) != 0 {
                        asked += 1;
                    } else {
                        let error = std::io::Error::last_os_error();
                        let what = label(k, m);
                        if watched {
                            crate::say(format!(
                            "Hotkeys: Windows or another program also uses {what}, so both will react to it ({error})"
                        ));
                        } else {
                            crate::warn(format!("Hotkeys: {what} is taken by another program ({error})"));
                        }
                    }
                }
                if !list.is_empty() {
                    let names: Vec<String> = list.iter().map(|(k, m)| label(*k, *m)).collect();
                    crate::debug(format!(
                        "Hotkeys: listening for {} ({asked} given by Windows, keyboards {})",
                        names.join(", "),
                        if watched { "watched" } else { "not watched" }
                    ));
                }
                let hooked = mouse.then(|| {
                    if let Ok(mut s) = MOUSE.lock() {
                        *s = Some(tx.clone());
                    }
                    SetWindowsHookExW(WH_MOUSE_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0)
                });
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    match msg.message {
                        WM_HOTKEY => {
                            let at = msg.wParam.saturating_sub(1);
                            if presses.told(at, Instant::now()) {
                                let _ = tx.send(Ev::Key(at, true));
                            }
                        }
                        WM_INPUT => {
                            let pressed = key_event(msg.lParam)
                                .and_then(|event| presses.event(event, modifiers(), Instant::now()));
                            if let Some(at) = pressed {
                                let _ = tx.send(Ev::Key(at, false));
                            }
                            // Windows frees the event there.
                            DefWindowProcW(msg.hwnd, msg.message, msg.wParam, msg.lParam);
                        }
                        _ => {}
                    }
                }
                if let Some(h) = hooked {
                    UnhookWindowsHookEx(h);
                    if let Ok(mut s) = MOUSE.lock() {
                        *s = None;
                    }
                }
                DestroyWindow(window);
            })?;
        let id = id_rx.recv().map_err(std::io::Error::other)??;
        tokio::task::spawn_local(async move {
            while let Some(ev) = rx.recv().await {
                match ev {
                    Ev::Key(i, told) => {
                        if let Some(&(k, m)) = combos.get(i) {
                            let how = if told { "from Windows" } else { "from the keyboard" };
                            crate::debug(format!("Hotkeys: {} pressed ({how})", label(k, m)));
                            e.fire_hotkey(k, m);
                        }
                    }
                    Ev::Mouse(b, n, xy) => e.fire_mouse(b, n, xy >> 32, i64::from(xy as i32)),
                }
            }
        });
        Ok(Listener { id, worker })
    }

    #[test]
    fn replacing_a_listener_waits_for_the_old_thread_to_finish() {
        use std::sync::mpsc::{channel, TryRecvError};
        use std::time::Duration;
        use windows_sys::Win32::UI::WindowsAndMessaging::{PeekMessageW, PM_NOREMOVE, WM_USER};

        let timeout = Duration::from_secs(5);
        let (ready, id) = channel();
        let (quitting, quit_seen) = channel();
        let (release, cleanup_can_finish) = channel();
        let (stopped, stop_returned) = channel();

        let worker = std::thread::spawn(move || {
            // SAFETY: the message is initialized, and both calls operate on this thread's queue.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, std::ptr::null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
                ready.send(GetCurrentThreadId()).unwrap();
                assert_eq!(GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0), 0);
            }
            quitting.send(()).unwrap();
            cleanup_can_finish.recv_timeout(timeout).unwrap();
        });
        let listener = Listener {
            id: id.recv_timeout(timeout).unwrap(),
            worker,
        };
        let stopper = std::thread::spawn(move || stopped.send(listener.stop().is_ok()).unwrap());
        quit_seen.recv_timeout(timeout).unwrap();
        assert_eq!(stop_returned.try_recv(), Err(TryRecvError::Empty));
        release.send(()).unwrap();
        assert!(stop_returned.recv_timeout(timeout).unwrap());
        stopper.join().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn losing_the_recorder_restores_the_current_shortcuts() {
        use crate::core::floating;
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let set = |code| {
                floating::request(
                    &e,
                    &json!({"op":"set","settings":{
                        "enabled":true, "locked":false, "keyCode":code, "modifierMask":3
                    }}),
                )
                .unwrap();
                e.hotkeys_sync();
            };
            set(76);
            assert_eq!(e.hotkeys.borrow().combos, [(76, 3)]);
            let pipe = Recording::start(&e);
            set(77);
            assert!(e.hotkeys.borrow().combos.is_empty());
            e.fire_hotkey(77, 3);
            let locked = || floating::request(&e, &json!({})).unwrap()["settings"]["locked"].clone();
            assert_eq!(locked(), false);
            drop(pipe);
            assert_eq!(e.hotkeys.borrow().combos, [(77, 3)]);
            e.fire_hotkey(77, 3);
            assert_eq!(locked(), true);
            set(0);
        });
    }

    #[test]
    fn every_modifier_has_its_check_box() {
        for mask in 0..16 {
            let (widget, value) = keys_field(65, mask);
            assert_eq!(mask_of(&value), mask as u64);
            assert_eq!(widget["parts"].as_array().map(Vec::len), Some(5));
        }
        // The right-hand keys count as the left ones.
        assert_eq!(mask_of(&keys_field(65, 32).1), 2);
    }

    #[cfg(not(windows))]
    #[test]
    fn hyprland_loading_its_settings_again_is_heard() {
        use tokio::io::AsyncWriteExt;
        let path = std::env::temp_dir().join(format!("streamerz-hypr-{}.sock", crate::engine::uuid()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let hyprland = tokio::net::UnixListener::bind(&path).unwrap();
            let mut reloads = HyprlandReloads::from(Some(path.clone())).await;
            let (mut says, _) = hyprland.accept().await.unwrap();
            let soon = std::time::Duration::from_millis(50);
            says.write_all(b"activewindow>>kitty,configreloaded>>\nconfigrel")
                .await
                .unwrap();
            assert!(tokio::time::timeout(soon, reloads.next()).await.is_err());
            // The rest of a line the wait was cut in is not lost.
            says.write_all(b"oaded>>\n").await.unwrap();
            assert!(tokio::time::timeout(soon * 20, reloads.next()).await.is_ok());
            // Hyprland gone: nothing more to hear, and no spinning.
            drop(says);
            assert!(tokio::time::timeout(soon, reloads.next()).await.is_err());
        });
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn keys_names_and_ids() {
        // Streamer.bot's docs: key 92 with modifier 11 is Ctrl+Alt+Shift+].
        assert_eq!(label(92, 11), "Ctrl+Alt+Shift+]");
        assert_eq!(label(-4095, CTRL | SHIFT << 4), "Ctrl+Shift+F14");
        assert_eq!(portal_trigger(65, CTRL | META).as_deref(), Some("CTRL+LOGO+a"));
        let (add, remove) = hyprland_requests(-4095, CTRL | SHIFT, false).unwrap();
        assert_eq!(
            add,
            "keyword bindnd CTRL SHIFT, F14, Streamerz: Ctrl+Shift+F14, global, streamerz:k-4095m3"
        );
        assert_eq!(remove, "keyword unbind CTRL SHIFT, F14");
        let (add, remove) = hyprland_requests(-4095, CTRL | SHIFT, true).unwrap();
        assert_eq!(
            add,
            "eval hl.bind(\"CTRL + SHIFT + F14\", hl.dsp.global(\"streamerz:k-4095m3\"), \
             {description = \"Streamerz: Ctrl+Shift+F14\", non_consuming = true})"
        );
        assert_eq!(remove, "eval hl.unbind(\"CTRL + SHIFT + F14\")");
        // A comma in the label would split Hyprland's legacy line.
        assert_eq!(hyprland_requests(44, CTRL, false).unwrap().0.split(", ").count(), 5);
        assert_eq!(hyprland_modmask(CTRL | SHIFT << 4), 5);
        assert_eq!(hyprland_modmask(ALT | META), 72);
        assert_eq!(parse_id(&id(-4095, 3)), Some((-4095, 3)));
        assert_eq!(by_code(112).map(|k| k.name).as_deref(), Some("F1"));
        assert_eq!(by_code(81).map(|k| k.vk), Some(0x51));
        // Codes are unique.
        let mut codes: Vec<i64> = keys().iter().map(|k| k.code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), keys().len());
        // So are the evdev codes, and the ones read from a keyboard match the names.
        let mut ev: Vec<u16> = keys().iter().map(|k| k.evdev).filter(|e| *e != 0).collect();
        let known = ev.len();
        ev.sort_unstable();
        ev.dedup();
        assert_eq!(ev.len(), known);
        let evdev = |name: &str| keys().iter().find(|k| k.name == name).map(|k| k.evdev);
        assert_eq!(
            (evdev("Q"), evdev("A"), evdev("Z"), evdev("M")),
            (Some(16), Some(30), Some(44), Some(50))
        );
        assert_eq!(
            (
                evdev("1"),
                evdev("0"),
                evdev("F10"),
                evdev("F11"),
                evdev("F13"),
                evdev("F24")
            ),
            (Some(2), Some(11), Some(68), Some(87), Some(183), Some(194))
        );
    }
}
