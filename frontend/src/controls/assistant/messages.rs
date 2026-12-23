//! User and assistant messages, their actions and the retained Markdown documents.
use super::*;
use gpui_kit::component::text::TextViewState;
use std::collections::HashMap;

// Two extra small buttons with a 2 px gap. Reserve the same width while streaming
// so text keeps its line breaks when the answer finishes or another turn starts.
const ACTIONS_WIDTH: f32 = 42.;

/// Only the current transcript owns documents. GPUI keeps parsed blocks and selection
/// when set_text appends a delta. Completed answers never go through the parser again.
#[derive(Default)]
pub(super) struct Answers(HashMap<String, Answer>);

struct Answer {
    state: Entity<TextViewState>,
    index: usize,
}

impl Answers {
    pub(super) fn sync(&mut self, old: &Value, model: &Value, cx: &mut App) {
        let before = items(old, "timeline");
        let entries = items(model, "timeline");
        for (index, entry) in entries.iter().enumerate().filter(|(_, e)| e["kind"] == "assistant") {
            let id = field(entry, "id");
            let text = field(entry, "markdown");
            if let Some(answer) = self.0.get_mut(id) {
                if before.get(answer.index).is_none_or(|e| e["markdown"] != text) {
                    answer.state.update(cx, |state, cx| state.set_text(text, cx));
                }
                answer.index = index;
            } else {
                let state = cx.new(|cx| TextViewState::markdown(text, cx));
                self.0.insert(id.to_owned(), Answer { state, index });
            }
        }
        self.0
            .retain(|id, answer| entries.get(answer.index).is_some_and(|e| e["id"] == id.as_str()));
    }
}

/// Whether the answer being written only grew. Its document asks for the redraw itself once the new words
/// are parsed, so redrawing the chat at the news would only show the old ones again.
pub(super) fn only_words(old: &Value, new: &Value) -> bool {
    /// Equal but for `except`, which `inner` compares.
    fn same(old: &Value, new: &Value, except: &[&str], inner: impl Fn(&str, &Value, &Value) -> bool) -> bool {
        let (Some(old), Some(new)) = (old.as_object(), new.as_object()) else {
            return old == new;
        };
        old.len() == new.len()
            && new.iter().all(|(key, now)| {
                old.get(key)
                    .is_some_and(|was| was == now || except.contains(&key.as_str()) && inner(key, was, now))
            })
    }
    let grew = |old: &Value, new: &Value| {
        same(old, new, &["markdown"], |_, was, now| {
            let (was, now) = (was.as_str().unwrap_or_default(), now.as_str().unwrap_or_default());
            new["kind"] == "assistant" && !was.is_empty() && now.starts_with(was)
        })
    };
    let (before, now) = (items(old, "timeline"), items(new, "timeline"));
    before != now
        && before.len() == now.len()
        && before.iter().zip(now).all(|(old, new)| grew(old, new))
        && same(old, new, &["rev", "timeline", "activity"], |key, was, now| {
            // The live line reads when the agent was last heard at each of its own beats.
            key != "activity"
                || same(was, now, &["live"], |_, was, now| {
                    same(was, now, &["heard"], |_, _, _| true)
                })
        })
}

impl AiDrawer {
    /// Puts words of the chat in the message box, quoted, to ask about them.
    fn quote(&mut self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        let quoted: Vec<String> = words.trim().lines().map(|line| format!("> {line}")).collect();
        self.draft(&format!("{}\n", quoted.join("\n")), window, cx);
    }

