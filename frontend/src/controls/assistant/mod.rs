//! Floating launcher and chat. The embedded workspace shares the conversation controls.
//! The core owns the transcript and agent.
mod approval;
mod composer;
mod draft;
mod ending;
mod files;
mod launcher;
mod live;
mod mention;
mod messages;
mod models;
mod picker;
mod question;
mod queue;
mod recipes;
mod resize;
mod sessions;
mod timeline;

use super::{
    body, dialog, form, health,
    layer::{self, OnTop},
    markdown, notice, rows, tip,
};
pub use launcher::{AiLauncher, DOCKED};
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
    input::{
        IndentInline, Input, InputEvent, InputState, MoveDown, MovePageDown, MovePageUp, MoveUp, Textarea,
        TextareaState,
    },
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    scroll::{Scrollbar, ScrollbarMode},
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
    /// The chat stays at its end as it grows. Scrolling back turns it off, coming back to the end on.
    following: bool,
    /// Something was opened in place: the chat keeps its position once.
    stay: bool,
    /// Groups of finished tool calls the user opened (the id of each group's first call).
    open_runs: std::collections::HashSet<String>,
    picker: Option<Picker>,
    editor: Option<Editor>,
    recipe: Option<String>,
    editing_recipe: Option<String>,
    review: Option<Value>,
    expanded: bool,
    seen: bool,
    reads: super::reads::Reads,
    /// The live status line while a turn runs, isolated so its beat doesn't redraw the chat.
    live_line: Entity<live::LiveLine>,
    /// The conversation and workspace sidebar as cached sub-views so typing and beats leave them alone.
    timeline_view: Entity<super::slot::Slot<Self>>,
    side_view: Entity<super::slot::Slot<Self>>,
    composer_empty: bool,
    instead_empty: bool,
    last_room: Size<Pixels>,
    #[cfg(all(test, feature = "test-support"))]
    pub(super) timeline_renders: std::cell::Cell<usize>,
    #[cfg(all(test, feature = "test-support"))]
    pub(super) side_renders: std::cell::Cell<usize>,
    /// The agent already asked which models it has.
    asked: String,
    /// Files on the message, how many are still being read, and their small pictures.
    files: Vec<Value>,
    attaching: usize,
    pictures: files::Pictures,
    /// The streamer's things named with `@`, and the name being typed.
    mentions: Vec<Value>,
    naming: Option<mention::Naming>,
    /// An earlier message is in the box, to go on from there.
    editing: Option<draft::Editing>,
    /// The draft as the core has it, and the pause before it is told of a newer one.
    kept: Value,
    keeping: Option<Task<()>>,
    /// The message on its way: back in the box if it is refused.
    sent: Option<Value>,
    /// It goes into the work under way instead of after it.
    at_once: bool,
    /// What is typed goes along to the chat that opens.
    carry: bool,
    /// How far back Up went through the sent messages.
    recalled: usize,
    /// Steps opened in place, by id: null until they were read.
    steps: std::collections::HashMap<String, Value>,
    /// Endings that show every change.
    all_changes: std::collections::HashSet<String>,
    asking: Option<question::Asking>,
    /// What to do instead of what the agent asks for.
    instead: Entity<InputState>,
    /// The workspace's own search through the chats.
    search: Option<Entity<InputState>>,
    /// Chats whose words match the search, with where.
    found: Value,
    _subscriptions: Vec<Subscription>,
}

fn at_end_of(scroll: &ScrollHandle, tolerance: Pixels) -> bool {
    scroll.max_offset().y + scroll.offset().y <= tolerance
}

impl AiDrawer {
    pub fn surface(chat: &Entity<Self>, size: Size<Pixels>, cx: &App) -> impl IntoElement {
        chat.read(cx).host_size.set(size);
        chat.clone().cached(StyleRefinement::default().size_full())
    }

