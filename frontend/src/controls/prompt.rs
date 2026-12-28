//! Core prompts are ordinary in-window dialogs; the core owns their lifetime and answers.
use super::form::footer_button;
use super::slot::Slot;
use crate::theme::{CONTROL_HEIGHT, FONT_MICRO, LINE_MICRO, SPACE_SM, SPACE_XS};
use crate::{i18n::tr, send};
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, InputContentType, InputEvent, InputState},
    menu::{ContextMenuExt, PopupMenuItem},
    ActiveTheme, Disableable, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};

/// One chip of a notice's header. It wraps its words when they are longer than the row, never cut.
fn meta_pill(index: usize, text: String, cx: &App) -> impl IntoElement {
    div()
        .id(("prompt-chip", index))
        .test_support()
        .aria_label(text.clone())
        .max_w_full()
        .min_w_0()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(crate::theme::badge_bg(cx))
        .text_size(px(FONT_MICRO))
        .line_height(px(LINE_MICRO))
        .text_color(crate::theme::nav_foreground(cx))
        .child(text)
}

fn meta_header(meta: &[Value], cx: &App) -> impl IntoElement {
    let mut pills = Vec::new();
    let mut summary = Vec::new();
    let mut needs: Option<String> = None;
    for item in meta {
        let key = item["key"].as_str().unwrap_or_default();
        let value = item["value"].as_str().unwrap_or_default().trim();
        if value.is_empty() {
            continue;
        }
        match key {
            "Kind" => {
                let label = match value {
                    "trigger" => tr("help.kind.trigger").to_owned(),
                    "sub-action" => tr("help.kind.subaction").to_owned(),
                    other => other.to_owned(),
                };
                summary.push(label.clone());
                pills.push(meta_pill(pills.len(), label, cx));
            }
            "Category" => {
                let label = value.replace('/', " > ");
                summary.push(label.clone());
                pills.push(meta_pill(pills.len(), label, cx));
            }
            "Type" => {
                summary.push(value.to_owned());
                pills.push(meta_pill(pills.len(), value.to_owned(), cx));
            }
            "Code" => {
                let label = format!("#{value}");
                summary.push(label.clone());
                pills.push(meta_pill(pills.len(), label, cx));
            }
            "Needs" => {
                if !value.eq_ignore_ascii_case("nothing") {
                    needs = Some(value.to_owned());
                }
            }
            other => {
                let label = format!("{other}: {value}");
                summary.push(label.clone());
                pills.push(meta_pill(pills.len(), label, cx));
            }
        }
    }
    let needs = needs.map(|needs| format!("{}: {needs}", tr("help.needs")));
    summary.extend(needs.clone());
    div()
        .id("prompt-meta")
        .test_support()
        .role(Role::Group)
        .when(!summary.is_empty(), |el| el.aria_label(summary.join(", ")))
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(px(SPACE_SM))
        .pb(px(SPACE_SM))
        .border_b_1()
        .border_color(cx.theme().border)
        .when(!pills.is_empty(), |header| {
            header.child(div().flex().flex_wrap().gap(px(SPACE_XS)).children(pills))
        })
        .when_some(needs, |header, needs| header.child(super::notice::info(&needs, cx)))
}

