//! The message box: what is typed, attached and named in it, kept by the core as it is typed, and an
//! earlier message put back in it to change.
use super::*;
use std::time::Duration;

/// How long after the last key a draft goes to the core.
const KEEP_AFTER: Duration = Duration::from_millis(600);

/// An earlier message in the box, and what was typed there before.
pub(super) struct Editing {
    pub entry: String,
    before: Value,
}

fn empty(typed: &Value) -> bool {
    field(typed, "text").trim().is_empty() && items(typed, "files").is_empty()
}

impl AiDrawer {
    /// What is in the box now. A name taken out of the text is no longer meant.
    pub(super) fn typed(&self, cx: &App) -> Value {
        let text = self.composer.read(cx).value();
        let named: Vec<&Value> = self
            .mentions
            .iter()
            .filter(|item| text.contains(&format!("@{}", field(item, "name"))))
            .collect();
        json!({"text": text.as_ref(), "files": self.files, "mentions": named,
            "recipe": self.recipe.as_deref().unwrap_or_default()})
    }

    /// Puts text in the box with the cursor after it.
    pub(super) fn write(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |input, cx| {
            input.set_value(text.to_owned(), window, cx);
            input.set_selected_range(text.len()..text.len(), cx);
        });
        self.naming = None;
        cx.notify();
    }

    /// Fills the box with a message: a draft, one from the line, or an earlier one.
    pub(super) fn fill(&mut self, typed: &Value, window: &mut Window, cx: &mut Context<Self>) {
        self.files = items(typed, "files").to_vec();
        self.mentions = items(typed, "mentions").to_vec();
        self.recipe = Some(field(typed, "recipe"))
            .filter(|id| !id.is_empty())
            .map(str::to_owned);
        self.write(field(typed, "text"), window, cx);
        self.look_at_files(window, cx);
    }

    /// The draft the core has for the chat on screen.
    pub(super) fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.model["typed"].clone();
        self.fill(&typed, window, cx);
        self.kept = self.typed(cx);
    }

    /// Tells the core about the draft once the typing pauses.
    pub(super) fn keep(&mut self, cx: &mut Context<Self>) {
        self.keeping = Some(cx.spawn(async move |drawer, cx| {
            cx.background_executor().timer(KEEP_AFTER).await;
            let _ = drawer.update(cx, |drawer, cx| drawer.flush(cx));
        }));
    }

    /// Tells the core about the draft now: the chat closes, or another one opens.
    pub(super) fn flush(&mut self, cx: &App) {
        self.keeping = None;
        if !self.model.is_object() || self.editing.is_some() || self.sent.is_some() {
            return;
        }
        let typed = self.typed(cx);
        if typed != self.kept && !(empty(&typed) && empty(&self.kept)) {
            let mut value = typed.clone();
            value["sessionId"] = self.model["sessionId"].clone();
            self.act("draft", value);
        }
        self.kept = typed;
    }

    /// Opens another chat, or a new one. The draft stays with this one, unless it is new: what was typed
    /// goes along.
    pub(super) fn go_to(&mut self, session: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_edit(window, cx);
        match session {
            Some(id) => {
                self.flush(cx);
                self.act("select_chat", json!({"sessionId": id}));
            }
            None => {
                self.carry = !empty(&self.typed(cx));
                if self.carry {
                    self.act(
                        "draft",
                        json!({"sessionId": self.model["sessionId"], "text": "", "files": [], "mentions": []}),
                    );
                    self.kept = Value::Null;
                }
                self.act("new_chat", json!({"agentId": self.model["agentId"]}));
            }
        }
    }

    /// Whether the box may take over what another chat has: it is empty, or the core has it already.
    pub(super) fn untouched(&self, cx: &App) -> bool {
        let typed = self.typed(cx);
        empty(&typed) || typed == self.kept
    }

    /// Puts an earlier message back in the box, to go on from there with other words.
    pub(super) fn edit(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let entry = self.model["timeline"][index].clone();
        if entry["kind"] != "user" || self.busy() {
            return;
        }
        let before = match self.editing.take() {
            Some(editing) => editing.before,
            None => self.typed(cx),
        };
        self.fill(
            &json!({"text": entry["text"], "files": entry["files"], "mentions": entry["mentions"],
                "recipe": entry["recipeId"].as_str().unwrap_or_default()}),
            window,
            cx,
        );
        self.editing = Some(Editing {
            entry: field(&entry, "id").to_owned(),
            before,
        });
        self.focus(window, cx);
    }

    pub(super) fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = self.editing.take() {
            self.fill(&editing.before, window, cx);
        }
    }

    /// Up in an empty box brings back what was sent, one message further with each press.
    pub(super) fn recall(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let sent: Vec<String> = items(&self.model, "timeline")
            .iter()
            .rev()
            .filter(|entry| entry["kind"] == "user")
            .map(|entry| field(entry, "text").to_owned())
            .collect();
        let now = self.composer.read(cx).value();
        let shown = self.recalled.checked_sub(1).and_then(|at| sent.get(at));
        let fresh = now.is_empty() && self.files.is_empty();
        if self.editing.is_some() || !(fresh || shown.is_some_and(|text| text == now.as_ref())) {
            return false;
        }
        let at = match (back, fresh) {
            (true, true) => 1,
            (true, false) => (self.recalled + 1).min(sent.len()),
            (false, true) => return false,
            (false, false) => self.recalled - 1,
        };
        self.recalled = at;
        let text = at
            .checked_sub(1)
            .and_then(|at| sent.get(at))
            .cloned()
            .unwrap_or_default();
        self.write(&text, window, cx);
        self.keep(cx);
        true
    }

    /// The bar over the box while an earlier message is in it.
    pub(super) fn editing_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.editing.as_ref()?;
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .text_size(px(FONT_CAPTION))
                .line_height(px(LINE_CAPTION))
                .text_color(crate::theme::quiet(cx))
                .child(icon("pencil").size(px(12.)).flex_shrink_0())
                .child(div().flex_1().min_w_0().child(tr("ai.editing")))
                .child(
                    Button::new("ai-edit-cancel")
                        .ghost()
                        .xsmall()
                        .label(tr("dialogs.cancel"))
                        .on_click(cx.listener(|drawer, _, window, cx| drawer.cancel_edit(window, cx))),
                ),
        )
    }
}
