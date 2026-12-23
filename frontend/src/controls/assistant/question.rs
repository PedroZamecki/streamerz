//! What the agent asks the streamer: its questions with their answers to pick, in place of the message box.
use super::*;

/// The answers being given.
pub(super) struct Asking {
    entry: String,
    /// The options picked for each question.
    picks: Vec<Vec<usize>>,
    own: Vec<Entity<InputState>>,
    sent: bool,
    _typed: Vec<Subscription>,
}

pub(super) fn asked(model: &Value) -> Option<&Value> {
    items(model, "timeline")
        .iter()
        .rev()
        .find(|entry| entry["kind"] == "question" && entry["state"] == "pending")
}

/// One answer: the streamer's own words, else the picked options (a list when more than one may be).
fn answer(question: &Value, picked: &[usize], own: &str) -> Value {
    let own = own.trim();
    let label = |at: &usize| question["options"][*at]["label"].clone();
    if question["multiple"] == true {
        let mut all: Vec<Value> = picked.iter().map(label).collect();
        if !own.is_empty() {
            all.push(own.into());
        }
        return all.into();
    }
    if !own.is_empty() {
        return own.into();
    }
    picked.first().map_or_else(|| "".into(), label)
}

fn missing(answer: &Value) -> bool {
    answer.as_str().is_some_and(str::is_empty) || answer.as_array().is_some_and(Vec::is_empty)
}

/// An answer as the chat shows it.
fn said(answer: &Value) -> String {
    match answer {
        Value::Array(all) => all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        answer => answer.as_str().unwrap_or_default().to_owned(),
    }
}

impl AiDrawer {
    /// Follows the question of the model: a new one starts with no answers.
    pub(super) fn sync_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = asked(&self.model) else {
            self.asking = None;
            return;
        };
        let id = field(entry, "id").to_owned();
        if self.asking.as_ref().is_some_and(|asking| asking.entry == id) {
            return;
        }
        let count = items(entry, "questions").len();
        let own: Vec<_> = (0..count)
            .map(|_| cx.new(|cx| InputState::new(window, cx).placeholder(tr("ai.question.own"))))
            .collect();
        let typed = own
            .iter()
            .map(|input| {
                cx.subscribe_in(input, window, |drawer, _, event: &InputEvent, _, cx| match event {
                    InputEvent::PressEnter { .. } => drawer.answer(cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                })
            })
            .collect();
        self.asking = Some(Asking {
            entry: id,
            picks: vec![Vec::new(); count],
            own,
            sent: false,
            _typed: typed,
        });
    }

    fn answers_now(&self, cx: &App) -> Vec<Value> {
        let (Some(asking), Some(entry)) = (&self.asking, asked(&self.model)) else {
            return Vec::new();
        };
        items(entry, "questions")
            .iter()
            .zip(&asking.picks)
            .zip(&asking.own)
            .map(|((question, picked), own)| answer(question, picked, &own.read(cx).value()))
            .collect()
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let answers = self.answers_now(cx);
        if let Some(asking) = self.asking.as_mut().filter(|asking| !asking.sent) {
            if !answers.is_empty() && !answers.iter().any(missing) {
                asking.sent = true;
                let id = asking.entry.clone();
                self.act("answer", json!({"entryId": id, "answers": answers}));
                cx.notify();
            }
        }
    }

    /// The answer didn't reach the agent: it can be given again.
    pub(super) fn answer_failed(&mut self) {
        if let Some(asking) = &mut self.asking {
            asking.sent = false;
        }
    }

    fn pick(&mut self, question: usize, option: usize, cx: &mut Context<Self>) {
        let Some(entry) = asked(&self.model) else { return };
        let asks = items(entry, "questions");
        let multiple = asks[question]["multiple"] == true;
        let at_once = asks.len() == 1 && !multiple;
        let Some(asking) = self.asking.as_mut().filter(|asking| !asking.sent) else {
            return;
        };
        let picks = &mut asking.picks[question];
        if multiple {
            match picks.iter().position(|known| *known == option) {
                Some(at) => drop(picks.remove(at)),
                None => {
                    picks.push(option);
                    picks.sort_unstable();
                }
            }
        } else {
            *picks = vec![option];
        }
        // One question with one answer needs no second click, unless words were typed too.
        if at_once && asking.own[question].read(cx).value().trim().is_empty() {
            self.answer(cx);
        }
        cx.notify();
    }

