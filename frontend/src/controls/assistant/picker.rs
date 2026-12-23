//! One searchable popover for models (`models` draws those), recipes and history. Only the open list owns an input.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Menu {
    Models,
    Recipes,
    Chats,
}

pub(super) struct Picker {
    pub kind: Menu,
    pub input: Entity<InputState>,
    pub selected: usize,
    pub scroll: ScrollHandle,
    pub key_menu: rows::KeyMenu,
    pub rail: models::Rail,
    _subscription: Subscription,
}

#[derive(Clone, Copy)]
pub(super) struct Choice<'a> {
    pub group: &'a str,
    pub agent: Option<&'a Value>,
    pub item: &'a Value,
    pub label: &'a str,
    pub about: &'a str,
    pub checked: bool,
    /// Where a search found its words in a chat.
    pub snippet: &'a str,
}

pub(super) fn choices<'a>(
    model: &'a Value,
    kind: Menu,
    query: &str,
    rail: &models::Rail,
    found: &'a Value,
) -> Vec<Choice<'a>> {
    let query = query.trim().to_lowercase();
    let mut choices = Vec::new();
    let mut add = |choice: Choice<'a>| {
        if query.is_empty()
            || !choice.snippet.is_empty()
            || [choice.group, choice.label, choice.about, field(choice.item, "id")]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
        {
            choices.push(choice);
        }
    };
    match kind {
        Menu::Models => return models::choices(model, &query, rail).0,
        Menu::Recipes => {
            for item in items(model, "recipes") {
                add(Choice {
                    group: field(item, "categoryLabel"),
                    agent: None,
                    item,
                    label: field(item, "label"),
                    about: field(item, "about"),
                    checked: false,
                    snippet: "",
                });
            }
        }
        Menu::Chats => {
            let snippet = |id: &Value| {
                let chats = items(found, "chats").iter().filter(|_| query.chars().count() > 1);
                chats
                    .into_iter()
                    .find(|chat| chat["id"] == *id)
                    .map(|chat| field(chat, "snippet"))
            };
            for item in items(model, "sessions") {
                add(Choice {
                    group: "",
                    snippet: snippet(&item["id"]).unwrap_or_default(),
                    agent: items(model, "agents")
                        .iter()
                        .find(|agent| agent["id"] == item["agentId"]),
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
                    if picker.kind == Menu::Chats {
                        let query = picker.input.read(cx).value();
                        drawer.find_chats(&query);
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let kind = picker.kind;
                    let list = choices(
                        &drawer.model,
                        kind,
                        &picker.input.read(cx).value(),
                        &picker.rail,
                        &drawer.found,
                    );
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
            rail: models::Rail {
                agent: field(&self.model, "agentId").to_owned(),
                all: false,
            },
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

    pub(super) fn choose(
        &mut self,
        kind: Menu,
        id: &str,
        agent: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match kind {
            Menu::Models => self.pick_model(agent.unwrap_or_default(), id),
            Menu::Chats => self.go_to(Some(id), window, cx),
            Menu::Recipes => self.use_recipe(id, window, cx),
        }
        self.back(window, cx);
    }

    pub(super) fn commands(
        model: &Value,
        kind: Menu,
        choice: Choice<'_>,
        cx: &Context<Self>,
    ) -> (Rc<Value>, rows::Handler) {
        let item = choice.item.clone();
        let id = field(choice.item, "id").to_owned();
        let agent = choice.agent.map(|a| field(a, "id").to_owned());
        let title = choice.label.to_owned();
        let editable = kind == Menu::Chats || choice.item["custom"] == true;
        let primary = match kind {
            Menu::Recipes => tr("ai.ui.use"),
            Menu::Models => tr("ai.ui.use_model"),
            Menu::Chats => tr("btn.open"),
        };
        let mut commands = vec![json!({"label":primary})];
        if editable {
            let edit = if kind == Menu::Chats {
                tr("btn.rename")
            } else {
                tr("btn.edit")
            };
            commands.push(json!({"label":edit}));
            if kind == Menu::Chats {
                commands.push(json!({"label":tr("ai.copy_chat")}));
            }
            commands.push(json!({"label":tr("btn.delete")}));
        }
        if kind == Menu::Models && !item.is_null() {
            let on = models::starred(model, choice.agent.unwrap_or(&Value::Null), &item);
            commands.push(json!({"label":tr(if on { "ai.ui.unfavorite" } else { "ai.ui.favorite" })}));
        }
        let menu_model = Rc::new(json!({"rows":[{"commands":commands}]}));
        let owner = cx.entity().downgrade();
        let handler: rows::Handler = Rc::new(move |action, _, window, cx| {
            let _ = owner.update(cx, |drawer, cx| match action {
                // A clicked model leaves the list open: its reasoning level is right beside it.
                rows::Action::Custom(0) if kind == Menu::Models => {
                    drawer.pick_model(agent.as_deref().unwrap_or_default(), &id)
                }
                rows::Action::Custom(0) => drawer.choose(kind, &id, agent.as_deref(), window, cx),
                rows::Action::Custom(1) if kind == Menu::Models => {
                    drawer.star(agent.as_deref().unwrap_or_default(), &item, cx)
                }
                rows::Action::Custom(1) if kind == Menu::Chats => {
                    drawer.start_editor(&json!({"id":id,"title":title}), window, cx)
                }
                rows::Action::Custom(1) if drawer.editing_recipe.is_none() => {
                    drawer.editing_recipe = Some(id.clone());
                    drawer.act("recipe_read", json!({"id":id}));
                }
                rows::Action::Custom(2) if kind == Menu::Chats => drawer.act("copy_chat", json!({"sessionId":id})),
                rows::Action::Custom(_) => drawer.confirm_delete(kind, &id, &title, window, cx),
                _ => {}
            });
        });
        (menu_model, handler)
    }

    /// A recipe or a chat. `picker`: the list it is in, none for the column of chats.
    pub(super) fn choice_row(
        &self,
        index: usize,
        choice: Choice<'_>,
        kind: Menu,
        picker: Option<&Picker>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (menu_model, handler) = Self::commands(&self.model, kind, choice, cx);
        let click = handler.clone();
        let chats = kind == Menu::Chats;
        // The list's row the keys are on; in the column, the chat on screen.
        let selected = picker.map_or(choice.checked, |picker| index == picker.selected);
        let tone = if chats { sessions::chat_tone(choice.item) } else { "" };
        let quiet = crate::theme::quiet(cx);
        let about = if choice.snippet.is_empty() {
            // What it is doing matters more than when it was last used, and both don't fit.
            if tone.is_empty() {
                choice.about
            } else {
                ""
            }
        } else {
            choice.snippet
        };
        let mut line = div()
            .id((if picker.is_some() { "ai-choice" } else { "ai-chat" }, index))
            .test_support()
            .group("ai-choice")
            .role(Role::ListBoxOption)
            .aria_label(choice.label.to_owned())
            .aria_selected(selected)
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
            .when(selected, |r| r.bg(crate::theme::nav_selected_bg(cx)))
            .hover(|r| r.bg(crate::theme::row_surface_hover(cx)))
            .on_click(move |_, window, cx| click(rows::Action::Custom(0), 0, window, cx))
            .child(match choice.agent.filter(|_| chats) {
                Some(agent) => div().flex_shrink_0().child(logo(agent, cx)).into_any_element(),
                None => icon(choice.item["icon"].as_str().unwrap_or("history"))
                    .text_color(crate::theme::icon_tone(cx))
                    .into_any_element(),
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .when(chats, |title| title.truncate())
                            .child(choice.label.to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(SPACE_XS))
                            .text_size(px(FONT_CAPTION))
                            .line_height(px(LINE_CAPTION))
                            .text_color(quiet)
                            .when(!tone.is_empty(), |line| {
                                line.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_color(crate::theme::health(tone, cx))
                                        .child(field(choice.item, "stateText").to_owned()),
                                )
                            })
                            .when(!about.is_empty(), |line| {
                                line.child(
                                    div()
                                        .min_w_0()
                                        .map(|text| match (chats, choice.snippet.is_empty()) {
                                            (true, true) => text.truncate(),
                                            (true, false) => text.line_clamp(2),
                                            _ => text,
                                        })
                                        .child(about.to_owned()),
                                )
                            }),
                    ),
            )
            .when(choice.checked && picker.is_some(), |r| r.child(icon("check")));
        if let Some(picker) = picker.filter(|_| selected) {
            line = line.children(picker.key_menu.element());
        }
        if chats || choice.item["custom"] == true {
            let model = menu_model.clone();
            let more = handler.clone();
            line = line.child(
                div()
                    .keeps_presses()
                    .when(picker.is_none(), |more| {
                        more.invisible().group_hover("ai-choice", |style| style.visible())
                    })
                    .child(
                        tool(
                            (if picker.is_some() { "ai-more" } else { "ai-chat-more" }, index),
                            "ellipsis",
                            tr("ai.ui.more"),
                        )
                        .dropdown_menu(move |menu, window, cx| rows::row_menu(&model, &more, 0, menu, window, cx)),
                    ),
            );
        }
        line.context_menu(move |menu, window, cx| rows::row_menu(&menu_model, &handler, 0, menu, window, cx))
            .into_any_element()
    }

    pub(super) fn popover(&self, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let title = match picker.kind {
            Menu::Models => "",
            Menu::Chats => tr("ai.sessions"),
            Menu::Recipes => tr("ai.recipes"),
        };
        let list = choices(
            &self.model,
            picker.kind,
            &picker.input.read(cx).value(),
            &picker.rail,
            &self.found,
        );
        let count = list.len();
        let models = picker.kind == Menu::Models;
        let body = if models {
            self.models(picker, cx)
        } else {
            self.choice_list(list, picker, cx)
        };
        let host = self.host_size.get();
        div()
            .id("ai-picker")
            .test_support()
            .absolute()
            .left(px(SPACE_SM))
            .right(px(SPACE_SM))
            .map(|el| {
                if picker.kind == Menu::Chats {
                    // Under the button that opened it, as tall as its chats.
                    el.top(px(40.)).max_h((host.height - px(60.)).clamp(px(240.), px(460.)))
                } else {
                    // Its parent is the message box, which stays in sight.
                    el.bottom(relative(1.))
                        .max_w(px(if models { 520. } else { 440. }))
                        .h((host.height - px(150.)).clamp(px(240.), px(if models { 340. } else { 420. })))
                }
            })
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
                        let list = choices(&drawer.model, p.kind, &p.input.read(cx).value(), &p.rail, &drawer.found);
                        if let Some(&choice) = list.get(p.selected) {
                            let (model, handler) = Self::commands(&drawer.model, p.kind, choice, cx);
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
                    let keys = &event.keystroke.modifiers;
                    if p.kind == Menu::Models && (keys.control || keys.platform) {
                        let place = event
                            .keystroke
                            .key
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (1..=9).contains(n));
                        let list = choices(&drawer.model, p.kind, &p.input.read(cx).value(), &p.rail, &drawer.found);
                        if let Some(choice) = place.and_then(|n| list.get(n - 1)) {
                            let id = field(choice.item, "id").to_owned();
                            let agent = choice.agent.map(|a| field(a, "id").to_owned());
                            cx.stop_propagation();
                            drawer.choose(Menu::Models, &id, agent.as_deref(), window, cx);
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
            .children((!models).then(|| {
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
                    )
            }))
            .child(Input::new(&picker.input).h(px(CONTROL_HEIGHT)))
            .child(body)
            .into_any_element()
    }

    fn choice_list(&self, list: Vec<Choice<'_>>, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div()
            .id("ai-choices")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .flex()
            .flex_col()
            .gap(px(SPACE_XS));
        if list.is_empty() {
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
                        .text_size(px(FONT_CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(crate::theme::quiet(cx))
                        .child(group.to_owned()),
                );
            }
            body = body.child(row.child(self.choice_row(index, choice, picker.kind, Some(picker), cx)));
        }
        body.into_any_element()
    }
}
