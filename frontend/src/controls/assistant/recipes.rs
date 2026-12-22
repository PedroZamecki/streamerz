//! Recipe drafts and the shared inline form used for recipes and conversation names.
use super::*;

pub(super) struct Editor {
    form: Entity<form::Form>,
    id: String,
    chat: bool,
    pub error: Option<crate::error::StreamerzError>,
    pub saving: bool,
    _enter: Subscription,
}

impl AiDrawer {
    pub(super) fn selected_recipe(&self) -> Option<&Value> {
        let id = self.recipe.as_deref()?;
        items(&self.model, "recipes").iter().find(|r| r["id"] == id)
    }

    pub(super) fn use_recipe(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.selected_recipe().map(|r| field(r, "prompt")).unwrap_or_default();
        let keep = self.composer.read(cx).value();
        let mut draft = items(&self.model, "recipes")
            .iter()
            .find(|r| r["id"] == id)
            .map(|r| field(r, "prompt"))
            .unwrap_or_default()
            .to_owned();
        if !keep.trim().is_empty() && keep.as_ref() != previous {
            draft.push('\n');
            draft.push_str(&keep);
        }
        self.recipe = Some(id.to_owned());
        self.composer.update(cx, |input, cx| input.set_value(draft, window, cx));
    }

    pub(super) fn start_editor(&mut self, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let chat = self.menu() == Some(Menu::Chats);
        let spec: &[(&str, &str, &str)] = if chat {
            &[("title", "ai.ui.name", "text")]
        } else {
            &[
                ("label", "ai.ui.name", "text"),
                ("about", "ai.ui.about", "text"),
                ("prompt", "ai.ui.message", "multi"),
                ("steps", "ai.ui.steps", "multi"),
            ]
        };
        let fields: Vec<_> = spec.iter().enumerate().map(|(line, (key,label,kind))| {
            json!({"key":key,"label":tr(label),"value":field(value,key),"widget":{"kind":kind},"line":line})
        }).collect();
        let form = cx.new(|cx| {
            form::Form::new(
                json!({"inline":true,"autofocus":true,"fields":fields}),
                String::new(),
                window,
                cx,
            )
        });
        let enter = cx.subscribe(&form, |d, _, _: &form::InlineConfirm, cx| d.save_editor(cx));
        self.editor = Some(Editor {
            form,
            chat,
            id: field(value, "id").to_owned(),
            saving: false,
            error: None,
            _enter: enter,
        });
        cx.notify();
    }

    pub(super) fn save_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.saving {
            return;
        }
        editor.saving = true;
        let form = editor.form.read(cx);
        let mut values = if editor.chat {
            json!({"sessionId":editor.id})
        } else {
            json!({"id":editor.id})
        };
        for (index, f) in items(&form.model, "fields").iter().enumerate() {
            values[field(f, "key")] = form.value(index, cx).unwrap_or_default();
        }
        let action = if editor.chat { "rename_chat" } else { "recipe_save" };
        self.act(action, values);
        cx.notify();
    }

    pub(super) fn editor(&self, editor: &Editor, cx: &mut Context<Self>) -> Div {
        let title = if editor.chat {
            tr("btn.rename")
        } else if editor.id.is_empty() {
            tr("ai.ui.new")
        } else {
            tr("ai.ui.edit")
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(SPACE_MD))
            .gap(px(SPACE_SM))
            .child(div().font_weight(FontWeight::BOLD).child(title))
            .child(
                div()
                    .id("ai-edit-fields")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when_some(editor.error.as_ref(), |e, error| e.child(notice::error(error, cx)))
                    .child(editor.form.clone()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .gap(px(SPACE_SM))
                    .child(
                        Button::new("ai-cancel")
                            .label(tr("dialogs.cancel"))
                            .disabled(editor.saving)
                            .on_click(cx.listener(|d, _, w, cx| d.back(w, cx))),
                    )
                    .child(
                        Button::new("ai-save")
                            .primary()
                            .label(tr("btn.save"))
                            .disabled(editor.saving)
                            .on_click(cx.listener(|d, _, _, cx| d.save_editor(cx))),
                    ),
            )
    }

    pub(super) fn confirm_delete(
        &self,
        kind: Menu,
        id: &str,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = cx.entity().downgrade();
        let chat = kind == Menu::Chats;
        let id = id.to_owned();
        let question = trf(
            if chat {
                "ai.ui.delete_chat"
            } else {
                "ai.ui.delete_recipe"
            },
            &[("name", title)],
        );
        dialog::confirm(window, cx, tr("btn.delete").to_owned(), question, true, move |_, cx| {
            let _ = owner.update(cx, |drawer, _| {
                if chat {
                    drawer.act("delete_chat", json!({"sessionId":id}));
                } else {
                    drawer.act("recipe_delete", json!({"id":id}));
                }
            });
        });
    }
}
