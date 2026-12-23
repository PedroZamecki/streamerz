//! Floating launcher and chat. The embedded workspace shares the conversation controls.
//! The core owns the transcript and agent.
mod approval;
mod composer;
mod launcher;
mod live;
mod messages;
mod models;
mod picker;
mod recipes;
mod resize;
mod sessions;
mod timeline;

use super::{
    body, dialog, form, health,
    layer::{self, OnTop},
    markdown, notice, rows, tip,
};
pub use launcher::AiLauncher;
use picker::{Menu, Picker};
use recipes::Editor;
use std::rc::Rc;

use crate::i18n::{tr, trf};
use crate::send;
use crate::theme::{
    CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, FONT_SECTION_TITLE, LINE_BODY, LINE_CAPTION, SPACE_MD, SPACE_SM, SPACE_XS,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    ActiveTheme, Disableable, Icon, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map(Vec::as_slice).unwrap_or_default()
}
fn icon(name: &str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg")).size(px(14.))
}
fn tool(id: impl Into<ElementId>, name: &str, label: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(icon(name))
        .tooltip(label)
        .accessibility_label(label)
}

pub struct AiDrawer {
    model: Value,
    answers: messages::Answers,
    composer: Entity<TextareaState>,
    generation: u64,
    /// The page it talks about: its domain and view, as the window has them.
    origin: Value,
    /// Embedded full-page workspace on AI & MCP -> Assistant instead of the popover.
    workspace: bool,
    host_size: std::cell::Cell<Size<Pixels>>,
    /// Request id prefix so drawer and workspace never collide.
    prefix: &'static str,
    /// A send waits for its answer: the button is busy until then.
    sending: bool,
    scroll: ScrollHandle,
    /// The next answer moves the chat to its end: the user sent something, or was already there.
    stick: bool,
    /// Groups of finished tool calls the user opened (the id of each group's first call).
    open_runs: std::collections::HashSet<String>,
    picker: Option<Picker>,
    editor: Option<Editor>,
    recipe: Option<String>,
    editing_recipe: Option<String>,
    review: Option<Value>,
    expanded: bool,
    seen: bool,
    reading: bool,
    dirty: bool,
    /// Moves the live line while a turn runs.
    beating: Option<Task<()>>,
    /// When the live line was last drawn.
    drawn: std::cell::Cell<u64>,
    /// The agent already asked which models it has.
    asked: String,
    _subscriptions: [Subscription; 3],
}

impl AiDrawer {
    /// A narrower chat can wrap an answer onto more lines. Keep its end in view
    /// across the reflow only if the reader was at the bottom before resizing.
    pub fn surface(chat: &Entity<Self>, size: Size<Pixels>, cx: &App) -> impl IntoElement {
        let drawer = chat.read(cx);
        if drawer.host_size.replace(size) != size && drawer.at_end(px(1.)) {
            drawer.scroll.scroll_to_bottom();
        }
        chat.clone().cached(StyleRefinement::default().size_full())
    }

    fn at_end(&self, tolerance: Pixels) -> bool {
        self.scroll.max_offset().y + self.scroll.offset().y <= tolerance
    }

    pub fn new(origin: Value, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(origin, false, "assistant", window, cx)
    }

    pub fn workspace(origin: Value, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(origin, true, "assistant-ws", window, cx)
    }

