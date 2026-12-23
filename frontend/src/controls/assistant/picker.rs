//! One searchable popover for models, recipes and history. Only the open list owns an input.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Menu {
    Models,
    Recipes,
    Chats,
}

pub(super) struct Picker {
    kind: Menu,
    input: Entity<InputState>,
    selected: usize,
    scroll: ScrollHandle,
    key_menu: rows::KeyMenu,
    _subscription: Subscription,
}

#[derive(Clone, Copy)]
struct Choice<'a> {
    group: &'a str,
    agent: Option<&'a Value>,
    item: &'a Value,
    label: &'a str,
    about: &'a str,
    checked: bool,
}

fn choices<'a>(model: &'a Value, kind: Menu, query: &str) -> Vec<Choice<'a>> {
    let query = query.trim().to_lowercase();
    let mut choices = Vec::new();
    let mut add = |choice: Choice<'a>| {
        if query.is_empty()
            || [choice.group, choice.label, choice.about, field(choice.item, "id")]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
        {
            choices.push(choice);
        }
    };
    match kind {
        Menu::Models => {
            for agent in items(model, "agents").iter().filter(|a| a["eligible"] == true) {
                let group = field(agent, "name");
                let current = agent["id"] == model["agentId"];
                add(Choice {
                    group,
                    agent: Some(agent),
                    item: &Value::Null,
                    label: tr("ai.ui.default"),
                    about: if agent["modelsState"] == "loading" {
                        tr("ai.ui.loading")
                    } else {
                        ""
                    },
                    checked: current && field(model, "model").is_empty(),
                });
                for item in items(agent, "models") {
                    add(Choice {
                        group,
                        agent: Some(agent),
                        item,
                        label: field(item, "name"),
                        about: field(item, "about"),
                        checked: current && item["id"] == model["model"],
                    });
                }
            }
        }
        Menu::Recipes => {
            for item in items(model, "recipes") {
                add(Choice {
                    group: field(item, "categoryLabel"),
                    agent: None,
                    item,
                    label: field(item, "label"),
                    about: field(item, "about"),
                    checked: false,
                });
            }
        }
        Menu::Chats => {
            for item in items(model, "sessions") {
                add(Choice {
                    group: "",
                    agent: None,
                    item,
                    label: field(item, "title"),
                    about: field(item, "shownAt"),
                    checked: item["id"] == model["sessionId"],
                });
            }
        }
    }
    choices
}

pub(super) fn logo(agent: &Value, cx: &App) -> AnyElement {
    if let Some(name) = agent["brand"].as_str() {
        body::brand_logo("ai-brand", name, px(16.), cx)
    } else {
        icon("bot").into_any_element()
    }
}

impl AiDrawer {
    pub(super) fn menu(&self) -> Option<Menu> {
        self.picker.as_ref().map(|p| p.kind)
    }

    pub(super) fn open(&mut self, kind: Menu, window: &mut Window, cx: &mut Context<Self>) {
        if kind == Menu::Models {
            for agent in items(&self.model, "agents") {
                if agent["eligible"] == true && agent["modelsState"] == "unknown" {
                    self.act("load_models", json!({"agentId":agent["id"]}));
                }
            }
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("lists.search")));
        let subscription = cx.subscribe_in(&input, window, |drawer, _, event: &InputEvent, window, cx| {
            let Some(picker) = &mut drawer.picker else {
                return;
            };
            match event {
                InputEvent::Change => {
                    picker.selected = 0;
                    picker.scroll.set_offset(Point::default());
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let kind = picker.kind;
                    let list = choices(&drawer.model, kind, &picker.input.read(cx).value());
                    if let Some(choice) = list.get(picker.selected) {
                        let id = field(choice.item, "id").to_owned();
                        let agent = choice.agent.map(|a| field(a, "id").to_owned());
                        drawer.choose(kind, &id, agent.as_deref(), window, cx);
                    }
                }
                _ => {}
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.picker = Some(Picker {
            kind,
            input,
            selected: 0,
            scroll: ScrollHandle::new(),
            key_menu: Default::default(),
            _subscription: subscription,
        });
        cx.notify();
    }

    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.take().is_some() {
            if let Some(p) = &self.picker {
                p.input.update(cx, |i, cx| i.focus(window, cx));
            }
        } else {
            self.picker = None;
            self.editing_recipe = None;
            self.focus(window, cx);
            self.mark_seen(window, cx);
        }
        cx.notify();
    }

    fn choose(&mut self, kind: Menu, id: &str, agent: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            Menu::Models => self.act(
                "pick",
                json!({"sessionId":self.model["sessionId"],"agentId":agent,"model":id,"effort":""}),
            ),
            Menu::Chats => self.act("select_chat", json!({"sessionId":id})),
            Menu::Recipes => self.use_recipe(id, window, cx),
        }
        self.back(window, cx);
    }

