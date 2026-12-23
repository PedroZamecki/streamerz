//! Conversation in reading order, with adjacent calls folded together.
use super::*;

// The core opens the tool before asking about it. Its original call id can belong
// to the provider, with the id used for approval stored separately in broker.
fn already_reported(previous: &[Value], entry: &Value) -> bool {
    let call = field(entry, "callId");
    !call.is_empty()
        && !field(entry, "turnId").is_empty()
        && previous
            .iter()
            .rev()
            .take_while(|e| e["turnId"] == entry["turnId"])
            .any(|e| e["kind"] == "tool" && (e["broker"] == call || e["callId"] == call))
}

/// What the chat shows, in order: all but a question about a call the call itself tells the end of, and the
/// call that asked the streamer something, which its questions tell.
fn reading_order(timeline: &[Value]) -> Vec<usize> {
    (0..timeline.len())
        .filter(|&at| {
            let entry = &timeline[at];
            if entry["kind"] == "tool" && entry["name"] == "ask_streamer" {
                return false;
            }
            entry["kind"] != "confirmation" || entry["state"] == "pending" || !already_reported(&timeline[..at], entry)
        })
        .collect()
}

fn tool_title(entry: &Value) -> &str {
    if entry["kind"] == "confirmation" {
        field(entry, "operation")
    } else {
        entry["title"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| field(entry, "name"))
    }
}

fn tool_detail(entry: &Value) -> &str {
    // Declines have a localized state already. Tool arguments and structured
    // results are wire data, which can also be truncated in this view.
    let result = field(entry, "resultSummary").trim();
    if (entry["state"] == "error" && entry["health"]["state"] == "standby") || result.starts_with(['{', '[']) {
        ""
    } else {
        result
    }
}

/// A call that is over and needs no look: it worked, or the agent went on after it failed.
fn settled(timeline: &[Value], index: usize) -> bool {
    let entry = &timeline[index];
    match (entry["kind"].as_str(), entry["state"].as_str()) {
        (Some("tool"), Some("done")) | (Some("confirmation"), Some("approved")) => true,
        (Some("tool"), Some("error" | "unknown" | "stopped")) => timeline
            .iter()
            .enumerate()
            .filter(|(_, e)| e["turnId"] == entry["turnId"])
            .any(|(i, e)| match e["kind"].as_str() {
                Some("tool") => i > index,
                Some("assistant") => i > index && e["state"] == "done" && !field(e, "markdown").is_empty(),
                _ => false,
            }),
        _ => false,
    }
}

/// What a folded group of calls says: how many, and how many of them didn't work.
fn group_label(calls: usize, failed: usize) -> String {
    let used = match calls {
        1 => tr("ai.tools.used_one").to_owned(),
        n => trf("ai.tools.used", &[("count", &n.to_string())]),
    };
    match failed {
        0 => used,
        1 => format!("{used}, {}", tr("ai.tools.failed_one")),
        n => format!("{used}, {}", trf("ai.tools.failed", &[("count", &n.to_string())])),
    }
}

impl AiDrawer {
    /// Opens or closes a step: what it was called with and what it answered are read when asked for.
    fn toggle_step(&mut self, id: &str, cx: &mut Context<Self>) {
        self.stay = true;
        if self.steps.remove(id).is_none() {
            self.steps.insert(id.to_owned(), Value::Null);
            self.act("step", json!({"sessionId": self.model["sessionId"], "entryId": id}));
        }
        cx.notify();
    }

    pub(super) fn step_read(&mut self, step: &Value, cx: &mut Context<Self>) {
        if let Some(known) = self.steps.get_mut(field(step, "entryId")) {
            *known = step.clone();
            self.stay = !self.following;
            cx.notify();
        }
    }

