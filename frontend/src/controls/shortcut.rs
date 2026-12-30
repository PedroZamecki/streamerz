//! Record one press before app and dialog shortcuts. The platform supplies the
//! native key while focused. The core describes its name and existing form values.
use crate::i18n::tr;
use crate::theme::{CONTROL_HEIGHT, SPACE_SM};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    select::{SearchableVec, Select, SelectEvent, SelectState},
    Disableable, IndexPath, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};
use streamerz_live::shortcut::{record, recording, Recorder};

const MODS: [(&str, i64); 4] = [("Ctrl", 2), ("Alt", 8), ("Shift", 1), ("Win", 4)];

fn mask(m: Modifiers) -> i64 {
    i64::from(m.shift) | i64::from(m.control) << 1 | i64::from(m.platform) << 2 | i64::from(m.alt) << 3
}

fn label(mask: i64, key: &str) -> String {
    MODS.iter()
        .filter(|(_, bit)| mask & bit != 0)
        .map(|(name, _)| *name)
        .chain([key])
        .collect::<Vec<_>>()
        .join("+")
}

/// Windows 11 also opens its screen capture for Print Screen alone, unless that is turned off.
fn windows_takes(code: &Value, mask: i64, windows: bool) -> bool {
    windows && mask == 0 && *code == 154
}

/// Lasts until the recorded key is let go: its repeats would otherwise reach the form (Esc closing it)
/// or run the shortcut just saved.
struct Capture {
    done: bool,
    guard: Option<Recorder>,
    _listeners: [Subscription; 3],
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.guard.take();
        if !recording() {
            crate::send(json!({"request":"FrontendShortcutCapture","active":false}));
        }
    }
}

/// The key's place in the list and the modifiers.
fn saved(spec: &Value) -> (Option<usize>, i64) {
    let keys = spec["keys"].as_array();
    (
        keys.and_then(|keys| keys.iter().position(|k| k["code"] == spec["code"])),
        spec["mask"].as_i64().unwrap_or_default(),
    )
}

pub struct Changed;
impl EventEmitter<Changed> for Shortcut {}

type KeyList = SearchableVec<String>;

pub struct Shortcut {
    spec: Value,
    selected: Option<usize>,
    mask: i64,
    edited: bool,
    focus: FocusHandle,
    capture: Option<Capture>,
    manual: Option<(Entity<SelectState<KeyList>>, Subscription)>,
    unsupported: bool,
}

impl Shortcut {
    pub fn new(spec: &Value, cx: &mut Context<Self>) -> Self {
        let (selected, mask) = saved(spec);
        Self {
            selected,
            mask,
            spec: spec.clone(),
            focus: cx.focus_handle(),
            capture: None,
            manual: None,
            unsupported: false,
            edited: false,
        }
    }

    /// The core's newer value, without disturbing a recording or the open list.
    pub fn show(&mut self, spec: &Value, cx: &mut Context<Self>) {
        (self.selected, self.mask) = saved(spec);
        self.spec = spec.clone();
        self.edited = false;
        cx.notify();
    }

    fn keys(&self) -> &[Value] {
        self.spec["keys"].as_array().map_or(&[], Vec::as_slice)
    }

    pub fn value(&self, original: &Value, modifiers: bool) -> Value {
        if !self.edited {
            return original.clone();
        }
        if modifiers {
            return self.spec["masks"][self.mask as usize].clone();
        }
        if self.spec["values"].is_array() {
            return self
                .selected
                .map_or_else(|| self.spec["off"].clone(), |at| self.spec["values"][at].clone());
        }
        json!({"key":self.code().to_string(), "shift":self.mask & 1 != 0, "ctrl":self.mask & 2 != 0,
            "win":self.mask & 4 != 0, "alt":self.mask & 8 != 0})
    }

    fn code(&self) -> i64 {
        self.selected
            .and_then(|at| self.keys()[at]["code"].as_i64())
            .unwrap_or_default()
    }

    pub fn setting(&self) -> Value {
        json!({"keyCode":self.code(), "modifierMask":self.mask})
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        self.capture = None;
        cx.notify();
    }

    fn choose(&mut self, at: Option<usize>, mask: i64, cx: &mut Context<Self>) {
        self.unsupported = false;
        self.manual = None;
        self.selected = at;
        self.mask = mask;
        self.edited = true;
        cx.emit(Changed);
    }

