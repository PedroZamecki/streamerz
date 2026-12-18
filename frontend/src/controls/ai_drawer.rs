//! Floating launcher and chat. The embedded workspace shares the conversation controls.
//! The core owns the transcript and agent.
use super::layer::OnTop;
use crate::i18n::{tr, trf};
use crate::send;
use crate::theme::{
    CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, FONT_SECTION_TITLE, LINE_BODY, LINE_CAPTION, SPACE_MD, SPACE_SM, SPACE_XS,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{InputEvent, Textarea, TextareaState},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    switch::Switch,
    ActiveTheme, Disableable, Icon, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};

const BUTTON: f32 = 44.;
const INSET: f32 = 12.;
const BOTTOM: f32 = 52.;
const GAP: f32 = 8.;

#[derive(Default)]
pub struct AiLauncher {
    pub drawer: Option<Entity<AiDrawer>>,
    pub expand_draft: Option<String>,
    anchor: Option<Point<f32>>,
    press: Option<Press>,
    health: Option<&'static str>,
}

struct Press {
    pointer: Point<Pixels>,
    button: Point<Pixels>,
    dragged: bool,
}

impl Press {
    fn moved(&mut self, position: Point<Pixels>) -> Option<Point<Pixels>> {
        let delta = position - self.pointer;
        self.dragged |= f32::from(delta.x).powi(2) + f32::from(delta.y).powi(2) >= 25.;
        self.dragged.then(|| self.button + delta)
    }
}

/// The range of top-left positions, excluding the bottom bar.
fn travel(viewport: Size<Pixels>) -> Point<f32> {
    point(
        (f32::from(viewport.width) - BUTTON - INSET * 2.).max(0.),
        (f32::from(viewport.height) - BUTTON - INSET - BOTTOM).max(0.),
    )
}

fn anchor(position: Point<Pixels>, viewport: Size<Pixels>) -> Point<f32> {
    let span = travel(viewport);
    let ratio = |p: Pixels, max: f32| ((f32::from(p) - INSET) / max.max(1.)).clamp(0., 1.);
    point(ratio(position.x, span.x), ratio(position.y, span.y))
}

fn button_position(anchor: Option<Point<f32>>, viewport: Size<Pixels>) -> Point<Pixels> {
    let span = travel(viewport);
    let offset = match anchor {
        Some(ratio) => point(span.x * ratio.x, span.y * ratio.y),
        None => point((span.x - 8.).max(0.), (span.y - 4.).max(0.)),
    };
    point(px(INSET + offset.x.round()), px(INSET + offset.y.round()))
}

fn bubble_bounds(button: Point<Pixels>, viewport: Size<Pixels>) -> Bounds<Pixels> {
    let (w, h) = (f32::from(viewport.width), f32::from(viewport.height));
    let (x, y) = (f32::from(button.x), f32::from(button.y));
    let width = (w - 32.).clamp(300., 480.).min((w - INSET * 2.).max(0.));
    let height = (h - 180.).clamp(340., 680.).min((h - BOTTOM - INSET).max(0.));
    let right = x + BUTTON / 2. >= w / 2.;
    let aligned = if right { x + BUTTON - width } else { x };
    let left = aligned.clamp(INSET, (w - width - INSET).max(INSET));
    let above = y - GAP - INSET;
    let below = h - BOTTOM - y - BUTTON - GAP;
    // Near the middle neither side may have enough height. Keep the button reachable
    // beside the chat when possible, otherwise use the taller available strip.
    let (left, top, height) = if above >= height {
        (left, y - GAP - height, height)
    } else if below >= height {
        (left, y + BUTTON + GAP, height)
    } else if x >= INSET + width + GAP || w - x - BUTTON >= INSET + width + GAP {
        let side = if right { x - GAP - width } else { x + BUTTON + GAP };
        (
            side,
            (y + (BUTTON - height) / 2.).clamp(INSET, (h - height - BOTTOM).max(INSET)),
            height,
        )
    } else if above > below {
        (left, INSET, above.max(0.))
    } else {
        (left, y + BUTTON + GAP, below.max(0.))
    };
    Bounds::new(point(px(left), px(top)), size(px(width), px(height)))
}

impl AiLauncher {
    pub fn set_health(&mut self, state: &'static str, cx: &mut Context<Self>) {
        if self.health != Some(state) {
            self.health = Some(state);
            cx.notify();
        }
    }

    fn move_button(&mut self, position: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if let Some(position) = self.press.as_mut().and_then(|press| press.moved(position)) {
            let next = Some(anchor(position, window.viewport_size()));
            if next != self.anchor {
                self.anchor = next;
                cx.notify();
            }
        }
    }