    fn commands(kind: Menu, choice: Choice<'_>, cx: &Context<Self>) -> (Rc<Value>, rows::Handler) {
        let id = field(choice.item, "id").to_owned();
        let agent = choice.agent.map(|a| field(a, "id").to_owned());
        let title = choice.label.to_owned();
        let editable = kind == Menu::Chats || choice.item["custom"] == true;
        let primary = if kind == Menu::Recipes {
            tr("ai.ui.use")
        } else {
            tr("btn.open")
        };
        let mut commands = vec![json!({"label":primary})];
        if editable {
            let edit = if kind == Menu::Chats {
                tr("btn.rename")
            } else {
                tr("btn.edit")
            };
            commands.push(json!({"label":edit}));
            commands.push(json!({"label":tr("btn.delete")}));
        }
        let menu_model = Rc::new(json!({"rows":[{"commands":commands}]}));
        let owner = cx.entity().downgrade();
        let handler: rows::Handler = Rc::new(move |action, _, window, cx| {
            let _ = owner.update(cx, |drawer, cx| match action {
                rows::Action::Custom(0) => drawer.choose(kind, &id, agent.as_deref(), window, cx),
                rows::Action::Custom(1) if kind == Menu::Chats => {
                    drawer.start_editor(&json!({"id":id,"title":title}), window, cx)
                }
                rows::Action::Custom(1) if drawer.editing_recipe.is_none() => {
                    drawer.editing_recipe = Some(id.clone());
                    drawer.act("recipe_read", json!({"id":id}));
                }
                rows::Action::Custom(2) => drawer.confirm_delete(kind, &id, &title, window, cx),
                _ => {}
            });
        });
        (menu_model, handler)
    }

    fn choice_row(&self, index: usize, choice: Choice<'_>, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let kind = picker.kind;
        let (menu_model, handler) = Self::commands(kind, choice, cx);
        let click = handler.clone();
        let mut line = div()
            .id(("ai-choice", index))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(choice.label.to_owned())
            .aria_selected(index == picker.selected)
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .flex_shrink_0()
            .min_w_0()
            .min_h(px(CONTROL_HEIGHT))
            .px(px(SPACE_SM))
            .py(px(SPACE_XS))
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .when(index == picker.selected, |r| r.bg(crate::theme::nav_selected_bg(cx)))
            .hover(|r| r.bg(crate::theme::row_surface_hover(cx)))
            .on_click(move |_, window, cx| click(rows::Action::Custom(0), 0, window, cx))
            .when(kind != Menu::Models, |r| {
                r.child(icon(choice.item["icon"].as_str().unwrap_or("history")).text_color(crate::theme::icon_tone(cx)))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().child(choice.label.to_owned()))
                    .when(!choice.about.is_empty(), |el| el.child(notice::note(choice.about, cx))),
            )
            .when(choice.checked, |r| r.child(icon("check")));
        if index == picker.selected {
            line = line.children(picker.key_menu.element());
        }
        if kind == Menu::Chats || choice.item["custom"] == true {
            let model = menu_model.clone();
            let more = handler.clone();
            line = line.child(
                div().occlude().child(
                    tool(("ai-more", index), "ellipsis", tr("ai.ui.more"))
                        .dropdown_menu(move |menu, window, cx| rows::row_menu(&model, &more, 0, menu, window, cx)),
                ),
            );
        }
        line.context_menu(move |menu, window, cx| rows::row_menu(&menu_model, &handler, 0, menu, window, cx))
            .into_any_element()
    }

