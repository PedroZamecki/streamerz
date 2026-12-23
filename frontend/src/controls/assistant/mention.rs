//! Naming the streamer's own things with `@`: the list over the message box while a name is typed.
use super::*;

/// The name being typed.
pub(super) struct Naming {
    /// Where its `@` is.
    at: usize,
    query: String,
    items: Vec<Value>,
    selected: usize,
    answered: bool,
}

/// The name being typed after an `@` at the cursor: where it starts, and what there is of it.
fn typed_name(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let at = before.rfind('@')?;
    let name = &before[at + 1..];
    // Not the middle of an address, and not a sentence later.
    let starts = before[..at]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || "([\"'".contains(c));
    let whole = !name.contains('\n') && !name.starts_with(' ') && name.len() <= 40;
    (starts && whole).then_some((at, name))
}

pub(super) fn icon_of(kind: &str) -> &'static str {
    match kind {
        "action" => "zap",
        "command" => "terminal",
        "timer" => "timer",
        "queue" => "list-ordered",
        "overlay" => "layers",
        "group" => "folder",
        "user_group" => "users",
        "file_watcher" | "file_tail" => "file-text",
        "scene" | "source" => "monitor-play",
        _ => "settings",
    }
}

impl AiDrawer {
    /// The text or the cursor changed: whether a name is typed now, and what is asked for it.
    pub(super) fn follow_name(&mut self, cx: &mut Context<Self>) {
        let input = self.composer.read(cx);
        let text = input.value();
        let named = |name: &str| self.mentions.iter().any(|item| name.starts_with(field(item, "name")));
        let found = typed_name(&text, input.cursor()).filter(|(_, name)| !named(name));
        let Some((at, query)) = found else {
            if self.naming.take().is_some() {
                cx.notify();
            }
            return;
        };
        let query = query.trim().to_lowercase();
        match &mut self.naming {
            Some(naming) if naming.at == at && naming.query == query => return,
            Some(naming) => {
                // What was found stays until the answer: the list doesn't blink with every key.
                naming.at = at;
                naming.query = query.clone();
                naming.selected = 0;
            }
            None => {
                self.naming = Some(Naming {
                    at,
                    query: query.clone(),
                    items: Vec::new(),
                    selected: 0,
                    answered: false,
                });
            }
        }
        self.act("find_items", json!({"query": query}));
        cx.notify();
    }

    pub(super) fn names_found(&mut self, answer: &Value, cx: &mut Context<Self>) {
        if let Some(naming) = self
            .naming
            .as_mut()
            .filter(|naming| answer["query"] == naming.query.as_str())
        {
            naming.items = items(answer, "items").to_vec();
            naming.selected = naming.selected.min(naming.items.len().saturating_sub(1));
            naming.answered = true;
            cx.notify();
        }
    }

    /// Whether the list is open with something to pick: Enter, Tab and the arrows are for it.
    pub(super) fn picks_name(&self) -> bool {
        self.naming.as_ref().is_some_and(|naming| !naming.items.is_empty())
    }

    pub(super) fn move_name(&mut self, down: bool, cx: &mut Context<Self>) {
        if let Some(naming) = &mut self.naming {
            let last = naming.items.len().saturating_sub(1);
            naming.selected = if down {
                (naming.selected + 1).min(last)
            } else {
                naming.selected.saturating_sub(1)
            };
            cx.notify();
        }
    }

    /// Puts the picked name in the text (the one at `index`, or the one selected).
    pub(super) fn take_name(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.naming.take() else { return };
        let Some(item) = naming.items.get(index.unwrap_or(naming.selected)).cloned() else {
            return;
        };
        let name = format!("@{} ", field(&item, "name"));
        self.composer.update(cx, |input, cx| {
            let end = input.cursor();
            if naming.at <= end {
                input.set_selected_range(naming.at..end, cx);
                input.replace(name, window, cx);
            }
            input.focus(window, cx);
        });
        let same = |known: &Value| known["id"] == item["id"] && known["kind"] == item["kind"];
        if !self.mentions.iter().any(same) {
            self.mentions
                .push(json!({"kind": item["kind"], "id": item["id"], "name": item["name"]}));
        }
        self.keep(cx);
        cx.notify();
    }

    pub(super) fn names(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let naming = self.naming.as_ref()?;
        if naming.items.is_empty() && !naming.answered {
            return None;
        }
        let rows: Vec<_> = naming
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let about = [field(item, "label"), field(item, "detail")]
                    .into_iter()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                div()
                    .id(("ai-name", index))
                    .test_support()
                    .role(Role::ListBoxOption)
                    .aria_label(field(item, "name").to_owned())
                    .aria_selected(index == naming.selected)
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .h(px(CONTROL_HEIGHT))
                    .flex_shrink_0()
                    .px(px(SPACE_SM))
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .when(index == naming.selected, |row| {
                        row.bg(crate::theme::nav_selected_bg(cx))
                    })
                    .hover(|row| row.bg(crate::theme::row_surface_hover(cx)))
                    .on_click(cx.listener(move |drawer, _, window, cx| drawer.take_name(Some(index), window, cx)))
                    .child(icon(icon_of(field(item, "kind"))).text_color(crate::theme::icon_tone(cx)))
                    .child(div().min_w_0().truncate().child(field(item, "name").to_owned()))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex_shrink_0()
                            .max_w(relative(0.5))
                            .truncate()
                            .text_size(px(FONT_CAPTION))
                            .text_color(crate::theme::quiet(cx))
                            .child(about),
                    )
            })
            .collect();
        Some(
            div()
                .id("ai-names")
                .test_support()
                .role(Role::ListBox)
                .absolute()
                .bottom(relative(1.))
                .left(px(SPACE_SM))
                .right(px(SPACE_SM))
                .occlude()
                .shadow_lg()
                .border_1()
                .border_color(cx.theme().border)
                .rounded(px(10.))
                .bg(cx.theme().background)
                .p(px(SPACE_XS))
                .flex()
                .flex_col()
                .when(rows.is_empty(), |list| {
                    list.child(div().p(px(SPACE_XS)).child(notice::note(tr("ai.mention.none"), cx)))
                })
                .children(rows)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::typed_name;

    #[test]
    fn a_name_is_typed_after_an_at_that_starts_a_word() {
        let at_end = |text: &'static str| typed_name(text, text.len());
        assert_eq!(at_end("@"), Some((0, "")));
        assert_eq!(at_end("change @follow al"), Some((7, "follow al")));
        assert_eq!(at_end("é (@x"), Some((4, "x")));
        assert_eq!(at_end("me@mail"), None);
        assert_eq!(at_end("@ then"), None);
        assert_eq!(at_end("@name\nnext"), None);
        assert_eq!(
            typed_name("@one and @two", 4),
            Some((0, "one")),
            "the one at the cursor"
        );
    }
}
