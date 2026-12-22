//! History and the shared chat header.
use super::*;

impl AiDrawer {
    pub(super) fn header(&self, cx: &mut Context<Self>) -> Div {
        let status = &self.model["activity"];
        let state = launcher::status_color(status);
        let label = if state.is_some() {
            field(status, "text")
        } else {
            tr("ai.ask")
        };
        let detail = field(status, "detail");
        let hint = if detail.is_empty() {
            label.to_owned()
        } else {
            format!("{label}\n{detail}")
        };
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
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .pl(px(SPACE_XS))
                    .flex_1()
                    .min_w_0()
                    .tooltip(tip::tip(hint, true))
                    .child(if let Some(state) = state {
                        let (name, color) = health::appearance(state, cx);
                        icon(name).text_color(color)
                    } else {
                        icon("sparkles").text_color(crate::theme::icon_tone(cx))
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(label.to_owned()),
                    ),
            )
            .child(
                tool("ai-history", "history", tr("ai.sessions"))
                    .on_click(cx.listener(|drawer, _, window, cx| drawer.open(Menu::Chats, window, cx))),
            )
            .child(
                tool("ai-new", "plus", tr("ai.new_chat"))
                    .disabled(self.busy() || self.sending)
                    .on_click(cx.listener(|drawer, _, _, _| {
                        drawer.act("new_chat", json!({"agentId":drawer.model["agentId"]}))
                    })),
            )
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
}
