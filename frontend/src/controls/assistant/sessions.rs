//! History and the shared chat header.
use super::*;

impl AiDrawer {
    /// Whether the chats have a column of their own beside the conversation.
    fn wide(&self) -> bool {
        self.workspace && self.host_size.get().width >= px(860.)
    }

    /// Looks for words in every chat. Titles are searched right here.
    pub(super) fn find_chats(&mut self, query: &str) {
        let query = query.trim();
        if query.chars().count() < 2 {
            self.found = Value::Null;
        } else {
            self.act("find_chats", json!({"query": query}));
        }
    }

    pub(super) fn header(&self, cx: &mut Context<Self>) -> Div {
        let chat = items(&self.model, "sessions")
            .iter()
            .find(|chat| chat["id"] == self.model["sessionId"]);
        let title = chat.map(|chat| field(chat, "title")).filter(|title| !title.is_empty());
        let title = title.unwrap_or(tr("ai.ask"));
        // The button's status is about the chat at work: another one has its own.
        let mut state = launcher::status_color(&self.model["activity"]).unwrap_or_default();
        let mut about = field(&self.model["activity"], "text");
        if chat.is_some_and(|chat| chat["state"] != "" || !self.model["workingId"].is_null()) {
            // What is typed is in sight right here.
            state = chat
                .filter(|chat| chat["state"] != "draft")
                .map(chat_tone)
                .unwrap_or_default();
            about = chat.map(|chat| field(chat, "stateText")).unwrap_or_default();
        }
        let hint = [title, about, field(&self.model["activity"], "detail")]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let wide = self.wide();
        div()
            .flex()
            .items_center()
            .px(px(SPACE_SM))
            .gap(px(SPACE_XS))
            .h(px(40.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .id("ai-status")
                    .test_support()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .pl(px(SPACE_XS))
                    .flex_1()
                    .min_w_0()
                    .tooltip(tip::tip(hint, true))
                    .child(if state.is_empty() {
                        icon("sparkles").text_color(crate::theme::icon_tone(cx))
                    } else {
                        let (name, color) = health::appearance(state, cx);
                        icon(name).text_color(color)
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(title.to_owned()),
                    ),
            )
            .when(!wide, |header| {
                header
                    .child(
                        tool("ai-history", "history", tr("ai.sessions"))
                            .on_click(cx.listener(|drawer, _, window, cx| drawer.open(Menu::Chats, window, cx))),
                    )
                    .child(self.new_chat("ai-new", cx))
            })
            .when(!self.workspace, |header| {
                header
                    .child(
                        tool("ai-expand", "maximize", tr("ai.expand"))
                            .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::OpenAiSettings), cx)),
                    )
                    .child(
                        tool("ai-close", "x", tr("dialogs.close"))
                            .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::ToggleAssistant), cx)),
                    )
            })
    }

    fn new_chat(&self, id: &'static str, cx: &mut Context<Self>) -> Button {
        // One without a message yet is new already.
        let fresh = self.model["sessionId"].is_null() || items(&self.model, "timeline").is_empty();
        tool(id, "plus", tr("ai.new_chat"))
            .disabled(fresh || self.sending)
            .on_click(cx.listener(|drawer, _, window, cx| drawer.go_to(None, window, cx)))
    }

    /// Whether the workspace sidebar of chats is shown.
    pub(super) fn has_side(&self) -> bool {
        self.search.is_some() && self.wide()
    }

    /// The chats beside the conversation, where there is room for them.
    pub(super) fn side(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let search = self.search.as_ref().filter(|_| self.wide())?;
        let query = search.read(cx).value();
        let chats = picker::choices(&self.model, Menu::Chats, &query, &Default::default(), &self.found);
        let none = chats.is_empty();
        let rows: Vec<_> = chats
            .into_iter()
            .enumerate()
            .map(|(index, chat)| self.choice_row(index, chat, Menu::Chats, None, cx))
            .collect();
        Some(
            div()
                .id("ai-side")
                .test_support()
                .w(px(250.))
                .h_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(SPACE_SM))
                .p(px(SPACE_SM))
                .border_r_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(24.))
                        .pl(px(SPACE_XS))
                        .child(div().flex_1().font_weight(FontWeight::BOLD).child(tr("ai.sessions")))
                        .child(self.new_chat("ai-new-side", cx)),
                )
                .child(Input::new(search).h(px(CONTROL_HEIGHT)))
                .child(
                    div()
                        .id("ai-side-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .when(none, |list| {
                            let none = if query.trim().is_empty() {
                                tr("ai.no_sessions")
                            } else {
                                tr("ai.ui.no_results")
                            };
                            list.child(div().px(px(SPACE_XS)).child(notice::note(none, cx)))
                        })
                        .children(rows),
                )
                .into_any_element(),
        )
    }
}

/// The colour of a chat's state on its row.
pub(super) fn chat_tone(chat: &Value) -> &'static str {
    match field(chat, "state") {
        "working" => "busy",
        "asking" | "held" => "attention",
        "failed" => "down",
        "waiting" | "queued" | "draft" => "standby",
        _ => "",
    }
}