    fn press(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) {
        let Some(capture) = &mut self.capture else { return };
        if capture.done {
            return;
        }
        match stroke.key.as_str() {
            "xkb:Escape" | "vk:27" | "escape" => {
                capture.done = true;
                return cx.notify();
            }
            // GPUI also synthesizes a keystroke for a lone modifier release.
            "control" | "alt" | "shift" | "platform" | "function" => return,
            _ => capture.done = true,
        }
        cx.notify();
        let at = self.find(&stroke.key);
        if at.is_some() && !stroke.modifiers.function {
            self.choose(at, mask(stroke.modifiers), cx);
        } else {
            self.unsupported = true;
        }
    }

    /// The pressed key's place in the list. On Windows ("vk:191/") the list may be from before the layout
    /// changed: the key is the same, and takes the name it has now.
    fn find(&mut self, native: &str) -> Option<usize> {
        let at = |same: &dyn Fn(&str) -> bool| self.keys().iter().position(|k| k["native"].as_str().is_some_and(same));
        if let Some(at) = at(&|n| n == native) {
            return Some(at);
        }
        let number = |native: &str| -> Option<(u16, String)> {
            let rest = native.strip_prefix("vk:")?;
            // The number has as many digits as it can: a sign is never one.
            let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            Some((rest[..end].parse().ok()?, rest[end..].to_uppercase()))
        };
        let (vk, sign) = number(native).filter(|(_, sign)| !sign.is_empty())?;
        let at = at(&|n| number(n).is_some_and(|(other, _)| other == vk))?;
        self.spec["keys"][at]["name"] = sign.as_str().into();
        self.spec["keys"][at]["native"] = native.into();
        if self.spec["values"][at].is_string() {
            self.spec["values"][at] = sign.into();
        }
        Some(at)
    }

    fn listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A finished one still waiting for its key to be let go makes room for the next.
        if self.capture.as_ref().is_some_and(|c| !c.done) {
            return self.finish(cx);
        }
        self.manual = None;
        self.unsupported = false;
        self.focus.focus(window, cx);
        let owner = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let Some(owner) = owner.upgrade() else { return };
            if owner.read(cx).focus.is_focused(window) {
                cx.stop_propagation();
                window.prevent_default();
                owner.update(cx, |this, cx| this.press(&event.keystroke, cx));
            }
        });
        let blur = cx.on_blur(&self.focus, window, |this, _, cx| this.finish(cx));
        let inactive = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.finish(cx);
            }
        });
        crate::send(json!({"request":"FrontendShortcutCapture","active":true}));
        self.capture = Some(Capture {
            done: false,
            guard: Some(record()),
            _listeners: [keys, blur, inactive],
        });
        cx.notify();
    }

    fn toggle_manual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish(cx);
        self.unsupported = false;
        if self.manual.take().is_some() {
            return;
        }
        let names: Vec<String> = self
            .keys()
            .iter()
            .map(|k| k["name"].as_str().unwrap_or_default().to_owned())
            .collect();
        let selected = self.selected.map(IndexPath::new);
        let list = cx.new(|cx| SelectState::new(SearchableVec::new(names), selected, window, cx).searchable(true));
        let sub = cx.subscribe_in(&list, window, |this, list, _: &SelectEvent<KeyList>, window, cx| {
            if let Some(name) = list.read(cx).selected_value() {
                let at = this.keys().iter().position(|k| k["name"] == *name);
                if at.is_some() {
                    this.finish(cx);
                    this.choose(at, this.mask, cx);
                    // The list leaves with the keyboard, and the dialog's buttons wouldn't answer.
                    this.focus.focus(window, cx);
                }
            }
        });
        self.manual = Some((list, sub));
    }
}