pub struct Prompt {
    model: Value,
    input: Option<Entity<InputState>>,
    selected: Option<String>,
    pub pending: bool,
    pub error: Option<crate::error::StreamerzError>,
    buttons_view: Entity<Slot<Self>>,
    /// The input takes the focus at the first render, once the dialog is open.
    autofocus: bool,
}
impl Prompt {
    pub fn new(model: Value, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let needs_input = !matches!(
            model["kind"].as_str(),
            Some("selection" | "report" | "wait" | "notice" | "confirm" | "choice")
        );
        let input = needs_input.then(|| {
            let secret = model["kind"] == "secret";
            let input = cx.new(|cx| {
                let state = InputState::new(window, cx);
                if secret {
                    state.masked(true)
                } else {
                    state.default_value(model["text"].as_str().unwrap_or_default().to_owned())
                }
            });
            if secret {
                cx.subscribe(&input, |prompt, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) && prompt.error.take().is_some() {
                        cx.notify();
                    }
                })
                .detach();
            }
            input
        });
        Self {
            autofocus: input.is_some(),
            model,
            input,
            selected: None,
            pending: false,
            error: None,
            buttons_view: Slot::new(|prompt, _, cx| prompt.buttons(cx).into_any_element(), cx),
        }
    }
    pub fn answer(&mut self, value: Value, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let Some(id) = self.model["id"].as_u64() else {
            return;
        };
        send(json!({"request":"StreamerzAnswerPrompt", "promptId":id, "value":value, "id":format!("prompt:{id}")}));
        self.pending = true;
        self.error = None;
        cx.notify();
    }
    /// Opens the prompt as its dialog. Escape and the close button cancel it, Enter answers as its main
    /// button does, and either way the dialog stays until the core takes the answer.
    pub fn open(prompt: &Entity<Self>, title: String, window: &mut Window, cx: &mut App) {
        let model = &prompt.read(cx).model;
        let width = if model["kind"] == "selection"
            || model["kind"] == "report"
            || model["kind"] == "notice" && model["markdown"] == true
        {
            620.
        } else {
            448.
        };
        let prompt = prompt.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            super::dialog::shell(dialog, title.clone(), width, window, cx)
                .child(super::dialog::body(prompt.clone()))
                .footer(prompt.read(cx).buttons_view())
                .on_ok({
                    let prompt = prompt.clone();
                    move |_, _, cx| {
                        prompt.update(cx, |prompt, cx| prompt.accept(cx));
                        false
                    }
                })
                .on_cancel({
                    let prompt = prompt.clone();
                    move |_, _, cx| {
                        prompt.update(cx, |prompt, cx| prompt.cancel(cx));
                        false
                    }
                })
        });
    }
    /// Answers as the main button does. A wait has none, and a choice not yet made has nothing to say.
    fn accept(&mut self, cx: &mut Context<Self>) {
        let value = match self.model["kind"].as_str() {
            Some("wait") => return,
            Some("selection") if self.model["checklist"] == true => {
                let ids: Vec<_> = self.checked().map(|row| row["id"].clone()).collect();
                if ids.is_empty() {
                    return;
                }
                Value::Array(ids)
            }
            Some("selection") => Value::Bool(true),
            Some("secret") => {
                let Some(input) = &self.input else { return };
                let value = input.read(cx).value();
                if value.trim().is_empty() {
                    self.error = Some(crate::error::StreamerzError::validation(tr("dialogs.required")));
                    cx.notify();
                    return;
                }
                json!({"ticket":self.model["ticket"],"text":value.to_string()})
            }
            Some("report") if self.model["blocked"] == true => return,
            Some("report") => json!(self.model["yes"] != ""),
            // A confirm with no yes is only acknowledged, by its one button.
            Some("confirm") => json!(self.model["yes"].as_str().is_some_and(|yes| !yes.is_empty())),
            Some("choice") => match &self.selected {
                Some(selected) => json!(selected),
                None => return,
            },
            // A notice is only acknowledged: it has no box to read.
            Some("notice") => Value::Null,
            _ => json!(self
                .input
                .as_ref()
                .map(|input| input.read(cx).value().to_string())
                .unwrap_or_default()),
        };
        self.answer(value, cx);
    }
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.answer(
            if matches!(self.model["kind"].as_str(), Some("confirm" | "report")) {
                json!(false)
            } else {
                Value::Null
            },
            cx,
        );
    }
}
impl Render for Prompt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let waiting = self.model["kind"] == "wait";
        let notice = self.model["kind"] == "notice";
        let confirm = self.model["kind"] == "confirm";
        let choice = self.model["kind"] == "choice";
        if std::mem::take(&mut self.autofocus) {
            if let Some(input) = &self.input {
                input.update(cx, |input, cx| input.focus(window, cx));
            }
        }
        let mut body = div().w_full().min_w_0().flex().flex_col().gap(px(SPACE_SM));
        if let Some(err) = &self.error {
            body = body.child(super::notice::error(err, cx));
        }
        if self.model["kind"] == "report" {
            body = body.child(self.report(cx));
        } else if self.model["kind"] == "selection" {
            body = body.child(self.selection(cx));
        } else if confirm || waiting || notice {
            let text = self.model["text"].as_str().unwrap_or_default().to_owned();
            if notice && self.model["markdown"] == true {
                if let Some(meta) = self.model["meta"].as_array().filter(|m| !m.is_empty()) {
                    body = body.child(meta_header(meta, cx));
                }
                body = body.child(
                    div()
                        .id("prompt-markdown")
                        .test_support()
                        .role(Role::Document)
                        .when(!text.trim().is_empty(), |el| el.aria_label(text.clone()))
                        .w_full()
                        .min_w_0()
                        .child(super::markdown::view("prompt-markdown", text, cx)),
                );
            } else {
                body = body.child(text);
            }
            // A device login also offers its page and its code.
            if waiting && (self.model["link"].is_string() || self.model["copy"].is_string()) {
                let (link, code) = (
                    self.model["link"].as_str().map(str::to_owned),
                    self.model["copy"].as_str().map(str::to_owned),
                );
                body = body.child(
                    div()
                        .flex()
                        .gap(px(SPACE_SM))
                        .when_some(link, |row, link| {
                            row.child(
                                Button::new("prompt-open-link")
                                    .h(px(CONTROL_HEIGHT))
                                    .label(tr("btn.open_browser"))
                                    .on_click(move |_, _, cx| cx.open_url(&link)),
                            )
                        })
                        .when_some(code, |row, code| {
                            row.child(
                                Button::new("prompt-copy-code")
                                    .h(px(CONTROL_HEIGHT))
                                    .label(tr("btn.copy_code"))
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()))
                                    }),
                            )
                        }),
                );
            }
        } else if choice {
            for (index, option) in self.model["options"].as_array().into_iter().flatten().enumerate() {
                let id = option["id"].as_str().unwrap_or_default().to_owned();
                let selected = self.selected.as_ref() == Some(&id);
                let focused = id.clone();
                body = body.child(
                    div()
                        .flex()
                        .flex_col()
                        // Enter on a focused option picks it first, so it never answers with another one.
                        .on_action(cx.listener(move |prompt, _: &Confirm, _, cx| {
                            if prompt.selected.as_ref() == Some(&focused) {
                                prompt.accept(cx);
                            } else {
                                prompt.selected = Some(focused.clone());
                                cx.notify();
                            }
                        }))
                        .child(
                            Button::new(("prompt-choice", index))
                                .h(px(CONTROL_HEIGHT))
                                .label(option["label"].as_str().unwrap_or_default().to_owned())
                                .disabled(self.pending)
                                .when(selected, |button| button.primary())
                                .on_click(cx.listener(move |prompt, _, _, cx| {
                                    prompt.selected = Some(id.clone());
                                    cx.notify();
                                })),
                        ),
                );
            }
        } else if let Some(input) = &self.input {
            let label = self.model["prompt"].as_str().unwrap_or_default().to_owned();
            // Leave room for the focus outline inside the scrolling body.
            body = body.p(px(SPACE_XS)).child(label.clone()).child(
                Input::new(input)
                    .small()
                    .min_h(px(CONTROL_HEIGHT))
                    .aria_label(label)
                    .when(self.model["kind"] == "secret", |input| {
                        input.content_type(InputContentType::Password)
                    })
                    .disabled(self.pending),
            );
        }
        div()
            .id("prompt-form")
            .test_support()
            .w_full()
            .min_w_0()
            .max_h(px(super::dialog::fit_height(180., 160., 620., window)))
            .overflow_y_scroll()
            .child(body)
    }
}