    /// What an open step was called with and what it answered.
    fn step_details(&self, id: &str, cx: &App) -> Option<AnyElement> {
        let step = self.steps.get(id)?;
        let block = |name: &str, label: &'static str, text: &str| {
            let text = text.trim();
            (!text.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(notice::note(label, cx))
                    .child(markdown::code(&format!("ai-step-{id}-{name}"), text, cx))
            })
        };
        if step.is_null() {
            return Some(notice::note(tr("ai.files.reading"), cx).into_any_element());
        }
        let args = match &step["args"] {
            Value::Object(args) if args.is_empty() => String::new(),
            Value::Array(args) if args.is_empty() => String::new(),
            Value::Null => String::new(),
            args => serde_json::to_string_pretty(args).unwrap_or_default(),
        };
        let result = field(step, "result");
        let pretty = serde_json::from_str::<Value>(result)
            .ok()
            .and_then(|value| serde_json::to_string_pretty(&value).ok());
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_XS))
                .children(block("args", tr("ai.step.sent"), &args))
                .children(block("result", tr("ai.step.got"), pretty.as_deref().unwrap_or(result)))
                .when(step["truncated"] == true, |el| {
                    el.child(notice::note(tr("ai.step.cut"), cx))
                })
                .into_any_element(),
        )
    }

    /// A call inside an open group: what it was and how it went, on one line. A click opens it.
    fn step(&self, index: usize, entry: &Value, cx: &mut Context<Self>) -> AnyElement {
        let id = field(entry, "id").to_owned();
        let opens = entry["kind"] == "tool" && !id.is_empty();
        let details = self.step_details(&id, cx);
        let state = entry["health"]["state"].as_str().unwrap_or("up");
        let (name, color) = health::appearance(state, cx);
        let detail = tool_detail(entry).to_owned();
        let title = tool_title(entry).to_owned();
        let tooltip = if detail.is_empty() {
            title.clone()
        } else {
            format!("{title}\n{detail}")
        };
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .pl(px(SPACE_MD))
            .text_size(px(FONT_CAPTION))
            .line_height(px(LINE_CAPTION))
            .child(
                div()
                    .id(("ai-step", index))
                    .test_support()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .px(px(SPACE_XS))
                    .py(px(2.))
                    .rounded(px(6.))
                    .role(Role::Button)
                    .aria_label(title.clone())
                    // Open, everything the tip says is right below.
                    .when(details.is_none(), |row| row.tooltip(tip::tip(tooltip, true)))
                    .when(opens, |row| {
                        row.cursor_pointer()
                            .hover(|row| row.bg(crate::theme::row_surface(cx)))
                            .on_click(cx.listener(move |drawer, _, _, cx| drawer.toggle_step(&id, cx)))
                    })
                    .child(icon(name).size(px(12.)).text_color(color))
                    .child(div().flex_1().min_w_0().truncate().child(title)),
            )
            .when(state != "up" && !detail.is_empty(), |step| {
                step.child(
                    div()
                        .pl(px(12. + SPACE_SM))
                        .text_color(crate::theme::quiet(cx))
                        .line_clamp(2)
                        .child(detail),
                )
            })
            .children(details.map(|details| div().pl(px(12. + SPACE_SM)).child(details)))
            .into_any_element()
    }

    pub(super) fn tool_entry(&self, index: usize, id: String, entry: &Value, cx: &mut Context<Self>) -> AnyElement {
        let step = field(entry, "id").to_owned();
        let opens = entry["kind"] == "tool" && !step.is_empty();
        let details = self.step_details(&step, cx);
        // A tool call or a question about one: what, how it went, and what can be done.
        let title = tool_title(entry).to_owned();
        let health = &entry["health"];
        let state = health["state"].as_str().unwrap_or(match entry["state"].as_str() {
            Some("pending") => "attention",
            Some("approved") => "up",
            _ => "standby",
        });
        let (icon, color) = health::appearance(state, cx);
        let detail = tool_detail(entry);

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
                    .id(("ai-call", index))
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .when(opens, |row| {
                        row.cursor_pointer()
                            .on_click(cx.listener(move |drawer, _, _, cx| drawer.toggle_step(&step, cx)))
                    })
                    .child(Icon::empty().path(format!("icons/{icon}.svg")).text_color(color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .line_clamp(2)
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
                        .child(detail.to_owned()),
                )
            })
            .children(details)
            .into_any_element()
    }

    /// One quiet line for finished tool calls in a row; a click shows or hides them.
    fn tools_line(&self, index: usize, label: String, key: &str, open: bool, cx: &mut Context<Self>) -> AnyElement {
        let key = key.to_owned();
        let (icon, color) = health::appearance("up", cx);
        div()
            .id(("ai-tools", index))
            .test_support()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .h(px(24.))
            .px(px(SPACE_XS))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(FONT_CAPTION))
            .text_color(crate::theme::quiet(cx))
            .hover(|style| style.bg(crate::theme::row_surface(cx)))
            .on_click(cx.listener(move |drawer, _, _, cx| {
                drawer.stay = true;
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
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(SPACE_SM))
                    .children(starters.take(3).enumerate().map(|(index, starter)| {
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
            .child(
                div().flex().child(
                    Button::new("ai-open-recipes")
                        .ghost()
                        .small()
                        .icon(icon("book-open"))
                        .label(tr("ai.open_recipes"))
                        .on_click(cx.listener(|drawer, _, window, cx| drawer.open(Menu::Recipes, window, cx))),
                ),
            )
    }

    /// Goes on with the last request where it was cut off.
    pub(super) fn go_on(&self, label: &'static str, primary: bool, cx: &mut Context<Self>) -> Button {
        Button::new("ai-retry")
            .small()
            .when(primary, |button| button.primary())
            .icon(Icon::empty().path("icons/rotate-ccw.svg"))
            .label(label)
            .disabled(self.sending)
            .on_click(cx.listener(|drawer, _, _, cx| drawer.again(cx)))
    }

    /// A chat that was cut off: what happened, when it goes on by itself, and going on or not right now.
    fn waiting(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let waiting = &self.model["waiting"];
        if !waiting.is_object() || self.busy() {
            return None;
        }
        let alone = waiting["at"].is_u64();
        let (icon, color) = health::appearance(if alone { "standby" } else { "attention" }, cx);
        let quiet = crate::theme::quiet(cx);
        let detail = field(waiting, "detail").to_owned();
        let mut when = field(waiting, "when").to_owned();
        if waiting["why"] == "limit" {
            when = format!("{when} {}", tr("ai.wait.switch"));
        }
        let text = field(waiting, "text").to_owned();
        Some(
            div()
                .id("ai-waiting")
                .test_support()
                .role(Role::Status)
                .aria_label(format!("{text}. {when}"))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(SPACE_SM))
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
                        .child(div().flex_1().min_w_0().font_weight(FontWeight::BOLD).child(text)),
                )
                .child(div().child(when))
                .when(!detail.is_empty(), |card| {
                    card.child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .line_height(px(LINE_CAPTION))
                            .text_color(quiet)
                            .line_clamp(3)
                            .child(detail),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(SPACE_SM))
                        .child(self.go_on(tr(if alone { "ai.wait.now" } else { "ai.continue" }), true, cx))
                        .when(alone, |row| {
                            row.child(
                                Button::new("ai-stop-waiting")
                                    .small()
                                    .outline()
                                    .label(tr("ai.wait.stop"))
                                    .on_click(cx.listener(|drawer, _, _, _| drawer.stop())),
                            )
                        }),
                )
                .into_any_element(),
        )
    }

    /// The chat's text keeps a width that reads well, however wide its page is.
    pub(super) fn column(&self, child: impl IntoElement) -> Div {
        div()
            .flex_shrink_0()
            .w_full()
            .when(self.workspace, |column| column.max_w(px(780.)).mx_auto())
            .child(child)
    }

    pub(super) fn timeline(&self, cx: &mut Context<Self>) -> AnyElement {
        let timeline = self.model["timeline"].as_array().map(Vec::as_slice).unwrap_or_default();
        let ready = self.model.is_object();
        let mut body = div().flex().flex_col().gap(px(SPACE_SM)).p(px(SPACE_MD));
        if self.model["state"] == "no_agent" {
            body = body.child(notice::empty(
                "bot",
                tr("ai.empty.no_agent"),
                tr("ai.empty.no_agent_help"),
                cx,
            ));
        } else if timeline.is_empty() && ready {
            body = body.child(self.starters(cx));
        }
        let last_answer = timeline.iter().rposition(|entry| entry["kind"] == "assistant");
        let order = reading_order(timeline);
        let mut at = 0;
        while at < order.len() {
            // Calls that are over fold into one line; a failure that ended things and a question stay in view.
            let run = order[at..].iter().take_while(|&&i| settled(timeline, i)).count();
            if run > 0 {
                let first = order[at];
                let key = timeline[first]["id"].as_str().unwrap_or_default().to_owned();
                let open = self.open_runs.contains(&key);
                let calls = || order[at..at + run].iter().filter(|&&i| timeline[i]["kind"] == "tool");
                let failed = calls().filter(|&&i| timeline[i]["state"] != "done").count();
                let label = group_label(calls().count().max(1), failed);
                body = body.child(self.tools_line(first, label, &key, open, cx));
                if open {
                    body = body.children(order[at..at + run].iter().map(|&i| self.step(i, &timeline[i], cx)));
                }
                at += run;
                continue;
            }
            let i = order[at];
            let entry = &timeline[i];
            at += 1;
            if entry["kind"] == "end" {
                body = body.child(self.ending(i, entry, at == order.len(), cx));
                continue;
            }
            // The approval itself sits on the composer, and what runs now is the live line's to say.
            let waiting = matches!(entry["state"].as_str(), Some("pending" | "running"))
                || (entry["kind"] == "assistant" && field(entry, "markdown").is_empty());
            if !waiting {
                body = body.child(self.entry(i, entry, Some(i) == last_answer, cx));
            }
        }
        let ended = timeline.last().is_some_and(|entry| entry["kind"] == "end");
        if let Some(detail) = self.model["error"]["detail"].as_str().filter(|_| !ended) {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_SM))
                    .child(notice::warn("ai-error", detail, cx))
                    .when(!self.busy() && !timeline.is_empty(), |el| {
                        el.child(div().flex().child(self.go_on(tr("ai.retry"), true, cx)))
                    }),
            );
        }
        body = body.children(self.waiting(cx));
        let reading_back = !self.following && !self.at_end(px(24.));
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id(SharedString::from(format!("{}-timeline", self.prefix)))
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    // Words arriving don't take the reader back down.
                    .on_scroll(cx.listener(|drawer, event: &ScrollEvent, _, cx| {
                        if drawer.following && event.delta.pixel_delta(px(LINE_BODY)).y > px(0.) {
                            drawer.stay = true;
                            cx.notify();
                        }
                    }))
                    .child(self.column(body)),
            )
            .child(
                div().absolute().inset_0().child(
                    Scrollbar::vertical(&self.scroll)
                        .id(SharedString::from(format!("{}-scrollbar", self.prefix)))
                        .mode(ScrollbarMode::Scrolling)
                        .viewport_from_layout(),
                ),
            )
            .when(reading_back, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(SPACE_SM))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div().keeps_presses().child(
                                Button::new("ai-jump")
                                    .small()
                                    .outline()
                                    .rounded(px(16.))
                                    .bg(cx.theme().background)
                                    .icon(icon("arrow-down"))
                                    .label(tr("ai.jump"))
                                    .on_click(cx.listener(|drawer, _, _, cx| {
                                        drawer.following = true;
                                        drawer.scroll.scroll_to_bottom();
                                        cx.notify();
                                    })),
                            ),
                        ),
                )
            })
            .into_any_element()
    }
}
#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn a_tool_and_its_answered_question_read_as_one_result() {
        let timeline = [
            json!({"kind":"tool","turnId":"a","callId":"1","state":"done"}),
            json!({"kind":"confirmation","turnId":"a","callId":"1","state":"approved"}),
            json!({"kind":"tool","turnId":"a","callId":"provider","broker":"2","state":"error"}),
            json!({"kind":"confirmation","turnId":"a","callId":"2","state":"declined"}),
            json!({"kind":"confirmation","turnId":"a","callId":"3","state":"declined"}),
            json!({"kind":"confirmation","turnId":"b","callId":"1","state":"approved"}),
        ];
        assert_eq!(super::reading_order(&timeline), [0, 2, 4, 5]);
    }

    #[test]
    fn a_failure_the_agent_moved_on_from_folds_and_the_last_one_stays() {
        let mut timeline = vec![
            json!({"kind":"assistant","turnId":"a","state":"done","markdown":"First I look"}),
            json!({"kind":"tool","turnId":"a","state":"error"}),
            json!({"kind":"tool","turnId":"a","state":"done"}),
            json!({"kind":"tool","turnId":"a","state":"error"}),
        ];
        let folded = |t: &[serde_json::Value]| (1..4).map(|i| super::settled(t, i)).collect::<Vec<_>>();
        assert_eq!(
            folded(&timeline),
            [true, true, false],
            "words before it don't settle it"
        );
        timeline.push(json!({"kind":"assistant","turnId":"a","state":"error","markdown":"Another way"}));
        assert!(!super::settled(&timeline, 3), "the turn itself failed there");
        timeline[4]["state"] = "done".into();
        assert_eq!(folded(&timeline), [true, true, true]);
        assert!(super::group_label(11, 2).starts_with(&super::group_label(11, 0)));
        assert_ne!(super::group_label(3, 1), super::group_label(3, 0));
    }

    #[test]
    fn tool_cards_prefer_the_readable_title_and_keep_failure_messages() {
        let mut entry = json!({"kind":"tool","state":"error","name":"tool","title":"Change title",
            "health":{"state":"standby"},"resultSummary":"declined by the streamer"});
        assert_eq!(super::tool_title(&entry), "Change title");
        assert_eq!(super::tool_detail(&entry), "");
        entry["title"] = "".into();
        entry["health"]["state"] = "down".into();
        entry["resultSummary"] = "No connection".into();
        assert_eq!(super::tool_title(&entry), "tool");
        assert_eq!(super::tool_detail(&entry), "No connection");
        entry["resultSummary"] = r#"{"data":"truncated..."#.into();
        assert_eq!(super::tool_detail(&entry), "");
    }

    #[test]
    fn words_and_calls_read_in_the_order_they_came() {
        let e = |kind: &str, turn: &str| serde_json::json!({"kind": kind, "turnId": turn});
        let timeline = [
            e("user", "t1"),
            e("assistant", "t1"),
            e("tool", "t1"),
            e("assistant", "t1"),
            e("note", "t2"),
        ];
        assert_eq!(super::reading_order(&timeline), [0, 1, 2, 3, 4]);
        assert!(!super::settled(&timeline, 4), "a note never folds with the calls");
    }
}
