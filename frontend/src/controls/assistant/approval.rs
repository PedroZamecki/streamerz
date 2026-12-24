//! Review one operation at a time, without moving the draft or opening a dialog.
use super::*;

pub(super) fn pending(model: &Value) -> Option<&Value> {
    items(model, "timeline")
        .iter()
        .find(|e| e["kind"] == "confirmation" && e["state"] == "pending")
}

impl AiDrawer {
    pub fn inline_review(prompt: &Value) -> bool {
        prompt["kind"] == "report" && prompt["groups"][0]["inChat"] == true
    }

    pub(super) fn pending(&self) -> Option<&Value> {
        pending(&self.model)
    }

    /// The frame of what takes the message box's place while the assistant waits for an answer.
    pub(super) fn ask_card(&self, id: &'static str) -> Stateful<Div> {
        // Its parent has no height of its own to be a share of.
        let host = self.host_size.get().height;
        let most = if host > px(0.) {
            (host * 0.62).max(px(180.))
        } else {
            px(236.)
        };
        div()
            .id(id)
            .mx(px(SPACE_SM))
            .mb(px(SPACE_SM))
            .max_h(most)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .p(px(SPACE_SM))
            .rounded(px(12.))
            .border_1()
    }

    pub(super) fn stop_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("ai-stop-work")
            .small()
            .ghost()
            .label(tr("ai.stop"))
            .disabled(self.model["state"] == "stopping")
            .on_click(cx.listener(|drawer, _, _, _| drawer.stop()))
    }

    pub(super) fn stop(&self) {
        self.act("stop", json!({"sessionId": self.model["sessionId"]}));
    }

    /// Says no, with what to do instead when that was typed.
    pub(super) fn decline(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = self.pending().map(|entry| entry["promptId"].clone()) else {
            return;
        };
        if self.review.is_none() {
            self.act(
                "decline",
                json!({"promptId": prompt, "reason": self.instead.read(cx).value().trim()}),
            );
            self.review = Some(prompt);
            cx.notify();
        }
    }

    pub(super) fn approval(&self, entry: &Value, cx: &mut Context<Self>) -> impl IntoElement {
        let fields = items(entry, "fields");
        let long = fields.len() > 2
            || fields
                .iter()
                .any(|f| field(f, "value").len() > 55 || field(f, "value").contains('\n'));
        let mut details = div()
            .id("ai-details")
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::BOLD)
                    .child(field(entry, "operation").to_owned()),
            );
        for effect in items(entry, "effects").iter().filter_map(Value::as_str) {
            details = details.child(notice::note(effect, cx).flex_shrink_0());
        }
        if entry["reversible"] == false && !items(entry, "effects").iter().any(|v| v == tr("ai.tool.no_undo")) {
            details = details.child(notice::note(tr("ai.tool.no_undo"), cx).flex_shrink_0());
        }
        for (index, f) in fields
            .iter()
            .take(if self.expanded { usize::MAX } else { 2 })
            .enumerate()
        {
            let value = f["value"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| f["value"].to_string());
            details = details.child(div().flex_shrink_0().child(notice::note(field(f, "label"), cx)).child(
                if self.expanded {
                    markdown::plain(&format!("ai-field-{index}"), &value).into_any_element()
                } else {
                    div().line_clamp(2).child(value).into_any_element()
                },
            ));
        }
        let instead = !self.instead.read(cx).value().trim().is_empty();
        let answer = |id: &'static str, label: &'static str, always: bool| {
            let prompt = entry["promptId"].clone();
            Button::new(id)
                .small()
                .label(label)
                .disabled(self.review.is_some())
                .when(!always && !instead, |b| b.primary())
                .on_click(cx.listener(move |drawer, _, _, cx| {
                    if drawer.review.is_some() || drawer.pending().is_none_or(|e| e["promptId"] != prompt) {
                        return;
                    }
                    drawer.review = Some(prompt.clone());
                    drawer.act("allow", json!({"promptId":prompt,"always":always}));
                    cx.notify();
                }))
        };
        self.ask_card("ai-approval")
            .test_support()
            .border_color(crate::theme::health("attention", cx))
            .bg(crate::theme::row_surface(cx))
            .child(details)
            .when(long, |el| {
                el.child(
                    div().flex().flex_shrink_0().ml(px(-SPACE_SM)).child(
                        Button::new("ai-review-more")
                            .ghost()
                            .small()
                            .label(if self.expanded {
                                tr("ai.ui.less")
                            } else {
                                tr("ai.confirm.arguments")
                            })
                            .icon(icon(if self.expanded { "chevron-down" } else { "chevron-right" }))
                            .on_click(cx.listener(|drawer, _, _, cx| {
                                drawer.expanded = !drawer.expanded;
                                cx.notify();
                            })),
                    ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .flex_wrap()
                    .gap(px(SPACE_XS))
                    .child(answer("ai-allow", tr("ai.confirm.allow"), false))
                    .child(
                        div()
                            .id("ai-grant")
                            .test_support()
                            .child(answer("ai-always", tr("ai.ui.always"), true)),
                    )
                    .child(
                        Button::new("ai-decline")
                            .small()
                            .label(tr(if instead { "ai.instead.send" } else { "ai.tool.decline" }))
                            .when(instead, |b| b.primary())
                            .disabled(self.review.is_some())
                            .on_click(cx.listener(|drawer, _, _, cx| drawer.decline(cx))),
                    )
                    .child(div().flex_1())
                    .child(self.stop_button(cx)),
            )
            .child(
                div().flex_shrink_0().child(
                    Input::new(&self.instead)
                        .h(px(CONTROL_HEIGHT))
                        .disabled(self.review.is_some()),
                ),
            )
    }
}