    fn release(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.press.is_none() {
            return;
        }
        self.move_button(event.position, window, cx);
        if self.press.take().is_some_and(|press| !press.dragged) {
            window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for AiLauncher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let at = button_position(self.anchor, viewport);
        let open = self.drawer.is_some();
        let surface = cx.theme().background;
        let accent = cx.theme().primary;
        let (_, color) = super::health::appearance(self.health.unwrap_or("standby"), cx);
        let mut layer = div().absolute().inset_0();
        if let Some(drawer) = &self.drawer {
            let bounds = bubble_bounds(at, viewport);
            // A press outside closes it, but not one on its own menus where they hang past its edge.
            layer = layer
                .child(super::layer::dismiss_layer(|window, cx| {
                    if !window.has_active_dialog(cx) {
                        window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
                    }
                }))
                .child(
                    div()
                        .absolute()
                        .left(bounds.origin.x)
                        .top(bounds.origin.y)
                        .w(bounds.size.width)
                        .h(bounds.size.height)
                        .occlude()
                        .rounded(px(12.))
                        .shadow_lg()
                        .child(drawer.clone()),
                );
        }
        let fab = div()
            .id("ask-ai")
            .test_support()
            .role(Role::Button)
            .aria_label(tr("ai.ask"))
            .absolute()
            .left(at.x)
            .top(at.y)
            .size(px(BUTTON))
            .occlude()
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(if open { accent } else { cx.theme().border })
            .shadow_md()
            .bg(if open { accent } else { surface })
            .text_color(if open {
                cx.theme().primary_foreground
            } else {
                cx.theme().foreground
            })
            .hover(move |style| style.border_color(accent))
            .tooltip(super::tip::tip(tr("ai.ask_tooltip"), true))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.press = Some(Press {
                        pointer: event.position,
                        button: at,
                        dragged: false,
                    });
                    cx.notify();
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .on_click(|event, window, cx| {
                if !matches!(event, ClickEvent::Mouse(_)) {
                    window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
                }
            })
            .child(Icon::empty().path("icons/sparkles.svg").size(px(20.)))
            .child(
                div()
                    .absolute()
                    .right(px(1.))
                    .bottom(px(1.))
                    .size(px(11.))
                    .rounded_full()
                    .border_2()
                    .border_color(surface)
                    .bg(color),
            );
        layer.child(fab).when(self.press.is_some(), |layer| {
            // Capture motion across the page only while the primary button is down.
            layer.child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor(CursorStyle::ClosedHand)
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            this.move_button(event.position, window, cx);
                        } else {
                            this.press = None;
                            cx.notify();
                        }
                    })),
            )
        })
    }
}

/// The order a chat reads in: a turn's answer after what it did, since the core adds the answer
/// (to stream into it) when the turn starts.
fn reading_order(timeline: &[Value]) -> Vec<usize> {
    let mut order = Vec::with_capacity(timeline.len());
    let mut held: Option<usize> = None;
    for (index, entry) in timeline.iter().enumerate() {
        if entry["kind"] == "assistant" {
            order.extend(held.replace(index));
            continue;
        }
        if held.is_some_and(|answer| timeline[answer]["turnId"] != entry["turnId"]) {
            order.extend(held.take());
        }
        order.push(index);
    }
    order.extend(held);
    order
}

pub struct AiDrawer {
    model: Value,
    composer: Entity<TextareaState>,
    generation: u64,
    /// The page it talks about: its domain and view, as the window has them.
    origin: Value,
    /// Embedded full-page workspace on AI & MCP -> Assistant instead of the popover.
    workspace: bool,
    /// Request id prefix so drawer and workspace never collide.
    prefix: &'static str,
    /// A send waits for its answer: the button is busy until then.
    sending: bool,
    notice: Option<String>,
    scroll: ScrollHandle,
    /// The next answer moves the chat to its end: the user sent something, or was already there.
    stick: bool,
    /// Groups of finished tool calls the user opened (the id of each group's first call).
    open_runs: std::collections::HashSet<String>,
    _subscription: Subscription,
}