    pub(super) fn popover(&self, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let title = match picker.kind {
            Menu::Models => tr("ai.ui.models"),
            Menu::Chats => tr("ai.sessions"),
            Menu::Recipes => tr("ai.recipes"),
        };
        let list = choices(&self.model, picker.kind, &picker.input.read(cx).value());
        let count = list.len();
        let mut body = div()
            .id("ai-choices")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .flex()
            .flex_col()
            .gap(px(SPACE_XS));
        if count == 0 {
            body = body.child(notice::note(
                if picker.kind == Menu::Chats && items(&self.model, "sessions").is_empty() {
                    tr("ai.no_sessions")
                } else {
                    tr("ai.ui.no_results")
                },
                cx,
            ));
        }
        let mut group = "";
        for (index, choice) in list.into_iter().enumerate() {
            let mut row = div().flex_shrink_0();
            if choice.group != group {
                group = choice.group;
                row = row.child(
                    div()
                        .id(("ai-group", index))
                        .flex()
                        .items_center()
                        .gap(px(SPACE_SM))
                        .p(px(SPACE_SM))
                        .when_some(choice.agent, |e, a| e.child(logo(a, cx)))
                        .text_size(px(FONT_CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(crate::theme::quiet(cx))
                        .child(group.to_owned()),
                );
            }
            body = body.child(row.child(self.choice_row(index, choice, picker, cx)));
        }
        div()
            .id("ai-picker")
            .test_support()
            .absolute()
            .left(px(SPACE_SM))
            .bottom(px(SPACE_SM))
            .top(px(SPACE_SM))
            .w(relative(0.94))
            .max_w(px(440.))
            .occlude()
            .shadow_lg()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(px(10.))
            .bg(cx.theme().background)
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .p(px(SPACE_SM))
            .capture_key_down(cx.listener(move |drawer, event: &KeyDownEvent, window, cx| {
                if let Some(p) = &mut drawer.picker {
                    if rows::KeyMenu::wanted(&event.keystroke) {
                        let list = choices(&drawer.model, p.kind, &p.input.read(cx).value());
                        if let Some(&choice) = list.get(p.selected) {
                            let (model, handler) = Self::commands(p.kind, choice, cx);
                            p.key_menu.open(
                                |menu, window, cx| rows::row_menu(&model, &handler, 0, menu, window, cx),
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                            cx.notify();
                        }
                        return;
                    }
                    p.selected = match event.keystroke.key.as_str() {
                        "up" => p.selected.saturating_sub(1),
                        "down" => (p.selected + 1).min(count.saturating_sub(1)),
                        _ => return,
                    };
                    p.scroll.scroll_to_item(p.selected);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .child(div().flex_1().font_weight(FontWeight::BOLD).child(title))
                    .when(picker.kind == Menu::Recipes, |r| {
                        r.child(
                            tool("ai-recipe-new", "plus", tr("ai.ui.new"))
                                .on_click(cx.listener(|d, _, w, cx| d.start_editor(&Value::Null, w, cx))),
                        )
                    })
                    .child(
                        tool("ai-picker-close", "x", tr("dialogs.close"))
                            .on_click(cx.listener(|d, _, w, cx| d.back(w, cx))),
                    ),
            )
            .child(Input::new(&picker.input).h(px(CONTROL_HEIGHT)))
            .child(body)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{choices, json, Menu};
    #[test]
    fn search_matches_the_group_model_or_description_but_only_for_eligible_agents() {
        let model = json!({"agents":[
            {"id":"a","name":"Local","eligible":true,"models":[{"id":"one","name":"Tiny","about":"Quick edits"}]},
            {"id":"b","name":"Remote","eligible":false,"models":[{"id":"two","name":"Big","about":"Quick edits"}]}
        ]});
        assert_eq!(choices(&model, Menu::Models, "LOCAL").len(), 2);
        assert_eq!(choices(&model, Menu::Models, "tiny")[0].label, "Tiny");
        assert_eq!(choices(&model, Menu::Models, " edits ").len(), 1);
        assert!(choices(&model, Menu::Models, "remote").is_empty());
    }
}