impl Prompt {
    fn checked(&self) -> impl Iterator<Item = &Value> {
        self.model["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["checked"] == true && row["disabled"] != true)
    }

    fn selection(&self, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(SPACE_SM)).w_full().min_w_0();
        if let Some(text) = self.model["text"].as_str().filter(|s| !s.is_empty()) {
            body = body.child(super::notice::info(text, cx));
        }
        for (i, row) in self.model["rows"].as_array().into_iter().flatten().enumerate() {
            let label = row["label"].as_str().unwrap_or_default().to_owned();
            let detail = row["detail"].as_str().unwrap_or_default();
            let line = div()
                .flex()
                .items_center()
                .min_h(px(CONTROL_HEIGHT))
                .gap(px(SPACE_SM))
                .flex_shrink_0();
            if let Some(checked) = row["checked"].as_bool() {
                body = body.child(
                    line.justify_between()
                        .child(
                            Checkbox::new(("prompt-check", i))
                                .small()
                                .label(label)
                                .checked(checked)
                                .disabled(self.pending || row["disabled"] == true)
                                .on_click(cx.listener(move |prompt, checked: &bool, _, cx| {
                                    prompt.model["rows"][i]["checked"] = (*checked).into();
                                    cx.notify();
                                })),
                        )
                        .child(div().text_color(crate::theme::quiet(cx)).child(detail.to_owned())),
                );
                continue;
            }
            let specs = row["buttons"].as_array().cloned().unwrap_or_default();
            let owner = cx.entity().downgrade();
            let mut line = line.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(label)
                    .child(super::notice::note(detail, cx)),
            );
            for (j, spec) in specs.iter().enumerate() {
                let id = spec["id"].clone();
                let name = spec["label"].as_str().unwrap_or_default().to_owned();
                let button = Button::new(SharedString::from(format!("prompt-row-{i}-{j}")))
                    .h(px(CONTROL_HEIGHT))
                    .accessibility_label(name.clone())
                    .tooltip(name)
                    .disabled(self.pending)
                    .on_click(cx.listener(move |prompt, _, _, cx| prompt.answer(id.clone(), cx)));
                line = line.child(super::body::with_body(button, spec["icon"].as_str(), None, cx));
            }
            body = body.child(
                line.id(("prompt-row", i))
                    .test_support()
                    .role(Role::Group)
                    .aria_label(row["label"].as_str().unwrap_or_default().to_owned())
                    .context_menu(move |mut menu, _, _| {
                        for spec in &specs {
                            let (id, owner) = (spec["id"].clone(), owner.clone());
                            let icon = spec["icon"].as_str().unwrap_or_default();
                            menu = menu.item(
                                PopupMenuItem::new(spec["label"].as_str().unwrap_or_default().to_owned())
                                    .icon(gpui_kit::component::Icon::empty().path(format!("icons/{icon}.svg")))
                                    .on_click(move |_, _, cx| {
                                        let _ = owner.update(cx, |prompt, cx| prompt.answer(id.clone(), cx));
                                    }),
                            );
                        }
                        menu
                    }),
            );
        }
        body
    }

    /// Read-only groups of results, with optional steps the user can mark off.
    fn report(&self, cx: &mut Context<Self>) -> Div {
        use crate::theme::*;
        let mut report = div().flex().flex_col().gap(px(SECTION_GAP)).w_full().min_w_0();
        if let Some(text) = self.model["text"].as_str().filter(|text| !text.is_empty()) {
            report = report.child(super::notice::info(text, cx));
        }
        for (g, group) in self.model["groups"].as_array().into_iter().flatten().enumerate() {
            let mut block = div().flex().flex_col().flex_shrink_0().gap(px(SPACE_XS)).child(
                div()
                    .text_size(px(FONT_SECTION_TITLE))
                    .line_height(px(LINE_SECTION_TITLE))
                    .text_color(strong(cx))
                    .font_weight(FontWeight::BOLD)
                    .child(group["title"].as_str().unwrap_or_default().to_owned()),
            );
            for (r, row) in group["rows"].as_array().into_iter().flatten().enumerate() {
                let label = row["label"].as_str().unwrap_or_default().to_owned();
                if let Some(checked) = row["checked"].as_bool() {
                    block = block.child(
                        Checkbox::new(SharedString::from(format!("step-{g}-{r}")))
                            .small()
                            .label(label)
                            .checked(checked)
                            .on_click(cx.listener(move |prompt, checked: &bool, _, cx| {
                                prompt.model["groups"][g]["rows"][r]["checked"] = (*checked).into();
                                cx.notify();
                            })),
                    );
                    continue;
                }
                let detail = row["detail"].as_str().unwrap_or_default();
                let (icon, color) = super::health::appearance(row["health"].as_str().unwrap_or_default(), cx);
                let icon = row["icon"].as_str().unwrap_or(icon);
                let line = div()
                    .flex()
                    .items_center()
                    .min_h(px(CONTROL_HEIGHT))
                    .gap(px(SPACE_SM))
                    .child(
                        gpui_kit::component::Icon::empty()
                            .path(format!("icons/{icon}.svg"))
                            .size(px(SPACE_LG))
                            .text_color(if row["icon"].is_string() { quiet(cx) } else { color }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(!detail.is_empty() || row["icon"].is_string(), |cell| cell.truncate())
                            .id(SharedString::from(format!("report-label-{g}-{r}")))
                            .test_support()
                            .aria_label(label.clone())
                            .tooltip(super::tip::tip(label.clone(), false))
                            .child(label),
                    )
                    .when(!detail.is_empty(), |line| {
                        line.child(
                            div()
                                .max_w(relative(0.55))
                                .truncate()
                                .id(SharedString::from(format!("report-detail-{g}-{r}")))
                                .test_support()
                                .aria_label(detail.to_owned())
                                .tooltip(super::tip::tip(detail.to_owned(), false))
                                .text_size(px(FONT_CAPTION))
                                .line_height(px(LINE_CAPTION))
                                .text_color(quiet(cx))
                                .child(detail.to_owned()),
                        )
                    });
                block = block.child(line);
            }
            report = report.child(block);
        }
        report
    }

    /// The prompt's buttons, for its dialog's footer.
    pub fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let waiting = self.model["kind"] == "wait";
        let report = self.model["kind"] == "report";
        let notice = self.model["kind"] == "notice" || report && self.model["yes"] == "";
        let confirm = self.model["kind"] == "confirm";
        let choice = self.model["kind"] == "choice";
        let no = if confirm {
            self.model["no"].as_str().unwrap_or_default()
        } else {
            tr("dialogs.cancel")
        };
        let yes = if report && notice {
            tr("dialogs.close")
        } else if confirm || report || self.model["kind"] == "selection" {
            self.model["yes"].as_str().unwrap_or_default()
        } else {
            tr("dialogs.ok")
        };
        // A confirm with no yes is only acknowledged: its one button (OK) is the main one.
        let only_no = confirm && yes.is_empty();
        let cancel = (!notice).then(|| {
            let button = Button::new("cancel-prompt")
                .h(px(CONTROL_HEIGHT))
                .label(no.to_owned())
                .when(only_no, |button| button.primary())
                .disabled(self.pending);
            footer_button(button, cx, |prompt: &mut Self, _, cx| prompt.cancel(cx))
        });
        let answer = (!waiting && !only_no).then(|| {
            let button = Button::new("answer-prompt")
                .h(px(CONTROL_HEIGHT))
                .primary()
                .label(yes.to_owned())
                .disabled(
                    self.pending
                        || self.model["blocked"] == true
                        || choice && self.selected.is_none()
                        || self.model["checklist"] == true && self.checked().next().is_none(),
                );
            footer_button(button, cx, |prompt: &mut Self, _, cx| prompt.accept(cx))
        });
        let right = div().flex().gap(px(SPACE_SM)).children(cancel).children(answer);
        super::dialog::footer(None, right, cx)
    }

    /// The buttons as their own view, for a dialog's footer slot.
    pub fn buttons_view(&self) -> Entity<Slot<Self>> {
        self.buttons_view.clone()
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::Prompt;
    use gpui_kit::component::WindowExt;
    use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
    use gpui_kit::{
        div, px, size, AppContext, Bounds, Entity, Focusable, IntoElement, ParentElement, Render, Styled,
        TestAppContext, Window, WindowBounds, WindowOptions,
    };
    use serde_json::json;

    struct PromptHost(Entity<Prompt>);
    impl Render for PromptHost {
        fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .p_4()
                .flex()
                .flex_col()
                .child(self.0.clone())
                .child(self.0.read(cx).buttons_view())
        }
    }

    fn open_prompt(
        model: serde_json::Value,
        cx: &mut TestAppContext,
    ) -> (gpui_kit::WindowHandle<gpui_kit::base::Root>, Entity<Prompt>) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<Prompt>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let s = slot.clone();
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(540.), px(480.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let prompt = cx.new(|cx| Prompt::new(model, window, cx));
                    *s.borrow_mut() = Some(prompt.clone());
                    cx.new(|_| PromptHost(prompt))
                },
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let prompt = slot.borrow().clone().expect("prompt created");
        (window, prompt)
    }

    #[gpui_kit::test]
    fn choice_prompt_skips_input_allocation_and_updates_footer_when_selected(cx: &mut TestAppContext) {
        let model = json!({
            "id": 7,
            "kind": "choice",
            "title": "Choose broadcast",
            "options": [
                {"id": "b1", "label": "Main Stream"},
                {"id": "b2", "label": "Test Stream"}
            ]
        });
        let (window, prompt) = open_prompt(model, cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(prompt.read(cx).input.is_none());
            assert!(!prompt.read(cx).pending);
            // OK starts disabled until an option is picked.
            window.click("answer-prompt", cx);
            assert!(!prompt.read(cx).pending);

            window.click(("prompt-choice", 1usize), cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(prompt.read(cx).selected.as_deref(), Some("b2"));
            window.click("answer-prompt", cx);
            assert!(prompt.read(cx).pending);
            // A second answer while pending is ignored.
            prompt.update(cx, |prompt, cx| prompt.cancel(cx));
            assert!(prompt.read(cx).pending);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn prompt_without_id_refuses_to_send_and_notice_markdown_renders_meta(cx: &mut TestAppContext) {
        let missing_id = json!({
            "kind": "confirm",
            "text": "Proceed?",
            "yes": "Yes",
            "no": "No"
        });
        let (window, prompt) = open_prompt(missing_id, cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(prompt.read(cx).input.is_none());
            prompt.update(cx, |prompt, cx| prompt.answer(json!(true), cx));
            assert!(!prompt.read(cx).pending);
        })
        .unwrap();

        let notice = json!({
            "id": 42,
            "kind": "notice",
            "title": "Help",
            "text": "Details here.",
            "markdown": true,
            "meta": [
                {"key": "Kind", "value": "trigger"},
                {"key": "Category", "value": "Twitch/Channel"},
                {"key": "Code", "value": "101"},
                {"key": "Needs", "value": "Twitch login"}
            ]
        });
        let (window, prompt) = open_prompt(notice, cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(prompt.read(cx).input.is_none());
            let meta = window.find_by_label("help.kind.trigger, Twitch > Channel, #101, help.needs: Twitch login");
            assert_eq!(
                meta.label(),
                Some("help.kind.trigger, Twitch > Channel, #101, help.needs: Twitch login")
            );
        })
        .unwrap();
    }

    /// A header chip longer than the dialog wraps inside it: none of its words are cut off.
    #[gpui_kit::test]
    fn a_long_chip_wraps_inside_the_header(cx: &mut TestAppContext) {
        let long = "a key nobody words yet ".repeat(30);
        let notice = json!({
            "id": 43,
            "kind": "notice",
            "title": "Help",
            "text": "Details.",
            "markdown": true,
            "meta": [{"key": "Code", "value": "1"}, {"key": "Other", "value": long}]
        });
        let (window, _) = open_prompt(notice, cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let header = window.find_by_label(&format!("#1, Other: {}", long.trim())).bounds();
            let short = window.find_by_label("#1").bounds();
            let chip = window.find_by_label(&format!("Other: {}", long.trim())).bounds();
            assert!(chip.right() <= header.right(), "{chip:?} leaves {header:?}");
            assert!(chip.size.height > short.size.height, "{chip:?} stays on one line");
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn input_prompt_allocates_input_and_answers_once(cx: &mut TestAppContext) {
        let model = json!({
            "id": 9,
            "kind": "input",
            "title": "Rename",
            "prompt": "New name",
            "text": "Initial"
        });
        let (window, prompt) = open_prompt(model, cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(prompt.read(cx).input.is_some());
            window.click("answer-prompt", cx);
            assert!(prompt.read(cx).pending);
        })
        .unwrap();
    }

    /// A prompt in its dialog, opened as the app opens it, over a notice drawn on the page.
    fn open_in_dialog(
        model: serde_json::Value,
        cx: &mut TestAppContext,
    ) -> (gpui_kit::WindowHandle<gpui_kit::base::Root>, Entity<Prompt>) {
        let (window, _) = open_prompt(json!({"id": 1, "kind": "notice", "text": "Behind"}), cx);
        let prompt = cx
            .update_window(window.into(), |_, window, cx| {
                let prompt = cx.new(|cx| Prompt::new(model, window, cx));
                Prompt::open(&prompt, "Question".into(), window, cx);
                prompt
            })
            .unwrap();
        settle(window, cx);
        (window, prompt)
    }

    fn settle(window: gpui_kit::WindowHandle<gpui_kit::base::Root>, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
    }

    fn press(key: &str, window: gpui_kit::WindowHandle<gpui_kit::base::Root>, cx: &mut TestAppContext) {
        cx.update_window(window.into(), |_, window, cx| {
            window.key_down(key, false, cx);
            window.key_up(key, cx);
        })
        .unwrap();
        settle(window, cx);
    }

    fn tab_to(
        id: impl Into<gpui_kit::ElementId>,
        window: gpui_kit::WindowHandle<gpui_kit::base::Root>,
        cx: &mut TestAppContext,
    ) {
        let id = id.into();
        for _ in 0..12 {
            press("tab", window, cx);
            let there = cx
                .update_window(window.into(), |_, window, _| window.find(id.clone()).focused())
                .unwrap();
            if there == Some(true) {
                return;
            }
        }
        panic!("Tab never reached {id:?}");
    }

    /// Whether the prompt has answered, with its dialog still there for the core to close.
    fn answered(
        prompt: &Entity<Prompt>,
        window: gpui_kit::WindowHandle<gpui_kit::base::Root>,
        cx: &mut TestAppContext,
    ) -> bool {
        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                window.has_active_dialog(cx),
                "Enter must not close the dialog by itself"
            );
            prompt.read(cx).pending
        })
        .unwrap()
    }

    #[gpui_kit::test]
    fn input_prompt_in_its_dialog_has_the_focus_and_enter_answers(cx: &mut TestAppContext) {
        let model = json!({"id": 11, "kind": "input", "title": "Rename", "prompt": "New name", "text": "Initial"});
        let (window, prompt) = open_in_dialog(model, cx);
        cx.update_window(window.into(), |_, window, cx| {
            let input = prompt.read(cx).input.clone().expect("input");
            assert!(
                input.read(cx).focus_handle(cx).is_focused(window),
                "the box takes the focus"
            );
        })
        .unwrap();
        assert!(!answered(&prompt, window, cx));
        press("enter", window, cx);
        assert!(answered(&prompt, window, cx), "Enter answers");
    }

    #[gpui_kit::test]
    fn selection_needs_an_enabled_check_and_keeps_disabled_items_out(cx: &mut TestAppContext) {
        let (window, prompt) = open_in_dialog(
            json!({"id":1,"kind":"selection","checklist":true,"yes":"Save",
            "rows":[{"id":"a","label":"A","checked":false},{"id":"b","label":"B","checked":false,"disabled":true}]}),
            cx,
        );
        press("enter", window, cx);
        assert!(!answered(&prompt, window, cx));
        cx.update_window(window.into(), |_, window, cx| {
            window.click(("prompt-check", 1usize), cx);
            assert_eq!(prompt.read(cx).checked().count(), 0);
            window.click(("prompt-check", 0usize), cx);
        })
        .unwrap();
        settle(window, cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert_eq!(prompt.read(cx).checked().count(), 1);
            window.within("dialog").click("answer-prompt", cx);
        })
        .unwrap();
        assert!(answered(&prompt, window, cx));
    }

    #[gpui_kit::test]
    fn blank_secret_keeps_the_dialog_open(cx: &mut TestAppContext) {
        let (window, prompt) = open_in_dialog(json!({"id":2,"kind":"secret","ticket":42,"prompt":"Passphrase"}), cx);
        press("enter", window, cx);
        assert!(!answered(&prompt, window, cx));
        cx.update_window(window.into(), |_, _, cx| assert!(prompt.read(cx).error.is_some()))
            .unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            window.input("sample", cx);
        })
        .unwrap();
        settle(window, cx);
        cx.update_window(window.into(), |_, _, cx| assert!(prompt.read(cx).error.is_none()))
            .unwrap();
        press("escape", window, cx);
        assert!(answered(&prompt, window, cx));
    }

    #[gpui_kit::test]
    fn enter_cannot_accept_a_blocked_report(cx: &mut TestAppContext) {
        let (window, prompt) = open_in_dialog(
            json!({"id":17,"kind":"report","yes":"Restore","blocked":true,"groups":[
                {"title":"Steps","rows":[{"health":"attention","label":"Close OBS"}]}]}),
            cx,
        );
        press("enter", window, cx);
        assert!(!answered(&prompt, window, cx));
        press("escape", window, cx);
        assert!(answered(&prompt, window, cx));
    }

    #[gpui_kit::test]
    fn enter_answers_a_confirm_and_a_notice(cx: &mut TestAppContext) {
        let (window, prompt) = open_in_dialog(
            json!({"id": 12, "kind": "confirm", "text": "Proceed?", "yes": "Yes", "no": "No"}),
            cx,
        );
        press("enter", window, cx);
        assert!(answered(&prompt, window, cx));

        let notice = cx
            .update_window(window.into(), |_, window, cx| {
                window.close_dialog(cx);
                let notice = cx.new(|cx| Prompt::new(json!({"id": 13, "kind": "notice", "text": "Done"}), window, cx));
                Prompt::open(&notice, "Notice".into(), window, cx);
                notice
            })
            .unwrap();
        settle(window, cx);
        press("enter", window, cx);
        assert!(answered(&notice, window, cx));
    }

    #[gpui_kit::test]
    fn enter_does_nothing_on_a_wait_or_a_choice_not_made(cx: &mut TestAppContext) {
        let (window, prompt) = open_in_dialog(json!({"id": 14, "kind": "wait", "text": "Log in"}), cx);
        press("enter", window, cx);
        assert!(!answered(&prompt, window, cx));

        let model =
            json!({"id": 15, "kind": "choice", "options": [{"id": "a", "label": "A"}, {"id": "b", "label": "B"}]});
        let choice = cx
            .update_window(window.into(), |_, window, cx| {
                window.close_dialog(cx);
                let choice = cx.new(|cx| Prompt::new(model, window, cx));
                Prompt::open(&choice, "Pick".into(), window, cx);
                choice
            })
            .unwrap();
        settle(window, cx);
        press("enter", window, cx);
        assert!(!answered(&choice, window, cx));

        // Enter on a focused option picks that one; a second Enter answers with it.
        cx.update_window(window.into(), |_, _, cx| {
            choice.update(cx, |prompt, cx| {
                prompt.selected = Some("a".into());
                cx.notify();
            })
        })
        .unwrap();
        tab_to(("prompt-choice", 1usize), window, cx);
        press("enter", window, cx);
        assert!(!answered(&choice, window, cx));
        cx.update_window(window.into(), |_, _, cx| {
            assert_eq!(choice.read(cx).selected.as_deref(), Some("b"))
        })
        .unwrap();
        press("enter", window, cx);
        assert!(answered(&choice, window, cx));
    }

    #[gpui_kit::test]
    fn enter_on_a_focused_cancel_cancels_instead_of_answering(cx: &mut TestAppContext) {
        // With nothing chosen the main button would do nothing, so an answer here is Cancel's.
        let model = json!({"id": 16, "kind": "choice", "options": [{"id": "a", "label": "A"}]});
        let (window, prompt) = open_in_dialog(model, cx);
        tab_to("cancel-prompt", window, cx);
        press("enter", window, cx);
        assert!(answered(&prompt, window, cx));
    }
}