    fn build(
        origin: Value,
        workspace: bool,
        prefix: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 5)
                .submit_on_enter(true)
                .placeholder(tr("ai.composer.placeholder"))
        });
        let subscription = cx.subscribe_in(&composer, window, |drawer, input, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) && input.read(cx).text() == "/" && drawer.picker.is_none() {
                input.update(cx, |input, cx| input.set_value("", window, cx));
                drawer.open(Menu::Recipes, window, cx);
            } else if matches!(
                event,
                InputEvent::PressEnter {
                    secondary: false,
                    shift: false
                }
            ) {
                drawer.send(window, cx);
            }
        });
        if !workspace {
            composer.update(cx, |input, cx| input.focus(window, cx));
        }
        let mut drawer = Self {
            model: Value::Null,
            answers: Default::default(),
            composer,
            generation: 0,
            origin,
            workspace,
            host_size: Default::default(),
            prefix,
            sending: false,
            scroll: ScrollHandle::new(),
            stick: true,
            open_runs: Default::default(),
            picker: None,
            editor: None,
            recipe: None,
            editing_recipe: None,
            review: None,
            expanded: false,
            seen: false,
            reading: false,
            dirty: false,
            beating: None,
            drawn: Default::default(),
            asked: String::new(),
            _subscriptions: [
                subscription,
                cx.observe_window_activation(window, |drawer, window, cx| drawer.mark_seen(window, cx)),
                cx.observe_window_visibility(window, |drawer, _, window, cx| drawer.mark_seen(window, cx)),
            ],
        };
        drawer.read();
        drawer
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn message(&self, cx: &App) -> (String, Option<String>) {
        (self.composer.read(cx).value().to_string(), self.recipe.clone())
    }

    pub fn restore(&mut self, (text, recipe): (String, Option<String>), window: &mut Window, cx: &mut Context<Self>) {
        self.recipe = recipe;
        self.draft(&text, window, cx);
    }

    /// The page chip follows the current page.
    pub fn set_origin(&mut self, origin: Value, cx: &mut Context<Self>) {
        if self.origin != origin {
            self.origin = origin;
            self.read();
            cx.notify();
        }
    }

    pub fn read(&mut self) {
        // At most one read in flight. A burst of deltas needs just one more snapshot.
        if self.reading {
            self.dirty = true;
            return;
        }
        self.reading = true;
        self.generation += 1;
        send(
            json!({"request": "StreamerzCoreView", "domain": "ai_assistant", "peek": true,
            "view": {"origin": self.origin},
            "id": format!("{}:{}", self.prefix, self.generation)}),
        );
    }

    fn act(&self, action: &str, value: Value) {
        send(
            json!({"request": "StreamerzCoreAction", "domain": "ai_assistant", "action": action, "value": value,
            "id": format!("{}-act:{action}", self.prefix)}),
        );
    }

    /// Puts text in the message box (Ask AI from the command dialog, a starter), never sending it.
    pub fn draft(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |input, cx| {
            let now = input.value().to_string();
            let next = if now.trim().is_empty() {
                text.to_owned()
            } else {
                format!("{now}\n{text}")
            };
            input.set_value(next, window, cx);
            input.focus(window, cx);
        });
    }

    /// An answer for the drawer (`<prefix>:` and `<prefix>-act:` ids).
    pub fn apply(&mut self, id: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let read_prefix = format!("{}:", self.prefix);
        if let Some(generation) = id.strip_prefix(&read_prefix) {
            if generation.parse() != Ok(self.generation) {
                return;
            }
            self.reading = false;
            if std::mem::take(&mut self.dirty) {
                self.read();
            }
            if let Some(error) = crate::error::StreamerzError::from_response(&value) {
                notice::raise(&error, window, cx);
            } else if self.model != value {
                // Only the popover consumes handoffs. A simultaneous workspace read
                // must not race it or insert a second copy of the prompt.
                if !self.workspace && value["draft"]["id"] != self.model["draft"]["id"] {
                    if let Some(text) = value["draft"]["text"].as_str().filter(|text| !text.is_empty()) {
                        self.draft(text, window, cx);
                        self.act("take_draft", json!({}));
                    }
                }
                // Follow the answer only while the reader is at the end: reading back stays put.
                let moved = value["sessionId"] != self.model["sessionId"];
                if value["timeline"].as_array().is_some_and(|entries| !entries.is_empty()) {
                    if self.stick || moved || self.at_end(px(48.)) {
                        self.scroll.scroll_to_bottom();
                    }
                } else {
                    self.scroll.set_offset(Point::default());
                }
                self.stick = false;
                if moved {
                    self.open_runs.clear();
                }
                if self.pending().map(|e| &e["promptId"]) != approval::pending(&value).map(|e| &e["promptId"]) {
                    self.review = None;
                    self.expanded = false;
                }
                self.answers.sync(&self.model, &value, cx);
                let only_words = messages::only_words(&self.model, &value);
                self.model = value;
                if self.selected_recipe().is_none() {
                    self.recipe = None;
                }
                self.know_models();
                self.beat(window, cx);
                self.mark_seen(window, cx);
                if !only_words {
                    cx.notify();
                }
            }
            return;
        }
        let act_prefix = format!("{}-act:", self.prefix);
        let action = id.strip_prefix(&act_prefix).unwrap_or_default();
        if action.is_empty() {
            return;
        }
        if matches!(action, "send" | "retry") {
            self.sending = false;
        }
        if let Some(error) = crate::error::StreamerzError::from_response(&value) {
            if action == "recipe_read" {
                self.editing_recipe = None;
            }
            if matches!(action, "allow" | "decline") {
                self.review = None;
            }
            if matches!(action, "recipe_save" | "rename_chat") {
                if let Some(editor) = &mut self.editor {
                    editor.error = Some(error);
                    editor.saving = false;
                    cx.notify();
                    return;
                }
            }
            notice::raise(&error, window, cx);
        } else {
            if matches!(action, "seen" | "load_models" | "favorite") {
                return;
            }
            if action == "recipe_read" {
                if let Some(id) = self
                    .editing_recipe
                    .take()
                    .filter(|_| self.menu() == Some(Menu::Recipes))
                {
                    let mut recipe = value;
                    recipe["id"] = id.into();
                    self.start_editor(&recipe, window, cx);
                }
                return;
            }
            if matches!(action, "recipe_save" | "rename_chat") {
                self.back(window, cx);
            }
            if matches!(action, "send" | "new_chat" | "select_chat") {
                self.recipe = None;
                self.picker = None;
                self.composer.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                    input.focus(window, cx);
                });
            }
            if action == "inspect" {
                self.show_packet(&value, window, cx);
            }
        }
        self.read();
        cx.notify();
    }

    fn send(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let message = self.composer.read(cx).value();
        let recipe = self.selected_recipe();
        let text = message.trim();
        let text = if text.is_empty() {
            recipe.map(|r| field(r, "prompt")).unwrap_or_default()
        } else {
            text
        };
        if text.is_empty() || self.sending || self.busy() || !self.model.is_object() || self.picker.is_some() {
            return;
        }
        self.act(
            "send",
            json!({"text": text, "origin": self.origin, "sessionId": self.model["sessionId"],
            "agentId": self.model["agentId"], "packetId":self.model["context"]["packetId"],
            "recipe": recipe.map(|r|field(r,"id")).unwrap_or_default()}),
        );
        self.sending = true;
        self.stick = true;
        cx.notify();
    }

    fn busy(&self) -> bool {
        matches!(self.model["state"].as_str(), Some("streaming" | "review" | "stopping"))
    }

    /// The chat's last request again, or a nudge to carry on with it, without retyping anything.
    fn again(&mut self, carry_on: bool, cx: &mut Context<Self>) {
        if self.sending || self.busy() {
            return;
        }
        self.sending = true;
        self.stick = true;
        let mut chat = json!({"origin": self.origin, "sessionId": self.model["sessionId"],
            "agentId": self.model["agentId"], "packetId":self.model["context"]["packetId"]});
        if carry_on {
            chat["text"] = tr("ai.continue.prompt").into();
            self.act("send", chat);
        } else {
            if let Some(entry) = items(&self.model, "timeline")
                .iter()
                .rev()
                .find(|e| e["kind"] == "user")
            {
                chat["recipe"] = entry["recipeId"].clone();
            }
            self.act("retry", chat);
        }
        cx.notify();
    }

    fn mark_seen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(field(&self.model["activity"], "state"), "done" | "failed") {
            self.seen = false;
        } else if !self.seen
            && window.is_visible()
            && window.is_window_active()
            && self.picker.is_none()
            && !window.has_active_dialog(cx)
        {
            self.seen = true;
            self.act("seen", json!({}));
        }
    }
}