    /// Keep actions beside the text so hidden buttons never leave blank lines between turns.
    fn message_bar(&self, index: usize, text: &SharedString, user: bool, last: bool, cx: &mut Context<Self>) -> Div {
        let group = SharedString::from(format!("ai-msg-{index}"));
        let button = |n: usize, icon: &str, label: &'static str| {
            Button::new(("ai-msg-act", index * 4 + n))
                .ghost()
                .xsmall()
                .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                .tooltip(label)
                .accessibility_label(label)
        };
        let copy = text.clone();
        let mut bar = div()
            .flex()
            .flex_shrink_0()
            .w(px(ACTIONS_WIDTH))
            .gap(px(2.))
            .invisible()
            .group_hover(group, |style| style.visible())
            .keeps_presses()
            .child(button(0, "copy", tr("ai.copy")).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()));
            }));
        if user && !self.busy() {
            bar = bar.child(
                button(1, "pencil", tr("ai.edit"))
                    .on_click(cx.listener(move |drawer, _, window, cx| drawer.edit(index, window, cx))),
            );
        } else if last && !self.busy() {
            bar = bar.child(
                button(2, "rotate-ccw", tr("ai.retry")).on_click(cx.listener(|drawer, _, _, cx| drawer.again(cx))),
            );
        }
        bar
    }

    /// A message with its buttons and the same actions on a right click.
    fn with_actions(
        &self,
        index: usize,
        text: SharedString,
        user: bool,
        last: bool,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bar = self.message_bar(index, &text, user, last, cx);
        let view = cx.entity().downgrade();
        let retry = last && !user && !self.busy();
        let edits = user && !self.busy();
        div()
            .id(("ai-msg", index))
            .test_support()
            .group(SharedString::from(format!("ai-msg-{index}")))
            .flex()
            .items_start()
            .when(user, |row| row.flex_row_reverse().items_center())
            .gap(px(SPACE_XS))
            .w_full()
            .min_w_0()
            .child(body)
            .child(bar)
            .context_menu(move |menu, window, cx| {
                let item = |label: &'static str, icon: &str| {
                    PopupMenuItem::new(label).icon(Icon::empty().path(format!("icons/{icon}.svg")))
                };
                let copy = text.clone();
                // What is selected in the chat can be copied alone, or asked about.
                let picked = gpui_kit::base::TextSelection::selected_text(window, cx);
                let mut menu = menu;
                if !picked.trim().is_empty() {
                    let view = view.clone();
                    menu = menu.item(item(tr("ai.ask_about"), "quote").on_click(move |_, window, cx| {
                        let _ = view.update(cx, |drawer, cx| drawer.quote(&picked, window, cx));
                    }));
                }
                let mut menu = menu.item(item(tr("ai.copy"), "copy").on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()));
                }));
                if edits {
                    let view = view.clone();
                    menu = menu.item(item(tr("ai.edit"), "pencil").on_click(move |_, window, cx| {
                        let _ = view.update(cx, |drawer, cx| drawer.edit(index, window, cx));
                    }));
                } else if retry {
                    let view = view.clone();
                    menu = menu.item(item(tr("ai.retry"), "rotate-ccw").on_click(move |_, _, cx| {
                        let _ = view.update(cx, |drawer, cx| drawer.again(cx));
                    }));
                }
                menu
            })
            .into_any_element()
    }

    pub(super) fn entry(&self, index: usize, entry: &Value, last: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = format!("ai-entry-{index}");
        match entry["kind"].as_str().unwrap_or_default() {
            "user" => {
                let text = SharedString::from(field(entry, "text").to_owned());
                let words = div()
                    .id(SharedString::from(id.clone()))
                    .min_w_0()
                    .max_w_full()
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .rounded(px(16.))
                    .bg(crate::theme::badge_bg(cx))
                    .child(markdown::plain(&id, &text));
                let body = div()
                    .min_w_0()
                    .max_w(relative(0.85))
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(SPACE_XS))
                    .children(self.sent_files(index, items(entry, "files"), cx))
                    .child(words)
                    .into_any_element();
                self.with_actions(index, text, true, false, body, cx)
            }
            "assistant" => {
                let text = field(entry, "markdown");
                let streaming = entry["state"] == "streaming";
                let answer = div()
                    .id(SharedString::from(id.clone()))
                    .flex_1()
                    .min_w_0()
                    .border_l_2()
                    .border_color(if streaming {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .pl(px(SPACE_SM))
                    .child(markdown::retained(&self.answers.0[field(entry, "id")].state, cx))
                    .into_any_element();
                if streaming || text.is_empty() {
                    div()
                        .flex()
                        .w_full()
                        .pr(px(ACTIONS_WIDTH + SPACE_XS))
                        .child(answer)
                        .into_any_element()
                } else {
                    self.with_actions(index, text.to_owned().into(), false, last, answer, cx)
                }
            }
            // It went on by itself: a quiet line between what it did before and after.
            "note" => div()
                .id(SharedString::from(id))
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .text_size(px(FONT_CAPTION))
                .text_color(crate::theme::quiet(cx))
                .child(icon("rotate-ccw").size(px(12.)))
                .child(div().flex_1().min_w_0().child(field(entry, "text").to_owned()))
                .into_any_element(),
            "question" => self.answered(id, entry, cx),
            _ => self.tool_entry(index, id, entry, cx),
        }
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{json, Answers, Value};
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn streaming_keeps_finished_documents_and_drops_departed_ones(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
            let mut answers = Answers::default();
            let mut model = json!({"timeline":[
                {"kind":"assistant","id":"a","markdown":"Done"},
                {"kind":"assistant","id":"b","markdown":"Start"}
            ]});
            answers.sync(&Value::Null, &model, cx);
            let first = answers.0["a"].state.entity_id();
            let second = answers.0["b"].state.entity_id();
            let old = model.clone();
            model["timeline"][1]["markdown"] = "Start and finish".into();
            answers.sync(&old, &model, cx);
            assert_eq!(first, answers.0["a"].state.entity_id());
            assert_eq!(second, answers.0["b"].state.entity_id());
            answers.sync(&model, &Value::Null, cx);
            assert!(answers.0.is_empty());
        });
    }
}