impl AiDrawer {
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
                .auto_grow(2, 10)
                .submit_on_enter(true)
                .placeholder(tr("ai.composer.placeholder"))
        });
        let subscription = cx.subscribe_in(&composer, window, |drawer, _, event: &InputEvent, window, cx| {
            if matches!(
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
            composer,
            generation: 0,
            origin,
            workspace,
            prefix,
            sending: false,
            notice: None,
            scroll: ScrollHandle::new(),
            stick: true,
            open_runs: Default::default(),
            _subscription: subscription,
        };
        drawer.read();
        drawer
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn message(&self, cx: &App) -> String {
        self.composer.read(cx).value().to_string()
    }

    /// The page changed: the context strip follows it.
    pub fn set_origin(&mut self, origin: Value, cx: &mut Context<Self>) {
        if self.origin != origin {
            self.origin = origin;
            self.read();
            cx.notify();
        }
    }

    pub fn read(&mut self) {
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
            if generation.parse() == Ok(self.generation)
                && crate::error::StreamerzError::from_response(&value).is_none()
            {
                // Only the popover consumes handoffs. A simultaneous workspace read
                // must not race it or insert a second copy of the prompt.
                if !self.workspace && value["draft"]["id"] != self.model["draft"]["id"] {
                    if let Some(text) = value["draft"]["text"].as_str().filter(|text| !text.is_empty()) {
                        self.draft(text, window, cx);
                        self.act("take_draft", json!({}));
                    }
                }
                // Follow the answer only while the reader is at the end: reading back stays put.
                let (offset, max) = (self.scroll.offset(), self.scroll.max_offset());
                let at_end = f32::from(-offset.y) >= f32::from(max.y) - 48.;
                let moved = value["sessionId"] != self.model["sessionId"];
                if value["timeline"].as_array().is_some_and(|entries| !entries.is_empty()) {
                    if self.stick || at_end || moved {
                        self.scroll.scroll_to_bottom();
                    }
                } else {
                    self.scroll.set_offset(Point::default());
                }
                self.stick = false;
                self.model = value;
                cx.notify();
            }
            return;
        }
        let act_prefix = format!("{}-act:", self.prefix);
        let action = id.strip_prefix(&act_prefix).unwrap_or_default();
        if action == "send" {
            self.sending = false;
        }
        if let Some(error) = crate::error::StreamerzError::from_response(&value) {
            self.notice = Some(error.summary_line());
        } else {
            self.notice = None;
            if matches!(action, "send" | "new_chat" | "select_chat") {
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
        let text = self.composer.read(cx).value().trim().to_owned();
        if text.is_empty() || self.sending || self.busy() {
            return;
        }
        self.sending = true;
        self.stick = true;
        self.act(
            "send",
            json!({"text": text, "origin": self.origin, "sessionId": self.model["sessionId"],
            "agentId": self.model["agentId"]}),
        );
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
        let chat =
            json!({"origin": self.origin, "sessionId": self.model["sessionId"], "agentId": self.model["agentId"]});
        if carry_on {
            let mut value = chat;
            value["text"] = tr("ai.continue.prompt").into();
            self.act("send", value);
        } else {
            self.act("retry", chat);
        }
        cx.notify();
    }

    /// Puts a sent request back in the message box to change it and send it again.
    fn edit(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |input, cx| {
            input.set_value(text.to_owned(), window, cx);
            input.focus(window, cx);
        });
    }

    /// Small quiet buttons under a message, shown while the pointer is over it (the right click has them too).
    fn message_bar(&self, index: usize, text: &str, user: bool, last: bool, cx: &mut Context<Self>) -> Div {
        let group = SharedString::from(format!("ai-msg-{index}"));
        let button = |n: usize, icon: &str, label: &'static str| {
            Button::new(("ai-msg-act", index * 4 + n))
                .ghost()
                .xsmall()
                .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                .tooltip(label)
                .accessibility_label(label)
        };
        let copy = text.to_owned();
        let mut bar = div()
            .flex()
            .gap(px(2.))
            .when(user, |bar| bar.self_end())
            .invisible()
            .group_hover(group, |style| style.visible())
            .keeps_presses()
            .child(button(0, "copy", tr("ai.copy")).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
            }));
        if user {
            let text = text.to_owned();
            bar = bar.child(
                button(1, "pencil", tr("ai.edit"))
                    .on_click(cx.listener(move |drawer, _, window, cx| drawer.edit(&text, window, cx))),
            );
        } else if last && !self.busy() {
            bar = bar.child(
                button(2, "rotate-ccw", tr("ai.retry"))
                    .on_click(cx.listener(|drawer, _, _, cx| drawer.again(false, cx))),
            );
        }
        bar
    }

    /// A message with its buttons and the same actions on a right click.
    fn with_actions(
        &self,
        index: usize,
        text: String,
        user: bool,
        last: bool,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bar = self.message_bar(index, &text, user, last, cx);
        let view = cx.entity().downgrade();
        let retry = last && !user && !self.busy();
        div()
            .id(("ai-msg", index))
            .group(SharedString::from(format!("ai-msg-{index}")))
            .flex()
            .flex_col()
            .gap(px(2.))
            .w_full()
            .min_w_0()
            .child(body)
            .child(bar)
            .context_menu(move |menu, _, _| {
                let item = |label: &'static str, icon: &str| {
                    PopupMenuItem::new(label).icon(Icon::empty().path(format!("icons/{icon}.svg")))
                };
                let copy = text.clone();
                let mut menu = menu.item(item(tr("ai.copy"), "copy").on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                }));
                if user {
                    let (view, text) = (view.clone(), text.clone());
                    menu = menu.item(item(tr("ai.edit"), "pencil").on_click(move |_, window, cx| {
                        let _ = view.update(cx, |drawer, cx| drawer.edit(&text, window, cx));
                    }));
                } else if retry {
                    let view = view.clone();
                    menu = menu.item(item(tr("ai.retry"), "rotate-ccw").on_click(move |_, _, cx| {
                        let _ = view.update(cx, |drawer, cx| drawer.again(false, cx));
                    }));
                }
                menu
            })
            .into_any_element()
    }

    /// The exact text that would go with the next message, and how much was held back.
    fn show_packet(&self, packet: &Value, window: &mut Window, cx: &mut App) {
        let summary = packet["summary"].as_str().unwrap_or_default().to_owned();
        let text = format!(
            "{}\n\n```json\n{}\n```",
            trf(
                "ai.inspect.about",
                &[
                    ("count", &packet["withheld"].as_u64().unwrap_or(0).to_string()),
                    ("size", &packet["bytes"].as_u64().unwrap_or(0).to_string()),
                ]
            ),
            packet["json"].as_str().unwrap_or_default()
        );
        window.open_dialog(cx, move |dialog, window, cx| {
            let height = super::dialog::fit_height(160., 200., 640., window);
            super::dialog::shell(dialog, summary.clone(), 640., window, cx)
                .child(super::dialog::body(
                    div()
                        .id("ai-inspect")
                        .max_h(px(height))
                        .overflow_y_scroll()
                        .child(super::markdown::view("ai-inspect-text", text.clone(), cx)),
                ))
                .footer(super::dialog::close_footer(cx))
        });
    }

    fn active_agent(&self) -> Option<&Value> {
        self.model["agents"]
            .as_array()?
            .iter()
            .find(|agent| agent["id"] == self.model["agentId"])
    }

    pub fn health(&self) -> &'static str {
        match self.active_agent().and_then(|agent| agent["health"]["state"].as_str()) {
            Some("up") => "up",
            Some("down") => "down",
            Some("off") => "off",
            _ if self.model["state"] == "no_agent" => "off",
            _ => "standby",
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_agent = self.active_agent();
        let name = active_agent
            .and_then(|agent| agent["name"].as_str())
            .unwrap_or_default()
            .to_owned();
        let health_tip = active_agent
            .and_then(|agent| agent["health"]["text"].as_str())
            .unwrap_or_default()
            .to_owned();
        let (health_icon, health_color) = super::health::appearance(self.health(), cx);
        let picker = div()
            .id("ai-agent-status")
            .flex()
            .items_center()
            .gap(px(SPACE_XS))
            .min_w_0()
            .max_w(px(138.))
            .rounded_full()
            .bg(crate::theme::badge_bg(cx))
            .px(px(SPACE_SM))
            .py(px(SPACE_XS))
            .text_size(px(FONT_CAPTION))
            .text_color(crate::theme::quiet(cx))
            .when(!health_tip.is_empty(), |el| {
                el.tooltip(crate::controls::tip::tip(health_tip, true))
            })
            .child(
                Icon::empty()
                    .path(format!("icons/{health_icon}.svg"))
                    .size(px(12.))
                    .text_color(health_color),
            )
            .child(div().min_w_0().truncate().child(name));
        let icon_button = |id: &'static str, icon: &'static str, label: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                .tooltip(label)
                .accessibility_label(label)
        };
        div()
            .flex()
            .items_center()
            .gap(px(SPACE_XS))
            .px(px(SPACE_MD))
            .h(px(44.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .size(px(26.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(crate::theme::badge_bg(cx))
                    .child(
                        Icon::empty()
                            .path("icons/sparkles.svg")
                            .size(px(16.))
                            .text_color(crate::theme::strong(cx)),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(FONT_SECTION_TITLE))
                    .font_weight(FontWeight::BOLD)
                    .child(tr("ai.ask")),
            )
            .child(div().flex_1())
            .when(active_agent.is_some(), |row| row.child(picker))
            .child(
                icon_button("ai-new", "plus", tr("ai.new_chat")).on_click(cx.listener(|drawer, _, _, cx| {
                    drawer.act("new_chat", json!({"agentId": drawer.model["agentId"]}));
                    cx.notify();
                })),
            )
            .child(
                icon_button("ai-expand", "maximize", tr("ai.expand"))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::OpenAiSettings), cx)),
            )
            .child(
                icon_button("ai-close", "x", tr("dialogs.close"))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::ToggleAssistant), cx)),
            )
    }

    fn context_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let context = &self.model["context"];
        let on = self.model["includeContext"] != false && context["state"] != "off";
        let summary = context["summary"].as_str().unwrap_or_default().to_owned();
        div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .px(px(SPACE_MD))
            .py(px(SPACE_XS))
            .flex_shrink_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_size(px(FONT_CAPTION))
            .line_height(px(LINE_CAPTION))
            .child(
                Switch::new(SharedString::from(format!("{}-context", self.prefix)))
                    .small()
                    .checked(on)
                    .on_click(cx.listener(|drawer, checked: &bool, _, cx| {
                        drawer.act("context", json!({"include": *checked}));
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(crate::theme::quiet(cx))
                    .child(summary),
            )
            .child(
                Button::new(SharedString::from(format!("{}-inspect", self.prefix)))
                    .outline()
                    .small()
                    .rounded(px(16.))
                    .label(tr("ai.inspect"))
                    .disabled(!on)
                    .on_click(cx.listener(|drawer, _, _, cx| {
                        drawer.act("inspect", json!({"origin": drawer.origin}));
                        cx.notify();
                    })),
            )
    }

    fn entry(&self, index: usize, entry: &Value, last: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = format!("ai-entry-{index}");
        match entry["kind"].as_str().unwrap_or_default() {
            "user" => {
                let text = entry["text"].as_str().unwrap_or_default().to_owned();
                let bubble = div()
                    .id(SharedString::from(id.clone()))
                    .self_end()
                    .max_w(relative(0.85))
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .rounded(px(16.))
                    .bg(crate::theme::badge_bg(cx))
                    .child(super::markdown::plain(&id, &text))
                    .into_any_element();
                self.with_actions(index, text, true, false, bubble, cx)
            }
            "assistant" => {
                let text = entry["markdown"].as_str().unwrap_or_default().to_owned();
                let streaming = entry["state"] == "streaming";
                let answer = div()
                    .id(SharedString::from(id.clone()))
                    .w_full()
                    .min_w_0()
                    .border_l_2()
                    .border_color(if streaming {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .pl(px(SPACE_SM))
                    .child(if text.is_empty() && streaming {
                        div()
                            .text_color(crate::theme::quiet(cx))
                            .child(tr("ai.thinking"))
                            .into_any_element()
                    } else {
                        super::markdown::view(&id, text.clone(), cx).into_any_element()
                    })
                    .into_any_element();
                if streaming || text.is_empty() {
                    answer
                } else {
                    self.with_actions(index, text, false, last, answer, cx)
                }
            }
            kind => {
                // A tool call or a question about one: what, how it went, and what can be done.
                let health = &entry["health"];
                let state = health["state"].as_str().unwrap_or(match entry["state"].as_str() {
                    Some("pending") => "attention",
                    Some("approved") => "up",
                    _ => "standby",
                });
                let (icon, color) = super::health::appearance(state, cx);
                let title = if kind == "confirmation" {
                    entry["operation"].as_str().unwrap_or_default().to_owned()
                } else {
                    entry["name"].as_str().unwrap_or_default().to_owned()
                };
                // A failure says what went wrong; the arguments are one click away in the prompt history.
                let failed = entry["state"] == "error";
                let detail = [
                    entry["argsSummary"].as_str().filter(|_| !failed),
                    entry["resultSummary"].as_str(),
                    entry["after"].as_str(),
                ]
                .into_iter()
                .flatten()
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
                let pending = kind == "confirmation" && entry["state"] == "pending";
                let prompt = entry["promptId"].clone();
                div()
                    .id(SharedString::from(id))
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_XS))
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .rounded(px(10.))
                    .bg(crate::theme::row_surface(cx))
                    .border_1()
                    .border_color(crate::theme::row_border(cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_SM))
                            .child(Icon::empty().path(format!("icons/{icon}.svg")).text_color(color))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::BOLD)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(FONT_CAPTION))
                                    .text_color(color)
                                    .child(health["text"].as_str().unwrap_or_default().to_owned()),
                            ),
                    )
                    .when(!detail.is_empty(), |card| {
                        card.child(
                            div()
                                .text_size(px(FONT_CAPTION))
                                .line_height(px(LINE_CAPTION))
                                .text_color(crate::theme::quiet(cx))
                                .line_clamp(3)
                                .child(detail),
                        )
                    })
                    .when(pending, |card| {
                        card.child(
                            div()
                                .flex()
                                .gap(px(SPACE_SM))
                                .child(
                                    Button::new("ai-review")
                                        .small()
                                        .primary()
                                        .label(tr("ai.tool.review"))
                                        .on_click(|_, _, _| {
                                            send(json!({"request": "StreamerzPrompts", "id": "prompts"}));
                                        }),
                                )
                                .child(Button::new("ai-decline").small().label(tr("ai.tool.decline")).on_click(
                                    cx.listener(move |drawer, _, _, cx| {
                                        drawer.act("decline", json!({"promptId": prompt}));
                                        cx.notify();
                                    }),
                                )),
                        )
                    })
                    .into_any_element()
            }
        }
    }

    /// One quiet line for finished tool calls in a row; a click shows or hides them.
    fn tools_line(&self, index: usize, count: usize, key: &str, open: bool, cx: &mut Context<Self>) -> AnyElement {
        let key = key.to_owned();
        let label = if count == 1 {
            tr("ai.tools.used_one").to_owned()
        } else {
            trf("ai.tools.used", &[("count", &count.to_string())])
        };
        let (icon, color) = super::health::appearance("up", cx);
        div()
            .id(("ai-tools", index))
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .h(px(28.))
            .px(px(SPACE_SM))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(FONT_CAPTION))
            .text_color(crate::theme::quiet(cx))
            .hover(|style| style.bg(crate::theme::row_surface(cx)))
            .on_click(cx.listener(move |drawer, _, _, cx| {
                if !drawer.open_runs.remove(&key) {
                    drawer.open_runs.insert(key.clone());
                }
                cx.notify();
            }))
            .child(
                Icon::empty()
                    .path(if open {
                        "icons/chevron-down.svg"
                    } else {
                        "icons/chevron-right.svg"
                    })
                    .size(px(14.)),
            )
            .child(
                Icon::empty()
                    .path(format!("icons/{icon}.svg"))
                    .size(px(12.))
                    .text_color(color),
            )
            .child(div().flex_1().min_w_0().truncate().child(label))
            .into_any_element()
    }

    fn starters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let starters = self.model["starters"].as_array().into_iter().flatten();
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(
                div()
                    .text_size(px(FONT_SECTION_TITLE))
                    .font_weight(FontWeight::BOLD)
                    .child(tr("ai.welcome")),
            )
            .child(super::notice::note(tr("ai.empty.title"), cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(SPACE_SM))
                    .children(starters.enumerate().map(|(index, starter)| {
                        let prompt = starter["prompt"].as_str().unwrap_or_default().to_owned();
                        let icon = starter["icon"].as_str().unwrap_or("sparkles").to_owned();
                        Button::new(("ai-starter", index))
                            .small()
                            .outline()
                            .rounded(px(16.))
                            .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                            .label(starter["label"].as_str().unwrap_or_default().to_owned())
                            .on_click(cx.listener(move |drawer, _, window, cx| drawer.draft(&prompt, window, cx)))
                    })),
            )
    }

    fn recipes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let recipes = self.model["recipes"].as_array().map(Vec::as_slice).unwrap_or_default();
        let mut rows = div().flex().flex_col().gap(px(SPACE_SM));
        for (chunk_idx, pair) in recipes.chunks(2).enumerate() {
            let mut line = div().flex().gap(px(SPACE_SM));
            for (offset, recipe) in pair.iter().enumerate() {
                let idx = chunk_idx * 2 + offset;
                let prompt = recipe["prompt"].as_str().unwrap_or_default().to_owned();
                let label = recipe["label"].as_str().unwrap_or_default().to_owned();
                let icon = recipe["icon"].as_str().unwrap_or("sparkles").to_owned();
                line = line.child(
                    div()
                        .id((SharedString::from(format!("{}-recipe", self.prefix)), idx))
                        .flex_1()
                        .min_w_0()
                        .p(px(SPACE_SM))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(crate::theme::row_border(cx))
                        .bg(crate::theme::row_surface(cx))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_XS))
                        .on_click(cx.listener(move |drawer, _, window, cx| drawer.draft(&prompt, window, cx)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SPACE_XS))
                                .child(
                                    Icon::empty()
                                        .path(format!("icons/{icon}.svg"))
                                        .size(px(14.))
                                        .text_color(crate::theme::icon_tone(cx)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(crate::theme::strong(cx))
                                        .child(label),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(FONT_CAPTION))
                                .line_height(px(LINE_CAPTION))
                                .text_color(crate::theme::quiet(cx))
                                .line_clamp(2)
                                .child(recipe["prompt"].as_str().unwrap_or_default().to_owned()),
                        ),
                );
            }
            if pair.len() == 1 {
                line = line.child(div().flex_1().min_w_0());
            }
            rows = rows.child(line);
        }
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(
                div()
                    .text_size(px(FONT_CAPTION))
                    .font_weight(FontWeight::BOLD)
                    .text_color(crate::theme::strong(cx))
                    .child(tr("ai.recipes")),
            )
            .child(rows)
    }

    fn sessions_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let sessions = self.model["sessions"].as_array().map(Vec::as_slice).unwrap_or_default();
        let active_id = self.model["sessionId"].as_str().unwrap_or_default().to_owned();
        let mut list = div()
            .id("ai-ws-sessions")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .p(px(SPACE_SM))
            .overflow_y_scroll();
        if sessions.is_empty() {
            list = list.child(
                div()
                    .px(px(SPACE_XS))
                    .py(px(SPACE_SM))
                    .text_size(px(FONT_CAPTION))
                    .text_color(crate::theme::quiet(cx))
                    .child(tr("ai.no_sessions")),
            );
        } else {
            for (idx, session) in sessions.iter().enumerate() {
                let sid = session["id"].as_str().unwrap_or_default().to_owned();
                let title = session["title"].as_str().unwrap_or_default().to_owned();
                let shown_at = session["shownAt"].as_str().unwrap_or_default().to_owned();
                let selected = sid == active_id;
                let pick = sid.clone();
                list = list.child(
                    div()
                        .id(("ai-session", idx))
                        .px(px(SPACE_SM))
                        .py(px(SPACE_XS))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |el| {
                            el.bg(crate::theme::badge_bg(cx))
                                .border_1()
                                .border_color(cx.theme().primary)
                        })
                        .when(!selected, |el| el.bg(crate::theme::row_surface(cx)))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .on_click(cx.listener(move |drawer, _, _, cx| {
                            drawer.act("select_chat", json!({"sessionId": pick}));
                            cx.notify();
                        }))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(FONT_BODY))
                                .font_weight(if selected { FontWeight::BOLD } else { FontWeight::NORMAL })
                                .text_color(crate::theme::strong(cx))
                                .child(title),
                        )
                        .when(!shown_at.is_empty(), |el| {
                            el.child(
                                div()
                                    .truncate()
                                    .text_size(px(FONT_CAPTION))
                                    .text_color(crate::theme::quiet(cx))
                                    .child(shown_at),
                            )
                        }),
                );
            }
        }
        div()
            .w(px(236.))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(cx.theme().border)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(SPACE_XS))
                    .px(px(SPACE_MD))
                    .h(px(40.))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_size(px(FONT_BODY))
                            .font_weight(FontWeight::BOLD)
                            .text_color(crate::theme::strong(cx))
                            .child(tr("ai.sessions")),
                    )
                    .child(
                        Button::new("ai-ws-new")
                            .ghost()
                            .small()
                            .icon(Icon::empty().path("icons/plus.svg"))
                            .tooltip(tr("ai.new_chat"))
                            .accessibility_label(tr("ai.new_chat"))
                            .on_click(cx.listener(|drawer, _, _, cx| {
                                drawer.act("new_chat", json!({"agentId": drawer.model["agentId"]}));
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
    }

    fn composer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.busy();
        let direct = self.model["mode"] == "direct";
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .mx(px(SPACE_MD))
            .mb(px(SPACE_MD))
            .p(px(SPACE_SM))
            .rounded(px(12.))
            .flex_shrink_0()
            .border_1()
            .bg(crate::theme::row_surface(cx))
            .border_color(cx.theme().border)
            .child(
                Textarea::new(&self.composer)
                    .aria_label(tr("ai.composer.placeholder"))
                    .appearance(false),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child({
                        // What happens to a change: a choice with its meaning, not a button that toggles.
                        let view = cx.entity().downgrade();
                        Button::new("ai-mode")
                            .ghost()
                            .small()
                            .icon(Icon::empty().path(if direct { "icons/zap.svg" } else { "icons/shield.svg" }))
                            .label(if direct {
                                tr("ai.mode.direct")
                            } else {
                                tr("ai.mode.ask")
                            })
                            .dropdown_caret(true)
                            .tooltip(if direct {
                                tr("ai.mode.direct_about")
                            } else {
                                tr("ai.mode.confirm_about")
                            })
                            // It sits at the foot of the bubble: the menu opens upward, inside it.
                            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                                let pick = |mode: &'static str, label: &'static str, about: &'static str, on: bool| {
                                    let view = view.clone();
                                    PopupMenuItem::element(move |_, cx| {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .max_w(px(260.))
                                            .child(div().font_weight(FontWeight::BOLD).child(label))
                                            .child(
                                                div()
                                                    .text_size(px(FONT_CAPTION))
                                                    .line_height(px(LINE_CAPTION))
                                                    .text_color(crate::theme::quiet(cx))
                                                    .child(about),
                                            )
                                    })
                                    .checked(on)
                                    .on_click(move |_, _, cx| {
                                        let _ = view.update(cx, |drawer, cx| {
                                            drawer.act("set_mode", json!({"mode": mode}));
                                            cx.notify();
                                        });
                                    })
                                };
                                menu.item(pick("confirm", tr("ai.mode.ask"), tr("ai.mode.confirm_about"), !direct))
                                    .item(pick("direct", tr("ai.mode.direct"), tr("ai.mode.direct_about"), direct))
                            })
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(FONT_CAPTION))
                            .text_color(crate::theme::quiet(cx))
                            .child(tr("ai.composer.hint")),
                    )
                    .child(if busy {
                        Button::new("ai-stop")
                            .h(px(CONTROL_HEIGHT))
                            .icon(Icon::empty().path("icons/square.svg"))
                            .w(px(CONTROL_HEIGHT))
                            .px_0()
                            .rounded(px(CONTROL_HEIGHT / 2.))
                            .accessibility_label(tr("ai.stop"))
                            .tooltip(tr("ai.stop"))
                            .on_click(cx.listener(|drawer, _, _, cx| {
                                drawer.act("stop", json!({}));
                                cx.notify();
                            }))
                    } else {
                        Button::new("ai-send")
                            .h(px(CONTROL_HEIGHT))
                            .primary()
                            .icon(Icon::empty().path("icons/arrow-up.svg"))
                            .w(px(CONTROL_HEIGHT))
                            .px_0()
                            .rounded(px(CONTROL_HEIGHT / 2.))
                            .accessibility_label(tr("ai.send"))
                            .tooltip(tr("ai.send"))
                            .disabled(self.sending)
                            .on_click(cx.listener(|drawer, _, window, cx| drawer.send(window, cx)))
                    }),
            )
    }
}

