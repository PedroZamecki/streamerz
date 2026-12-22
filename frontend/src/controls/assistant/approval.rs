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
        let answer = |id: &'static str, label: &'static str, always: Option<bool>| {
            let prompt = entry["promptId"].clone();
            Button::new(id)
                .small()
                .label(label)
                .disabled(self.review.is_some())
                .when(always == Some(false), |b| b.primary())
                .on_click(cx.listener(move |drawer, _, _, cx| {
                    if drawer.review.is_some() || drawer.pending().is_none_or(|e| e["promptId"] != prompt) {
                        return;
                    }
                    drawer.review = Some(prompt.clone());
                    if let Some(always) = always {
                        drawer.act("allow", json!({"promptId":prompt,"always":always}));
                    } else {
                        drawer.act("decline", json!({"promptId":prompt}));
                    }
                    cx.notify();
                }))
        };
        div()
            .id("ai-approval")
            .test_support()
            .mx(px(SPACE_SM))
            .mb(px(SPACE_SM))
            .max_h(relative(0.62))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .p(px(SPACE_SM))
            .rounded(px(12.))
            .border_1()
            .border_color(crate::theme::health("attention", cx))
            .bg(crate::theme::row_surface(cx))
            .child(details)
            .when(long, |el| {
                el.child(
                    div().flex().flex_shrink_0().child(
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
                    .child(answer("ai-allow", tr("ai.confirm.allow"), Some(false)))
                    .child(div().id("ai-grant").test_support().child(answer(
                        "ai-always",
                        tr("ai.ui.always"),
                        Some(true),
                    )))
                    .child(answer("ai-decline", tr("ai.tool.decline"), None)),
            )
    }
}