    fn at_end(&self, tolerance: Pixels) -> bool {
        at_end_of(&self.scroll, tolerance)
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
            match event {
                InputEvent::Change if input.read(cx).text() == "/" && drawer.picker.is_none() => {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                    drawer.open(Menu::Recipes, window, cx);
                }
                InputEvent::Change => {
                    drawer.follow_name(cx);
                    drawer.keep(cx);
                    let empty = input.read(cx).value().trim().is_empty() && drawer.files.is_empty();
                    if empty != drawer.composer_empty {
                        drawer.composer_empty = empty;
                        // Send and Stop trade places as the box fills and empties.
                        cx.notify();
                    }
                }
                InputEvent::PressEnter { shift: false, .. } if drawer.picks_name() => {
                    drawer.take_name(None, window, cx)
                }
                InputEvent::PressEnter {
                    shift: false,
                    secondary,
                } => drawer.send(*secondary, window, cx),
                _ => {}
            }
        });
        let instead = cx.new(|cx| InputState::new(window, cx).placeholder(tr("ai.instead")));
        let search = workspace.then(|| cx.new(|cx| InputState::new(window, cx).placeholder(tr("lists.search"))));
        let mut subscriptions = vec![
            subscription,
            cx.observe_window_activation(window, |drawer, window, cx| drawer.mark_seen(window, cx)),
            cx.observe_window_visibility(window, |drawer, _, window, cx| drawer.mark_seen(window, cx)),
            cx.subscribe_in(
                &instead,
                window,
                |drawer, input, event: &InputEvent, _, cx| match event {
                    InputEvent::PressEnter { .. } => drawer.decline(cx),
                    InputEvent::Change => {
                        let empty = input.read(cx).value().trim().is_empty();
                        if empty != drawer.instead_empty {
                            drawer.instead_empty = empty;
                            cx.notify();
                        }
                    }
                    _ => {}
                },
            ),
            // The chat closes, or the window does: what was typed is kept.
            cx.on_release(|drawer, cx| {
                drawer.flush(cx);
                for picture in std::mem::take(&mut drawer.pictures).into_values().flatten() {
                    cx.drop_image(picture, None);
                }
            }),
        ];
        subscriptions.extend(search.as_ref().map(|search| {
            cx.subscribe(search, |drawer, search, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = search.read(cx).value();
                    drawer.find_chats(&query);
                    cx.notify();
                }
            })
        }));
        if !workspace {
            composer.update(cx, |input, cx| input.focus(window, cx));
        }
        let live_line = cx.new(|_| live::LiveLine::default());
        let timeline_view = super::slot::Slot::new(
            |drawer: &mut Self, _, cx| {
                #[cfg(all(test, feature = "test-support"))]
                drawer.timeline_renders.set(drawer.timeline_renders.get() + 1);
                drawer.timeline(cx)
            },
            cx,
        );
        let side_view = super::slot::Slot::new(
            |drawer: &mut Self, _, cx| {
                #[cfg(all(test, feature = "test-support"))]
                drawer.side_renders.set(drawer.side_renders.get() + 1);
                drawer.side(cx).unwrap_or_else(|| div().into_any_element())
            },
            cx,
        );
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
            following: true,
            stay: false,
            open_runs: Default::default(),
            picker: None,
            editor: None,
            recipe: None,
            editing_recipe: None,
            review: None,
            expanded: false,
            seen: false,
            reads: Default::default(),
            live_line,
            timeline_view,
            side_view,
            composer_empty: true,
            instead_empty: true,
            last_room: Default::default(),
            #[cfg(all(test, feature = "test-support"))]
            timeline_renders: Default::default(),
            #[cfg(all(test, feature = "test-support"))]
            side_renders: Default::default(),
            asked: String::new(),
            files: Vec::new(),
            attaching: 0,
            pictures: Default::default(),
            mentions: Vec::new(),
            naming: None,
            editing: None,
            kept: Value::Null,
            keeping: None,
            sent: None,
            at_once: false,
            carry: false,
            recalled: 0,
            steps: Default::default(),
            all_changes: Default::default(),
            asking: None,
            instead,
            search,
            found: Value::Null,
            _subscriptions: subscriptions,
        };
        drawer.read();
        drawer
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |input, cx| input.focus(window, cx));
    }

    #[cfg(all(test, feature = "test-support"))]
    pub fn message(&self, cx: &App) -> (String, Option<String>) {
        (self.composer.read(cx).value().to_string(), self.recipe.clone())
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
        if !self.reads.ask() {
            return;
        }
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
        let now = self.composer.read(cx).value();
        let next = if now.trim().is_empty() {
            text.to_owned()
        } else {
            format!("{now}\n{text}")
        };
        self.write(&next, window, cx);
        self.focus(window, cx);
        self.keep(cx);
    }

    /// An answer for the drawer (`<prefix>:` and `<prefix>-act:` ids).
    pub fn apply(&mut self, id: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let read_prefix = format!("{}:", self.prefix);
        if let Some(generation) = id.strip_prefix(&read_prefix) {
            if generation.parse() != Ok(self.generation) {
                return;
            }
            self.reads.answered(super::reads::WORDS, cx, |drawer| {
                if drawer.reads.rested() {
                    drawer.read();
                }
            });
            if let Some(error) = crate::error::StreamerzError::from_response(&value) {
                notice::raise(&error, window, cx);
            } else if self.model != value {
                self.answers.sync(&self.model, &value, cx);
                let only_words = messages::only_words(&self.model, &value);
                let old = std::mem::replace(&mut self.model, value);
                self.moved_on(&old, window, cx);
                let value = &self.model;
                // Only the popover consumes handoffs. A simultaneous workspace read
                // must not race it or insert a second copy of the prompt.
                if !self.workspace && value["draft"]["id"] != old["draft"]["id"] {
                    if let Some(text) = value["draft"]["text"].as_str().filter(|text| !text.is_empty()) {
                        let text = text.to_owned();
                        self.draft(&text, window, cx);
                        self.act("take_draft", json!({}));
                    }
                }
                if approval::pending(&old).map(|e| &e["promptId"]) != self.pending().map(|e| &e["promptId"]) {
                    self.review = None;
                    self.expanded = false;
                    self.instead.update(cx, |input, cx| input.set_value("", window, cx));
                }
                self.sync_question(window, cx);
                if !only_words {
                    self.look_at_files(window, cx);
                }
                if self.selected_recipe().is_none() {
                    self.recipe = None;
                }
                self.know_models();
                let busy = self.busy();
                let live = &self.model["activity"]["live"];
                self.live_line
                    .update(cx, |line, cx| line.sync(busy, live, !only_words, window, cx));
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
        if matches!(action, "send" | "retry" | "do_plan") {
            self.sending = false;
        }
        if let Some(error) = crate::error::StreamerzError::from_response(&value) {
            if action == "recipe_read" {
                self.editing_recipe = None;
            }
            match action {
                "allow" | "decline" => self.review = None,
                "answer" => self.answer_failed(),
                "attach" => self.attaching = self.attaching.saturating_sub(1),
                // Nothing is lost: it is back in the box, unless something else was typed since.
                "send" => {
                    let sent = self.sent.take();
                    if let Some(sent) = sent.filter(|_| self.untouched(cx)) {
                        self.fill(&sent, window, cx);
                        self.keep(cx);
                    }
                }
                "new_chat" => self.carry = false,
                "find_items" | "find_chats" | "draft" => return,
                _ => {}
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
            match action {
                "seen" | "load_models" | "favorite" | "draft" | "attach_view" | "sign_in" => return,
                "find_items" => return self.names_found(&value, cx),
                "find_chats" => {
                    self.found = value;
                    return cx.notify();
                }
                "attach" => return self.attached(&value["file"], window, cx),
                "step" => return self.step_read(&value, cx),
                "copy_chat" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(field(&value, "text").to_owned()));
                    window.push_notification(tr("ai.copied"), cx);
                    return;
                }
                "take_queued" => self.fill(&value, window, cx),
                "send" => {
                    self.sent = None;
                    if std::mem::take(&mut self.at_once) && value["state"] == "queued" {
                        self.act(
                            "send_now",
                            json!({"sessionId": value["sessionId"], "queuedId": value["queuedId"]}),
                        );
                    }
                }
                _ => {}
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
            if matches!(action, "new_chat" | "select_chat") {
                self.picker = None;
            }
            // The message box is back once a question is answered.
            if matches!(
                action,
                "send" | "new_chat" | "select_chat" | "take_queued" | "allow" | "decline" | "answer"
            ) {
                self.focus(window, cx);
            }
            if action == "inspect" {
                self.show_packet(&value, window, cx);
            }
        }
        self.read();
        cx.notify();
    }

    /// The model is another one now: another chat brings its own draft and place.
    fn moved_on(&mut self, old: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let first = old.is_null();
        if first || old["sessionId"] != self.model["sessionId"] {
            self.open_runs.clear();
            self.steps.clear();
            self.all_changes.clear();
            self.following = true;
            self.recalled = 0;
            // A chat that a first message just started keeps what is typed meanwhile, and so does a new one.
            let started = !first && old["sessionId"].is_null();
            if std::mem::take(&mut self.carry) || started || (first && !self.untouched(cx)) {
                self.keep(cx);
            } else {
                self.editing = None;
                self.restore(window, cx);
            }
        }
        if items(&self.model, "timeline").is_empty() {
            self.scroll.set_offset(Point::default());
        }
    }

    /// Sends what is in the box. While the assistant works it waits in line, or goes into the work `now`.
    fn send(&mut self, now: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending || self.attaching > 0 || !self.model.is_object() || self.picker.is_some() {
            return;
        }
        let typed = self.typed(cx);
        let recipe = self.selected_recipe();
        let text = match field(&typed, "text").trim() {
            "" => recipe.map(|r| field(r, "prompt")).unwrap_or_default(),
            text => text,
        };
        if text.is_empty() && self.files.is_empty() {
            return;
        }
        self.act(
            "send",
            json!({"text": text, "origin": self.origin, "sessionId": self.model["sessionId"],
            "agentId": self.model["agentId"], "packetId":self.model["context"]["packetId"],
            "files": typed["files"], "mentions": typed["mentions"],
            "from": self.editing.as_ref().map(|editing| &editing.entry),
            "recipe": recipe.map(|r|field(r,"id")).unwrap_or_default()}),
        );
        self.sending = true;
        self.at_once = now && self.busy();
        self.following = true;
        self.editing = None;
        self.recalled = 0;
        self.keeping = None;
        self.fill(&Value::Null, window, cx);
        // The core lets go of its draft with the message.
        self.kept = self.typed(cx);
        self.sent = Some(typed);
        cx.notify();
    }

    /// Whether the assistant is at work in this chat. In another one, messages here wait for it.
    fn busy(&self) -> bool {
        let here = self.model["workingId"].is_null() || self.model["workingId"] == self.model["sessionId"];
        here && matches!(self.model["state"].as_str(), Some("streaming" | "review" | "stopping"))
    }

    /// Goes on with the chat's last request where it was cut off, without retyping anything.
    fn again(&mut self, cx: &mut Context<Self>) {
        if self.sending || self.busy() {
            return;
        }
        self.sending = true;
        self.following = true;
        self.act(
            "retry",
            json!({"origin": self.origin, "sessionId": self.model["sessionId"],
            "agentId": self.model["agentId"], "packetId":self.model["context"]["packetId"]}),
        );
        cx.notify();
    }

    fn scroll_by(&mut self, pages: f32, cx: &mut Context<Self>) {
        let step = self.scroll.bounds().size.height * 0.8 * pages;
        let y = (self.scroll.offset().y - step).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(point(px(0.), y));
        self.following = false;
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
        self.composer_empty = self.composer.read(cx).value().trim().is_empty() && self.files.is_empty();
        self.instead_empty = self.instead.read(cx).value().trim().is_empty();
        let prev_following = self.following;
        if std::mem::take(&mut self.stay) {
            self.following = false;
        } else if self.at_end(px(2.)) {
            self.following = true;
        }
        if self.following {
            self.scroll.scroll_to_bottom();
        }
        let room = self.host_size.get();
        let resized = room != self.last_room;
        self.last_room = room;
        let keep_timeline = !resized && self.following == prev_following;
        let keep_side = !resized;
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
                    } else if drawer.naming.take().is_some() {
                        cx.stop_propagation();
                        cx.notify();
                    } else if drawer.editing.is_some() {
                        cx.stop_propagation();
                        drawer.cancel_edit(window, cx);
                    } else if !drawer.workspace {
                        cx.stop_propagation();
                        window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
                    }
                }
            }));
        if let Some(editor) = &self.editor {
            return shell.child(self.editor(editor, cx));
        }
        let timeline_el = if keep_timeline {
            self.timeline_view
                .clone()
                .cached(StyleRefinement::default().flex_1().min_h_0())
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .child(self.timeline_view.clone())
                .into_any_element()
        };
        let mut chat = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.header(cx))
            .child(timeline_el);
        let menu = self.menu();
        let foot = if let Some(entry) = self.pending() {
            Some(self.approval(entry, cx).into_any_element())
        } else if let Some(entry) = question::asked(&self.model) {
            Some(self.question(entry, cx))
        } else if self.model["state"] != "no_agent" {
            // What belongs to the message opens right above it, over the layer that closes it.
            let picker = self
                .picker
                .as_ref()
                .filter(|p| p.kind != Menu::Chats)
                .map(|p| self.popover(p, cx));
            let over = picker.or_else(|| self.names(cx));
            let over = over.map(|over| gpui_kit::deferred(over).with_priority(1));
            Some(
                div()
                    .relative()
                    .flex_shrink_0()
                    .child(self.composer(cx))
                    .children(over)
                    .into_any_element(),
            )
        } else {
            None
        };
        chat = chat
            .when(self.live_line.read(cx).visible(), |chat| {
                chat.child(self.column(self.live_line.clone()))
            })
            .children(foot.map(|foot| self.column(foot)));
        if menu.is_some() {
            let view = cx.entity().downgrade();
            chat = chat.child(
                layer::dismiss_layer(move |window, cx| {
                    let _ = view.update(cx, |d, cx| d.back(window, cx));
                })
                .occlude(),
            );
        }
        if let Some(picker) = self.picker.as_ref().filter(|p| p.kind == Menu::Chats) {
            chat = chat.child(self.popover(picker, cx));
        }
        let side_el = self.has_side().then(|| {
            if keep_side {
                self.side_view
                    .clone()
                    .cached(StyleRefinement::default().w(px(250.)).h_full().flex_shrink_0())
                    .into_any_element()
            } else {
                self.side_view.clone().into_any_element()
            }
        });
        shell
            .on_drop(cx.listener(|drawer, paths: &ExternalPaths, _, cx| drawer.attach(paths.paths(), cx)))
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.border_color(cx.theme().primary))
            .child(div().size_full().flex().min_h_0().children(side_el).child(chat))
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests;
