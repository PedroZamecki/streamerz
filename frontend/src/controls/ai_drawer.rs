//! The assistant drawer: a chat with an AI agent about the page that is open, beside the page (a
//! dialog-like panel over it in a narrow window). The core runs the agent and keeps the chat
//! (`ai_assistant`); this shows it and sends what is typed. It exists only while open.
use crate::i18n::{tr, trf};
use crate::send;
use crate::theme::{
    CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, FONT_SECTION_TITLE, LINE_BODY, LINE_CAPTION, SPACE_MD, SPACE_SM, SPACE_XS,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{InputEvent, Textarea, TextareaState},
    switch::Switch,
    ActiveTheme, Disableable, Icon, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};

/// What the drawer asks of the window.
pub enum DrawerEvent {
    Close,
    Expand,
}
impl EventEmitter<DrawerEvent> for AiDrawer {}

/// The drawer's width beside the page, by window width; None: it goes over the page.
pub fn width_for(viewport: f32) -> Option<f32> {
    if viewport >= 1024. {
        Some(380.)
    } else if viewport >= 860. {
        Some(320.)
    } else {
        None
    }
}

pub struct AiDrawer {
    model: Value,
    composer: Entity<TextareaState>,
    generation: u64,
    /// The page it talks about: its domain and view, as the window has them.
    origin: Value,
    /// Embedded full-page workspace on AI & MCP -> Assistant instead of side drawer.
    workspace: bool,
    /// Request id prefix so drawer and workspace never collide.
    prefix: &'static str,
    /// A send waits for its answer: the button is busy until then.
    sending: bool,
    notice: Option<String>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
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
        let composer = cx.new(|cx| TextareaState::new(window, cx).placeholder(tr("ai.composer.placeholder")));
        let subscriptions = vec![
            cx.subscribe_in(&composer, window, |drawer, _, event: &InputEvent, window, cx| {
                // Enter sends; Shift+Enter is a new line.
                if let InputEvent::PressEnter { secondary, shift } = event {
                    if !*shift && !*secondary {
                        drawer.send(window, cx);
                    }
                }
            }),
        ];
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
            _subscriptions: subscriptions,
        };
        drawer.read();
        drawer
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
            "view": {"origin": self.origin, "sessionId": self.model["sessionId"]},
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
                let draft = value["draft"]["text"]
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned);
                self.model = value;
                if let Some(text) = draft {
                    self.draft(&text, window, cx);
                    self.act("take_draft", json!({}));
                }
                self.scroll.scroll_to_bottom();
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
            if action == "send" {
                self.composer.update(cx, |input, cx| input.set_value("", window, cx));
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

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let agents = self.model["agents"].as_array().cloned().unwrap_or_default();
        let current = self.model["agentId"].as_str().unwrap_or_default().to_owned();
        let active_agent = agents.iter().find(|agent| agent["id"] == current.as_str());
        let name = active_agent
            .and_then(|agent| agent["name"].as_str())
            .unwrap_or(tr("ai.title"))
            .to_owned();
        let health_state = active_agent
            .and_then(|agent| agent["health"]["state"].as_str())
            .unwrap_or(if self.model["state"] == "no_agent" {
                "off"
            } else {
                "standby"
            });
        let health_tip = active_agent
            .and_then(|agent| agent["health"]["text"].as_str())
            .unwrap_or_default()
            .to_owned();
        let (health_icon, health_color) = super::health::appearance(health_state, cx);
        let picker = div()
            .id("ai-agent-status")
            .flex()
            .items_center()
            .gap(px(SPACE_XS))
            .max_w(px(150.))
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
            .h(px(40.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Icon::empty()
                    .path("icons/sparkles.svg")
                    .text_color(crate::theme::icon_tone(cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(FONT_SECTION_TITLE))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(tr("ai.title")),
            )
            .child(picker)
            .child(
                icon_button("ai-new", "square-pen", tr("ai.new_chat")).on_click(cx.listener(|drawer, _, _, cx| {
                    drawer.act("new_chat", json!({"agentId": drawer.model["agentId"]}));
                    cx.notify();
                })),
            )
            .child(
                icon_button("ai-expand", "maximize-2", tr("ai.expand"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DrawerEvent::Expand))),
            )
            .child(
                icon_button("ai-settings", "settings", tr("ai.settings")).on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(crate::OpenAiSettings), cx);
                }),
            )
            .child(
                icon_button("ai-close", "x", tr("dialogs.close"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DrawerEvent::Close))),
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
                    .ghost()
                    .small()
                    .label(tr("ai.inspect"))
                    .disabled(!on)
                    .on_click(cx.listener(|drawer, _, _, cx| {
                        drawer.act("inspect", json!({"origin": drawer.origin}));
                        cx.notify();
                    })),
            )
    }

    fn entry(&self, index: usize, entry: &Value, cx: &mut Context<Self>) -> AnyElement {
        let id = format!("ai-entry-{index}");
        match entry["kind"].as_str().unwrap_or_default() {
            "user" => div()
                .id(SharedString::from(id))
                .self_end()
                .max_w(relative(0.85))
                .px(px(SPACE_MD))
                .py(px(SPACE_SM))
                .rounded(cx.theme().radius)
                .bg(crate::theme::row_surface(cx))
                .child(entry["text"].as_str().unwrap_or_default().to_owned())
                .into_any_element(),
            "assistant" => {
                let text = entry["markdown"].as_str().unwrap_or_default().to_owned();
                let streaming = entry["state"] == "streaming";
                div()
                    .id(SharedString::from(id.clone()))
                    .w_full()
                    .min_w_0()
                    .child(if text.is_empty() && streaming {
                        div()
                            .text_color(crate::theme::quiet(cx))
                            .child(tr("ai.thinking"))
                            .into_any_element()
                    } else {
                        super::markdown::view(&id, text, cx).into_any_element()
                    })
                    .into_any_element()
            }
            kind => {
                // A tool call or a question about one: what, how it went, and what can be done.
                let health = &entry["health"];
                let state = health["state"].as_str().unwrap_or("standby").to_owned();
                let (icon, color) = super::health::appearance(&state, cx);
                let title = if kind == "confirmation" {
                    entry["operation"].as_str().unwrap_or_default().to_owned()
                } else {
                    entry["name"].as_str().unwrap_or_default().to_owned()
                };
                let detail = [
                    entry["argsSummary"].as_str(),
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
                    .rounded(cx.theme().radius)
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

    fn starters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let starters = self.model["starters"].as_array().cloned().unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(div().text_color(crate::theme::quiet(cx)).child(tr("ai.empty.title")))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(SPACE_SM))
                    .children(starters.into_iter().enumerate().map(|(index, starter)| {
                        let prompt = starter["prompt"].as_str().unwrap_or_default().to_owned();
                        let icon = starter["icon"].as_str().unwrap_or("sparkles").to_owned();
                        Button::new(("ai-starter", index))
                            .small()
                            .outline()
                            .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                            .label(starter["label"].as_str().unwrap_or_default().to_owned())
                            .on_click(cx.listener(move |drawer, _, window, cx| drawer.draft(&prompt, window, cx)))
                    })),
            )
    }

    fn recipes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let recipes = self.model["recipes"].as_array().cloned().unwrap_or_default();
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
        let sessions = self.model["sessions"].as_array().cloned().unwrap_or_default();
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
                            .icon(Icon::empty().path("icons/square-pen.svg"))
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
            .p(px(SPACE_MD))
            .flex_shrink_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .when_some(self.notice.clone(), |el, notice| {
                el.child(super::notice::warn("ai-notice", &notice, cx))
            })
            .when_some(self.model["change"].as_object().cloned(), |el, change| {
                let target = change
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let undo = change.get("undo") == Some(&Value::Bool(true));
                let id = change.get("id").cloned().unwrap_or_default();
                el.child(
                    div()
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
            })
            .child(
                Textarea::new(&self.composer)
                    .aria_label(tr("ai.composer.placeholder"))
                    .min_h(px(LINE_BODY * 3. + SPACE_SM * 2.))
                    .max_h(px(LINE_BODY * 8. + SPACE_SM * 2.)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(
                        Button::new("ai-mode")
                            .ghost()
                            .small()
                            .label(if direct {
                                tr("mcp.assistant.direct")
                            } else {
                                tr("mcp.assistant.ask")
                            })
                            .tooltip(tr("mcp.assistant.approval_about"))
                            .on_click(cx.listener(move |drawer, _, _, cx| {
                                drawer.act("set_mode", json!({"mode": if direct { "confirm" } else { "direct" }}));
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(if busy {
                        Button::new("ai-stop")
                            .h(px(CONTROL_HEIGHT))
                            .icon(Icon::empty().path("icons/square.svg"))
                            .label(tr("ai.stop"))
                            .on_click(cx.listener(|drawer, _, _, cx| {
                                drawer.act("stop", json!({}));
                                cx.notify();
                            }))
                    } else {
                        Button::new("ai-send")
                            .h(px(CONTROL_HEIGHT))
                            .primary()
                            .icon(Icon::empty().path("icons/send.svg"))
                            .label(tr("ai.send"))
                            .disabled(self.sending)
                            .on_click(cx.listener(|drawer, _, window, cx| drawer.send(window, cx)))
                    }),
            )
    }
}

impl Render for AiDrawer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let timeline = self.model["timeline"].as_array().cloned().unwrap_or_default();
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
            if self.workspace && !self.model["recipes"].as_array().is_none_or(Vec::is_empty) {
                body = body.child(self.recipes(cx));
            }
        }
        for (index, entry) in timeline.iter().enumerate() {
            body = body.child(self.entry(index, entry, cx));
        }
        if let Some(error) = self.model["error"].as_object() {
            let detail = error
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            body = body.child(super::notice::warn("ai-error", &detail, cx));
        }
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
            .aria_label(tr("ai.title"))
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
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(DrawerEvent::Close);
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_drawer_sits_beside_wide_pages_and_over_narrow_ones() {
        assert_eq!(super::width_for(1280.), Some(380.));
        assert_eq!(super::width_for(1024.), Some(380.));
        assert_eq!(super::width_for(900.), Some(320.));
        assert_eq!(super::width_for(860.), Some(320.));
        assert_eq!(super::width_for(859.), None);
    }
}