impl Render for AiDrawer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let timeline = self.model["timeline"].as_array().map(Vec::as_slice).unwrap_or_default();
        let ready = self.model.is_object();
        let no_agent = self.model["state"] == "no_agent";
        let mut body = div()
            .id(SharedString::from(format!("{}-timeline", self.prefix)))
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .p(px(SPACE_MD))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        if no_agent {
            body = body.child(super::notice::empty(
                "bot",
                tr("ai.empty.no_agent"),
                tr("ai.empty.no_agent_help"),
                cx,
            ));
        } else if timeline.is_empty() && ready {
            body = body.child(self.starters(cx));
            if !self.model["recipes"].as_array().is_none_or(Vec::is_empty) {
                if self.workspace {
                    body = body.child(self.recipes(cx));
                } else {
                    body = body.child(
                        div().flex().child(
                            Button::new("ai-open-recipes")
                                .ghost()
                                .small()
                                .icon(Icon::empty().path("icons/book-open.svg"))
                                .label(tr("ai.open_recipes"))
                                .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::OpenAiSettings), cx)),
                        ),
                    );
                }
            }
        }
        let last_answer = timeline.iter().rposition(|entry| entry["kind"] == "assistant");
        let order = reading_order(timeline);
        let routine = |entry: &Value| {
            matches!(
                (entry["kind"].as_str(), entry["state"].as_str()),
                (Some("tool"), Some("done")) | (Some("confirmation"), Some("approved"))
            )
        };
        let mut at = 0;
        while at < order.len() {
            // Finished calls in a row fold into one line; running, failed and waiting ones stay in view.
            let run = order[at..].iter().take_while(|&&i| routine(&timeline[i])).count();
            if run >= 2 {
                let first = order[at];
                let key = timeline[first]["id"].as_str().unwrap_or_default().to_owned();
                let open = self.open_runs.contains(&key);
                let calls = order[at..at + run]
                    .iter()
                    .filter(|&&i| timeline[i]["kind"] == "tool")
                    .count();
                body = body.child(self.tools_line(first, calls.max(1), &key, open, cx));
                if open {
                    for &i in &order[at..at + run] {
                        body = body.child(self.entry(i, &timeline[i], false, cx));
                    }
                }
                at += run;
                continue;
            }
            let i = order[at];
            body = body.child(self.entry(i, &timeline[i], Some(i) == last_answer, cx));
            at += 1;
        }
        if let Some(error) = self.model["error"].as_object() {
            let detail = error
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_SM))
                    .child(super::notice::warn("ai-error", &detail, cx))
                    .when(!self.busy(), |el| {
                        el.child(
                            div()
                                .flex()
                                .gap(px(SPACE_SM))
                                .child(
                                    Button::new("ai-retry")
                                        .small()
                                        .primary()
                                        .icon(Icon::empty().path("icons/rotate-ccw.svg"))
                                        .label(tr("ai.retry"))
                                        .disabled(self.sending)
                                        .on_click(cx.listener(|drawer, _, _, cx| drawer.again(false, cx))),
                                )
                                .child(
                                    Button::new("ai-continue")
                                        .small()
                                        .outline()
                                        .label(tr("ai.continue"))
                                        .disabled(self.sending)
                                        .on_click(cx.listener(|drawer, _, _, cx| drawer.again(true, cx))),
                                ),
                        )
                    }),
            );
        }
        body = body
            .when_some(self.notice.clone(), |el, notice| {
                el.child(super::notice::warn("ai-notice", &notice, cx))
            })
            .when_some(self.model["change"].as_object(), |el, change| {
                let target = change
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let undo = change.get("undo") == Some(&Value::Bool(true));
                let id = change.get("id").cloned().unwrap_or_default();
                el.child(
                    div()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .p(px(SPACE_SM))
                        .flex()
                        .items_center()
                        .gap(px(SPACE_SM))
                        .text_size(px(FONT_CAPTION))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(trf("ai.changed", &[("target", &target)])),
                        )
                        .child(
                            Button::new("ai-undo")
                                .small()
                                .label(tr("ai.tool.undo"))
                                .disabled(!undo)
                                .on_click(cx.listener(move |drawer, _, _, cx| {
                                    drawer.act("undo", json!({"changeId": id}));
                                    cx.notify();
                                })),
                        ),
                )
            });
        if self.workspace {
            let wide = f32::from(window.viewport_size().width) >= 860.;
            let chat_pane = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(body)
                .child(self.context_strip(cx))
                .child(self.composer(cx));
            return div()
                .id("ai-workspace")
                .test_support()
                .size_full()
                .flex()
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .overflow_hidden()
                .text_size(px(FONT_BODY))
                .line_height(px(LINE_BODY))
                .when(wide, |el| el.child(self.sessions_rail(cx)))
                .child(chat_pane);
        }
        div()
            .id("ai-drawer")
            .test_support()
            .role(Role::Complementary)
            .aria_label(tr("ai.ask"))
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .overflow_hidden()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_size(px(FONT_BODY))
            .line_height(px(LINE_BODY))
            .child(self.header(cx))
            .child(body)
            .child(self.context_strip(cx))
            .child(self.composer(cx))
            .capture_key_down(|event, window, cx| {
                if event.keystroke.key == "escape" && !window.has_active_dialog(cx) {
                    cx.stop_propagation();
                    window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{anchor, bubble_bounds, button_position, Press, BOTTOM, BUTTON, GAP, INSET};
    use gpui_kit::{point, px, size};

    #[test]
    fn each_answer_reads_after_what_its_turn_did() {
        let e = |kind: &str, turn: &str| serde_json::json!({"kind": kind, "turnId": turn});
        let timeline = [
            e("user", "t1"),
            e("assistant", "t1"),
            e("tool", "t1"),
            e("confirmation", "t1"),
            e("tool", "t1"),
            e("user", "t2"),
            e("assistant", "t2"),
            e("tool", "t2"),
        ];
        assert_eq!(super::reading_order(&timeline), [0, 2, 3, 4, 1, 5, 7, 6]);
        assert_eq!(super::reading_order(&timeline[..2]), [0, 1]);
    }

    #[test]
    fn a_five_pixel_move_commits_to_a_drag_even_if_the_pointer_returns() {
        let mut press = Press {
            pointer: point(px(30.), px(40.)),
            button: point(px(20.), px(20.)),
            dragged: false,
        };
        assert_eq!(press.moved(point(px(34.), px(42.))), None);
        assert_eq!(press.moved(point(px(33.), px(44.))), Some(point(px(23.), px(24.))));
        assert_eq!(press.moved(press.pointer), Some(press.button));
    }

    #[test]
    fn dragging_outside_the_window_and_resizing_keep_the_button_in_reach() {
        let wide = size(px(1280.), px(820.));
        let narrow = size(px(620.), px(760.));
        assert_eq!(button_position(None, wide), point(px(1216.), px(720.)));
        let start = point(px(962.), px(318.));
        let relative = anchor(start, wide);
        for viewport in [wide, narrow, wide] {
            let min = point(px(INSET), px(INSET));
            let max = point(
                viewport.width - px(INSET + BUTTON),
                viewport.height - px(BOTTOM + BUTTON),
            );
            for (p, expected) in [(point(px(-900.), px(-700.)), min), (point(px(4000.), px(5000.)), max)] {
                assert_eq!(button_position(Some(anchor(p, viewport)), viewport), expected);
            }
            let at = button_position(Some(relative), viewport);
            assert!((min.x..=max.x).contains(&at.x) && (min.y..=max.y).contains(&at.y));
            if viewport == wide {
                assert_eq!(at, start);
            }
        }
    }

    #[test]
    fn the_chat_clears_the_button_and_bottom_bar_at_every_corner_and_in_the_middle() {
        for viewport in [size(px(1280.), px(820.)), size(px(620.), px(760.))] {
            for rx in [0., 0.5, 1.] {
                for ry in [0., 0.5, 1.] {
                    let at = button_position(Some(point(rx, ry)), viewport);
                    let chat = bubble_bounds(at, viewport);
                    assert!(chat.left() >= px(INSET) && chat.right() <= viewport.width - px(INSET));
                    assert!(chat.top() >= px(INSET) && chat.bottom() <= viewport.height - px(BOTTOM));
                    assert!(
                        chat.right() <= at.x - px(GAP)
                            || chat.left() >= at.x + px(BUTTON + GAP)
                            || chat.bottom() <= at.y - px(GAP)
                            || chat.top() >= at.y + px(BUTTON + GAP)
                    );
                    if ry != 0.5 {
                        // Up to 480 by 680, leaving the button and the bottom bar clear.
                        let (w, h) = (f32::from(viewport.width), f32::from(viewport.height));
                        let want = size(px((w - 32.).clamp(300., 480.)), px((h - 180.).clamp(340., 680.)));
                        assert_eq!(chat.size, want);
                        if rx == 0. {
                            assert_eq!(chat.left(), at.x);
                        } else if rx == 1. {
                            assert_eq!(chat.right(), at.x + px(BUTTON));
                        }
                        if ry == 0. {
                            assert_eq!(chat.top(), at.y + px(BUTTON + GAP));
                        } else {
                            assert_eq!(chat.bottom(), at.y - px(GAP));
                        }
                    }
                }
            }
        }
    }
}