    pub(super) fn question(&self, entry: &Value, cx: &mut Context<Self>) -> AnyElement {
        let Some(asking) = &self.asking else {
            return div().into_any_element();
        };
        let asks = items(entry, "questions");
        let title = match asks.len() {
            1 => tr("ai.question.title").to_owned(),
            n => trf("ai.question.titles", &[("count", &n.to_string())]),
        };
        let attention = crate::theme::health("attention", cx);
        let mut list = div()
            .id("ai-questions")
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD));
        for (n, question) in asks.iter().enumerate() {
            let multiple = question["multiple"] == true;
            let mut one = div().flex_shrink_0().flex().flex_col().gap(px(SPACE_XS)).child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(field(question, "question").to_owned()),
            );
            for (o, option) in items(question, "options").iter().enumerate() {
                let on = asking.picks[n].contains(&o);
                let mark = match (on, multiple) {
                    (true, _) => "circle-check",
                    (false, true) => "square",
                    (false, false) => "circle",
                };
                let about = field(option, "about");
                one = one.child(
                    div()
                        .id(("ai-option", n * 16 + o))
                        .test_support()
                        .role(if multiple { Role::CheckBox } else { Role::RadioButton })
                        .aria_label(field(option, "label").to_owned())
                        .aria_selected(on)
                        .flex()
                        .items_start()
                        .gap(px(SPACE_SM))
                        .px(px(SPACE_SM))
                        .py(px(6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(if on {
                            cx.theme().primary
                        } else {
                            crate::theme::row_border(cx)
                        })
                        .bg(cx.theme().background)
                        .when(!asking.sent, |row| {
                            row.cursor_pointer()
                                .hover(|row| row.bg(crate::theme::row_surface_hover(cx)))
                                .on_click(cx.listener(move |drawer, _, _, cx| drawer.pick(n, o, cx)))
                        })
                        .child(
                            div()
                                .h(px(LINE_BODY))
                                .flex()
                                .items_center()
                                .child(icon(mark).text_color(if on {
                                    cx.theme().primary
                                } else {
                                    crate::theme::icon_tone(cx)
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().child(field(option, "label").to_owned()))
                                .when(!about.is_empty(), |text| text.child(notice::note(about, cx))),
                        ),
                );
            }
            list = list.child(one.child(Input::new(&asking.own[n]).h(px(CONTROL_HEIGHT)).disabled(asking.sent)));
        }
        let ready = !self.answers_now(cx).iter().any(missing);
        self.ask_card("ai-question")
            .test_support()
            .border_color(attention)
            .bg(crate::theme::row_surface(cx))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .text_size(px(FONT_CAPTION))
                    .text_color(attention)
                    .child(icon("message-circle-question").text_color(attention))
                    .child(title),
            )
            .child(list)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap(px(SPACE_XS))
                    .child(
                        Button::new("ai-answer")
                            .small()
                            .primary()
                            .label(tr("ai.question.send"))
                            .disabled(asking.sent || !ready)
                            .on_click(cx.listener(|drawer, _, _, cx| drawer.answer(cx))),
                    )
                    .child(self.stop_button(cx)),
            )
            .into_any_element()
    }

    /// Questions that were answered, as part of the conversation.
    pub(super) fn answered(&self, id: String, entry: &Value, cx: &App) -> AnyElement {
        let answers = items(entry, "answers");
        div()
            .id(SharedString::from(id))
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .px(px(SPACE_MD))
            .py(px(SPACE_SM))
            .rounded(px(10.))
            .border_1()
            .border_color(crate::theme::row_border(cx))
            .children(items(entry, "questions").iter().enumerate().map(|(n, question)| {
                let answer = answers.get(n).map(said).unwrap_or_default();
                div()
                    .child(notice::note(field(question, "question"), cx))
                    .child(if answer.is_empty() {
                        div().child(notice::note(tr("ai.tool.stopped"), cx))
                    } else {
                        div().child(answer)
                    })
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{answer, json, missing, said};

    #[test]
    fn own_words_win_over_a_pick_and_join_several() {
        let mut question = json!({"options": [{"label": "Red"}, {"label": "Blue"}]});
        assert_eq!(answer(&question, &[1], " "), "Blue");
        assert_eq!(answer(&question, &[1], " Teal "), "Teal");
        assert!(missing(&answer(&question, &[], "")));
        question["multiple"] = true.into();
        assert_eq!(answer(&question, &[0, 1], "Teal"), json!(["Red", "Blue", "Teal"]));
        assert!(missing(&answer(&question, &[], "")));
        assert_eq!(said(&json!(["Red", "Teal"])), "Red, Teal");
    }
}