impl Render for AiDrawer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.mark_seen(window, cx);
        let shell = div()
            .id(if self.workspace { "ai-workspace" } else { "ai-drawer" })
            .test_support()
            .role(Role::Complementary)
            .aria_label(tr("ai.ask"))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(if self.workspace { 8. } else { 12. }))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_size(px(FONT_BODY))
            .line_height(px(LINE_BODY))
            .capture_key_down(cx.listener(|drawer, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !window.has_active_dialog(cx) {
                    if drawer.picker.is_some() {
                        cx.stop_propagation();
                        drawer.back(window, cx);
                    } else if !drawer.workspace {
                        cx.stop_propagation();
                        window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
                    }
                }
            }));
        if let Some(editor) = &self.editor {
            return shell.child(self.editor(editor, cx));
        }
        let mut chat = shell.child(self.header(cx)).child(self.timeline(cx));
        if let Some(entry) = self.pending() {
            chat = chat.child(self.approval(entry, cx));
        } else if self.model["state"] != "no_agent" {
            // The models open right above the message, over the layer that closes them.
            let models = self.picker.as_ref().filter(|p| p.kind == Menu::Models);
            let models = models.map(|p| gpui_kit::deferred(self.popover(p, cx)).with_priority(1));
            chat = chat.child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .child(self.composer(cx))
                    .children(models),
            );
        }
        if let Some(picker) = &self.picker {
            let view = cx.entity().downgrade();
            chat = chat
                .child(
                    layer::dismiss_layer(move |window, cx| {
                        let _ = view.update(cx, |d, cx| d.back(window, cx));
                    })
                    .occlude(),
                )
                .when(picker.kind != Menu::Models, |chat| chat.child(self.popover(picker, cx)));
        }
        chat
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests;