impl Render for Shortcut {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let listening = self.capture.as_ref().is_some_and(|c| !c.done);
        let title = if listening {
            let held = mask(window.modifiers());
            if held == 0 {
                tr("shortcut.press").to_owned()
            } else {
                label(held, tr("field.key"))
            }
        } else if let Some(at) = self.selected {
            label(self.mask, self.keys()[at]["name"].as_str().unwrap_or_default())
        } else if !self.edited && self.spec["code"] != 0 {
            tr("shortcut.unknown").to_owned()
        } else {
            tr("shortcut.record").to_owned()
        };
        let button = |id| Button::new(id).small().h(px(CONTROL_HEIGHT));
        let line = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .w_full()
            .child(
                super::body::filled(
                    button("record-shortcut")
                        .flex_1()
                        .min_w_0()
                        .when(listening, |b| b.primary()),
                    Some("keyboard"),
                    Some(title.clone()),
                    listening,
                    cx,
                )
                .accessibility_label(title)
                .tooltip(tr("shortcut.record"))
                .on_click(cx.listener(|this, _, window, cx| this.listen(window, cx))),
            )
            .child(
                super::body::with_body(button("pick-shortcut"), Some("list"), None, cx)
                    .tooltip(tr("shortcut.pick"))
                    .accessibility_label(tr("shortcut.pick"))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_manual(window, cx))),
            )
            .child(
                super::body::with_body(button("clear-shortcut").ghost(), Some("eraser"), None, cx)
                    .tooltip(tr("btn.clear"))
                    .accessibility_label(tr("btn.clear"))
                    .disabled(self.selected.is_none() && (self.edited || self.spec["code"] == 0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.finish(cx);
                        this.choose(None, 0, cx);
                    })),
            );
        let mut body = div()
            .id("shortcut")
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .w_full()
            .gap(px(SPACE_SM))
            .child(line)
            .when(self.capture.is_some(), |body| {
                body.on_mouse_down_out(cx.listener(|this, _, _, cx| this.finish(cx)))
                    .on_key_up(cx.listener(|this, _, _, cx| {
                        if this.capture.as_ref().is_some_and(|c| c.done) {
                            this.finish(cx);
                        }
                    }))
            })
            .when(listening, |body| {
                body.on_modifiers_changed(cx.listener(|_, _, _, cx| cx.notify()))
                    .child(super::notice::note(tr("shortcut.cancel"), cx))
            })
            .when(self.unsupported, |body| {
                body.child(super::notice::note(tr("shortcut.unsupported"), cx))
            })
            .when(
                self.selected
                    .is_some_and(|at| windows_takes(&self.keys()[at]["code"], self.mask, cfg!(windows))),
                |body| body.child(super::notice::note(tr("shortcut.print_screen"), cx)),
            );
        if let Some((list, _)) = &self.manual {
            let mut checks = div().flex().flex_wrap().gap(px(SPACE_SM));
            for (name, bit) in MODS {
                checks = checks.child(
                    Checkbox::new(("modifier", bit as usize))
                        .small()
                        .label(name)
                        .checked(self.mask & bit != 0)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.mask ^= bit;
                            if this.selected.is_some() {
                                this.edited = true;
                                cx.emit(Changed);
                            }
                            cx.notify();
                        })),
                );
            }
            body = body.child(checks).child(
                Select::new(list)
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .placeholder(tr("field.key"))
                    .search_placeholder(tr("lists.search")),
            );
        }
        body
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::Shortcut;
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use gpui_kit::{
        px, size, AppContext, Bounds, Keystroke, Modifiers, Point, TestAppContext, WindowBounds, WindowOptions,
    };
    use serde_json::json;
    use streamerz_live::shortcut::recording;

    fn stroke(key: &str, control: bool) -> Keystroke {
        Keystroke {
            key: key.into(),
            key_char: None,
            modifiers: Modifiers {
                control,
                ..Default::default()
            },
        }
    }

    #[test]
    fn only_print_screen_alone_on_windows_is_taken_by_windows() {
        assert!(super::windows_takes(&json!(154), 0, true));
        assert!(!super::windows_takes(&json!(154), 2, true));
        assert!(!super::windows_takes(&json!(154), 0, false));
        assert!(!super::windows_takes(&json!(75), 0, true));
    }

    #[gpui_kit::test]
    fn a_recording_lasts_until_its_key_is_let_go(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let spec = json!({"keys":[{"name":"K", "native":"xkb:k", "code":75}, {"name":"L", "native":"xkb:l", "code":76}],
            "code":76, "mask":0});
        let mut made = None;
        let window = cx.update(|cx| {
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: size(px(500.), px(400.)),
                })),
                ..Default::default()
            };
            let (window, _) = gpui_kit::open_window(options, cx, |_, cx| {
                let field = cx.new(|cx| Shortcut::new(&spec, cx));
                made = Some(field.clone());
                field
            })
            .expect("open test window");
            window
        });
        let field = made.unwrap();
        // (what was sent, still recording, the setting)
        let state = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            let sent = crate::SENT.with_borrow_mut(std::mem::take);
            let sent: Vec<bool> = sent.iter().filter_map(|m| m["active"].as_bool()).collect();
            (sent, recording(), field.read_with(cx, |f, _| f.setting()))
        };
        let was = json!({"keyCode":76, "modifierMask":0});
        let now = json!({"keyCode":75, "modifierMask":2});
        let press = |cx: &mut TestAppContext, key: &str, control| {
            field.update(cx, |f, cx| f.press(&stroke(key, control), cx));
        };
        let click = |cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click("record-shortcut", cx);
                window.render_frame(cx);
            })
            .unwrap();
        };
        let up = |cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.key_up("k", cx);
            })
            .unwrap();
        };
        state(cx);
        click(cx);
        assert_eq!(state(cx), (vec![true], true, was.clone()));
        // Esc keeps the value, and the grabs wait for its release.
        press(cx, "xkb:Escape", false);
        press(cx, "xkb:k", true);
        assert_eq!(state(cx), (vec![], true, was.clone()));
        up(cx);
        assert_eq!(state(cx), (vec![false], false, was.clone()));
        // A release that never comes doesn't cost the next click.
        click(cx);
        press(cx, "xkb:Escape", false);
        click(cx);
        assert_eq!(state(cx), (vec![true, true], true, was.clone()));
        press(cx, "xkb:Escape", false);
        up(cx);
        assert_eq!(state(cx), (vec![false], false, was.clone()));
        // A key outside the list saves nothing and says so.
        click(cx);
        press(cx, "xkb:udiaeresis", false);
        up(cx);
        assert_eq!(state(cx), (vec![true, false], false, was));
        assert!(field.read_with(cx, |f, _| f.unsupported));
        // The first key counts, not the ones pressed while it is held, and the core's answer doesn't end it.
        click(cx);
        press(cx, "xkb:k", true);
        press(cx, "xkb:l", false);
        let mut saved = spec.clone();
        (saved["code"], saved["mask"]) = (75.into(), 2.into());
        field.update(cx, |f, cx| f.show(&saved, cx));
        assert_eq!(state(cx), (vec![true], true, now.clone()));
        up(cx);
        assert_eq!(state(cx), (vec![false], false, now));
    }

    fn open(
        spec: &serde_json::Value,
        cx: &mut TestAppContext,
    ) -> (gpui_kit::AnyWindowHandle, gpui_kit::Entity<Shortcut>) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
            let mut made = None;
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: size(px(500.), px(400.)),
                })),
                ..Default::default()
            };
            let (window, _) = gpui_kit::open_window(options, cx, |_, cx| {
                let field = cx.new(|cx| Shortcut::new(spec, cx));
                made = Some(field.clone());
                field
            })
            .expect("open test window");
            (window, made.unwrap())
        })
    }

    #[gpui_kit::test]
    fn a_layout_changed_since_names_the_pressed_key(cx: &mut TestAppContext) {
        let spec = json!({"keys":[{"name":"/", "native":"vk:191/", "code":47}, {"name":"F13", "native":"vk:124", "code":-4096}],
            "values":["/", "F13"], "off":"", "masks":["0"], "code":0, "mask":0});
        let (_, field) = open(&spec, cx);
        field.update(cx, |f, _| {
            // Another key whose number starts the same, and one that isn't in the list.
            assert_eq!(
                (f.find("vk:19"), f.find("vk:19;"), f.find("xkb:slash")),
                (None, None, None)
            );
            assert_eq!(f.find("vk:124"), Some(1));
            assert_eq!(f.find("vk:191ç"), Some(0));
            assert_eq!(
                (&f.spec["keys"][0]["name"], &f.spec["values"][0]),
                (&json!("Ç"), &json!("Ç"))
            );
        });
    }

    #[gpui_kit::test]
    fn the_key_list_can_be_searched(cx: &mut TestAppContext) {
        let spec = json!({"keys":[{"name":"K", "native":"xkb:k", "code":75}, {"name":"Print Screen", "native":"xkb:Print", "code":154},
            {"name":"Ç", "native":"xkb:ccedilla", "code":4327}], "code":75, "mask":2});
        let (window, field) = open(&spec, cx);
        for (typed, code) in [("print", 154), ("ç", 4327)] {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                field.update(cx, |f, cx| f.toggle_manual(window, cx));
                window.render_frame(cx);
                let list = field.read(cx).manual.as_ref().unwrap().0.clone();
                list.update(cx, |list, cx| list.focus(window, cx));
                window.render_frame(cx);
                window.press("enter", cx);
                window.render_frame(cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.input(typed, cx);
                window.render_frame(cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.press("enter", cx);
            })
            .unwrap();
            cx.run_until_parked();
            let setting = field.read_with(cx, |f, _| f.setting());
            assert_eq!(setting, json!({"keyCode":code, "modifierMask":2}), "{typed}");
            let focused = cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                field.read(cx).focus.is_focused(window)
            });
            assert!(focused.unwrap(), "the keyboard went away with the list");
        }
    }
}
