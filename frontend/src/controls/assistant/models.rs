//! The models the chat can run: agents on a rail, their models with the exact versions, and how hard the
//! picked one thinks.
use super::picker::Choice;
use super::*;

/// The rail's place for the models marked with a star.
const FAVORITES: &str = "";
/// Below this width the reasoning levels go under the list.
const WIDE: f32 = 420.;

/// What the list shows: an agent (or the favorites), and whether its whole list is open.
#[derive(Default, Clone)]
pub(super) struct Rail {
    pub agent: String,
    pub all: bool,
}

/// The agents that can chat.
fn agents(model: &Value) -> impl Iterator<Item = &Value> {
    items(model, "agents").iter().filter(|a| a["eligible"] == true)
}

pub(super) fn starred(model: &Value, agent: &Value, item: &Value) -> bool {
    let key = format!("{}/{}", field(agent, "id"), field(item, "id"));
    items(model, "favorites").iter().any(|f| f == key.as_str())
}

/// The model picked now: the one named, else the one the agent uses itself.
pub(super) fn current<'a>(model: &Value, agent: &'a Value) -> &'a Value {
    let id = field(model, "model");
    items(agent, "models")
        .iter()
        .find(|m| if id.is_empty() { m["own"] == true } else { m["id"] == id })
        .unwrap_or(&Value::Null)
}

/// The models on the list, and how many more wait behind "Show more". A search looks through all.
pub(super) fn choices<'a>(model: &'a Value, query: &str, rail: &Rail) -> (Vec<Choice<'a>>, usize) {
    let query = query.trim().to_lowercase();
    let searching = !query.is_empty();
    let mut out = Vec::new();
    let mut more = 0;
    for agent in agents(model) {
        let name = field(agent, "name");
        let chosen = agent["id"] == model["agentId"];
        let wanted = |label: &str, about: &str, id: &str| {
            [name, label, about, id]
                .iter()
                .any(|text| text.to_lowercase().contains(&query))
        };
        if !searching && rail.agent != FAVORITES && agent["id"] != rail.agent.as_str() {
            continue;
        }
        let list = items(agent, "models");
        let now = current(model, agent);
        // An agent that doesn't say which model it uses still offers its own choice.
        let own = list.iter().any(|m| m["own"] == true);
        if !own && (searching || rail.agent != FAVORITES) && wanted(tr("ai.ui.default"), "", "") {
            out.push(Choice {
                group: name,
                agent: Some(agent),
                item: &Value::Null,
                label: tr("ai.ui.default"),
                about: "",
                checked: chosen && field(model, "model").is_empty(),
                snippet: "",
            });
        }
        for item in list {
            let checked = chosen && !now.is_null() && item["id"] == now["id"];
            let star = starred(model, agent, item);
            let shown = if searching {
                wanted(field(item, "name"), field(item, "about"), field(item, "id"))
            } else if rail.agent == FAVORITES {
                star
            } else {
                let folded = item["more"] == true && !rail.all && !star && !checked;
                more += usize::from(folded);
                !folded
            };
            if shown {
                out.push(Choice {
                    group: name,
                    agent: Some(agent),
                    item,
                    label: field(item, "name"),
                    about: field(item, "about"),
                    checked,
                    snippet: "",
                });
            }
        }
    }
    (out, more)
}

/// The levels a model thinks at: what is sent, its name, and whether it is the one in use. The model's
/// own level is sent as nothing, so it follows the agent.
fn levels(model: &Value, item: &Value) -> Vec<(String, String, bool)> {
    let own = field(item, "defaultEffort");
    let now = field(model, "effort");
    let efforts = items(item, "efforts").iter().filter_map(Value::as_str);
    let mut out = Vec::new();
    if own.is_empty() && !items(item, "efforts").is_empty() {
        out.push((String::new(), tr("ai.ui.default").to_owned(), now.is_empty()));
    }
    out.extend(efforts.map(|id| {
        if id == own {
            let name = format!("{} ({})", effort_name(id), tr("ai.ui.default"));
            (String::new(), name, now.is_empty() || now == id)
        } else {
            (id.to_owned(), effort_name(id).to_owned(), now == id)
        }
    }));
    out
}

pub(super) fn effort_name(id: &str) -> &str {
    match id {
        "" => tr("ai.ui.default"),
        "low" => tr("ai.ui.low"),
        "medium" => tr("ai.ui.medium"),
        "high" => tr("ai.ui.high"),
        "xhigh" => tr("ai.ui.xhigh"),
        "max" => tr("ai.ui.max"),
        "ultra" => tr("ai.ui.ultra"),
        "persistent" => tr("ai.ui.persistent"),
        "minimal" => tr("ai.ui.minimal"),
        "none" => tr("ai.ui.none"),
        other => other,
    }
}

impl AiDrawer {
    pub(super) fn active_agent(&self) -> &Value {
        items(&self.model, "agents")
            .iter()
            .find(|agent| agent["id"] == self.model["agentId"])
            .unwrap_or(&Value::Null)
    }

    /// Asks the chat's agent for its models once, so the exact version shows before the first message.
    pub(super) fn know_models(&mut self) {
        let agent = self.active_agent();
        let id = field(agent, "id").to_owned();
        if agent["modelsState"] == "unknown" && self.asked != id {
            self.act("load_models", json!({"agentId":id}));
            self.asked = id;
        }
    }

    /// Picks a model. The level stays when the new one has it.
    pub(super) fn pick_model(&self, agent: &str, id: &str) {
        let list = items(&self.model, "agents").iter().find(|a| a["id"] == agent);
        let item = list
            .into_iter()
            .flat_map(|a| items(a, "models"))
            .find(|m| m["id"] == id)
            .unwrap_or(&Value::Null);
        // The agent's own model is picked as "yours", so it follows the agent's settings.
        let model = if item["own"] == true { "" } else { id };
        let now = field(&self.model, "effort");
        let effort = Some(now).filter(|e| items(item, "efforts").iter().any(|x| x == e));
        self.act(
            "pick",
            json!({"sessionId":self.model["sessionId"],"agentId":agent,"model":model,"effort":effort.unwrap_or_default()}),
        );
    }

    pub(super) fn star(&self, agent: &str, item: &Value, cx: &mut Context<Self>) {
        let list = items(&self.model, "agents").iter().find(|a| a["id"] == agent);
        let on = list.is_some_and(|agent| starred(&self.model, agent, item));
        self.act("favorite", json!({"agentId":agent,"model":item["id"],"on":!on}));
        cx.notify();
    }

    fn rail_button(&self, id: &str, name: &str, child: AnyElement, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let target = id.to_owned();
        div()
            .id(SharedString::from(format!("ai-rail-{id}")))
            .test_support()
            .role(Role::Tab)
            .aria_label(name.to_owned())
            .aria_selected(on)
            .size(px(32.))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .when(on, |el| el.bg(crate::theme::nav_selected_bg(cx)))
            .hover(|el| el.bg(crate::theme::row_surface_hover(cx)))
            .tooltip(tip::tip(name.to_owned(), true))
            .on_click(cx.listener(move |drawer, _, _, cx| {
                if let Some(picker) = &mut drawer.picker {
                    picker.rail = Rail {
                        agent: target.clone(),
                        all: false,
                    };
                    picker.selected = 0;
                    picker.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }))
            .child(child)
            .into_any_element()
    }

    fn model_row(&self, index: usize, choice: Choice<'_>, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let (menu_model, handler) = Self::commands(&self.model, Menu::Models, choice, cx);
        let click = handler.clone();
        let agent = choice.agent.unwrap_or(&Value::Null);
        let star = starred(&self.model, agent, choice.item);
        let own = choice.item["own"] == true;
        let (agent_id, item) = (field(agent, "id").to_owned(), choice.item.clone());
        let everywhere = picker.rail.agent == FAVORITES || !picker.input.read(cx).value().trim().is_empty();
        let group = SharedString::from(format!("ai-model-{index}"));
        let tooltip = [choice.label, choice.about, field(choice.item, "exact")]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let mut row = div()
            .id(("ai-choice", index))
            .test_support()
            .group(group.clone())
            .role(Role::ListBoxOption)
            .aria_label(choice.label.to_owned())
            .aria_selected(index == picker.selected)
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(SPACE_SM))
            .min_w_0()
            .h(px(CONTROL_HEIGHT))
            .px(px(SPACE_SM))
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .when(index == picker.selected, |r| r.bg(crate::theme::nav_selected_bg(cx)))
            .hover(|r| r.bg(crate::theme::row_surface_hover(cx)))
            .tooltip(tip::tip(tooltip, true))
            .on_click(move |_, window, cx| click(rows::Action::Custom(0), 0, window, cx))
            .when(everywhere, |r| r.child(picker::logo(agent, cx)))
            .child(div().min_w_0().truncate().child(choice.label.to_owned()))
            .when(own, |r| r.child(quiet_text(tr("ai.ui.is_default"), cx)))
            .child(div().flex_1())
            .when(!choice.item.is_null(), |r| {
                let label = tr(if star { "ai.ui.unfavorite" } else { "ai.ui.favorite" });
                r.child(
                    div()
                        .occlude()
                        .when(!star, |s| s.invisible().group_hover(group, |s| s.visible()))
                        .child(
                            tool(("ai-star", index), "star", label)
                                .xsmall()
                                .icon(
                                    icon("star")
                                        .size(px(12.))
                                        .when(star, |i| i.text_color(crate::theme::health("attention", cx))),
                                )
                                .on_click(cx.listener(move |d, _, _, cx| d.star(&agent_id, &item, cx))),
                        ),
                )
            })
            .when(choice.checked, |r| r.child(icon("check")))
            .when(index < 9, |r| r.child(quiet_text(&format!("Ctrl+{}", index + 1), cx)));
        if index == picker.selected {
            row = row.children(picker.key_menu.element());
        }
        row.context_menu(move |menu, window, cx| rows::row_menu(&menu_model, &handler, 0, menu, window, cx))
            .into_any_element()
    }

    /// How hard the picked model thinks: a column beside the list, or a line of its own when narrow.
    fn reasoning(&self, wide: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let item = current(&self.model, self.active_agent());
        let levels = levels(&self.model, item);
        if levels.is_empty() {
            return None;
        }
        let rows = levels.into_iter().enumerate().map(|(index, (id, name, on))| {
            div()
                .id(("ai-level", index))
                .test_support()
                .role(Role::RadioButton)
                .aria_label(name.clone())
                .aria_selected(on)
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(SPACE_XS))
                .h(px(if wide { CONTROL_HEIGHT } else { 26. }))
                .px(px(SPACE_SM))
                .rounded(cx.theme().radius)
                .cursor_pointer()
                .when(on, |r| r.bg(crate::theme::nav_selected_bg(cx)))
                .hover(|r| r.bg(crate::theme::row_surface_hover(cx)))
                .on_click(cx.listener(move |d, _, window, cx| {
                    let chat = &d.model;
                    d.act(
                        "pick",
                        json!({"sessionId":chat["sessionId"],"agentId":chat["agentId"],"model":chat["model"],"effort":id}),
                    );
                    d.back(window, cx);
                }))
                .child(div().when(wide, |t| t.flex_1()).min_w_0().truncate().child(name))
                .when(on && wide, |r| r.child(icon("check")))
        });
        let title = quiet_text(tr("ai.ui.reasoning"), cx).px(px(SPACE_SM)).py(px(SPACE_XS));
        let list = div().flex().gap(px(2.));
        let list = if wide {
            list.flex_col()
                .w(px(156.))
                .flex_shrink_0()
                .pl(px(SPACE_SM))
                .border_l_1()
        } else {
            list.flex_wrap().items_center().pt(px(SPACE_SM)).border_t_1()
        };
        Some(
            list.id("ai-reasoning")
                .test_support()
                .border_color(cx.theme().border)
                .child(title)
                .children(rows)
                .into_any_element(),
        )
    }

    pub(super) fn models(&self, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let query = picker.input.read(cx).value();
        let searching = !query.trim().is_empty();
        let (list, more) = choices(&self.model, &query, &picker.rail);
        let wide = self.host_size.get().width >= px(WIDE);
        let place = |id: &str| !searching && picker.rail.agent == id;
        let mut rail = div()
            .id("ai-rail")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(2.))
            .pr(px(SPACE_SM))
            .overflow_y_scroll()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(self.rail_button(
                FAVORITES,
                tr("ai.ui.favorites"),
                icon("star").size(px(16.)).into_any_element(),
                place(FAVORITES),
                cx,
            ));
        for agent in agents(&self.model) {
            let id = field(agent, "id");
            rail = rail.child(self.rail_button(id, field(agent, "name"), picker::logo(agent, cx), place(id), cx));
        }
        let shown = items(&self.model, "agents")
            .iter()
            .find(|a| a["id"] == picker.rail.agent.as_str());
        let mut body = div()
            .id("ai-choices")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .flex()
            .flex_col()
            .gap(px(2.));
        if list.is_empty() {
            let text = if searching {
                "ai.ui.no_results"
            } else {
                "ai.ui.no_favorites"
            };
            body = body.child(div().p(px(SPACE_SM)).child(notice::note(tr(text), cx)));
        }
        for (index, choice) in list.into_iter().enumerate() {
            body = body.child(self.model_row(index, choice, picker, cx));
        }
        if more > 0 {
            body = body.child(
                div().flex_shrink_0().child(
                    Button::new("ai-show-more")
                        .ghost()
                        .small()
                        .icon(icon("chevron-down"))
                        .label(trf("ai.ui.show_more", &[("count", &more.to_string())]))
                        .on_click(cx.listener(|d, _, _, cx| {
                            if let Some(picker) = &mut d.picker {
                                picker.rail.all = true;
                                cx.notify();
                            }
                        })),
                ),
            );
        }
        if shown.is_some_and(|agent| agent["modelsState"] == "loading") {
            body = body.child(div().p(px(SPACE_SM)).child(notice::note(tr("ai.ui.loading"), cx)));
        }
        // The levels are the picked model's: beside another agent's list they would mislead.
        let own = searching || picker.rail.agent == FAVORITES || self.model["agentId"] == picker.rail.agent.as_str();
        let reasoning = own.then(|| self.reasoning(wide, cx)).flatten();
        let (beside, below) = if wide { (reasoning, None) } else { (None, reasoning) };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(SPACE_SM))
                    .child(rail)
                    .child(body)
                    .children(beside),
            )
            .children(below)
            .into_any_element()
    }
}

fn quiet_text(text: &str, cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .text_size(px(FONT_CAPTION))
        .text_color(crate::theme::quiet(cx))
        .child(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{choices, current, json, levels, Rail, Value};

    fn model() -> Value {
        json!({"agentId":"a","model":"","effort":"","favorites":["b/two"],"agents":[
            {"id":"a","name":"Local","eligible":true,"models":[
                {"id":"one","name":"Tiny 5.6","about":"Quick edits","own":true,"efforts":["low","high"]},
                {"id":"old","name":"Tiny 5.5","about":"","more":true}]},
            {"id":"b","name":"Remote","eligible":true,"models":[{"id":"two","name":"Big","about":"Long work"}]},
            {"id":"c","name":"Hidden","eligible":false,"models":[{"id":"three","name":"Big","about":""}]}]})
    }
    fn shown(model: &Value, query: &str, agent: &str, all: bool) -> (Vec<String>, usize) {
        let rail = Rail {
            agent: agent.into(),
            all,
        };
        let (list, more) = choices(model, query, &rail);
        (list.iter().map(|c| c.label.to_owned()).collect(), more)
    }

    #[test]
    fn an_agent_lists_its_models_and_keeps_the_older_ones_behind_more() {
        let mut model = model();
        assert_eq!(shown(&model, "", "a", false), (vec!["Tiny 5.6".into()], 1));
        assert_eq!(shown(&model, "", "a", true).0.len(), 2);
        assert!(
            choices(
                &model,
                "",
                &Rail {
                    agent: "a".into(),
                    all: false
                }
            )
            .0[0]
                .checked,
            "its own is the one in use"
        );
        model["model"] = "old".into();
        let (list, more) = shown(&model, "", "a", false);
        assert_eq!((list.len(), more), (2, 0), "the one in use is never folded");
        assert_eq!(current(&model, &model["agents"][0])["name"], "Tiny 5.5");
    }

    #[test]
    fn a_search_looks_through_every_agent_that_can_chat_and_favorites_show_alone() {
        let model = model();
        assert_eq!(shown(&model, "BIG", "a", false).0, ["Big"]);
        assert_eq!(shown(&model, "tiny", "b", false).0.len(), 2);
        assert_eq!(shown(&model, "remote", "a", false).0.last().unwrap(), "Big");
        assert_eq!(shown(&model, "", "", false).0, ["Big"]);
    }

    #[test]
    fn a_models_own_level_is_marked_and_follows_the_agent() {
        let mut model = model();
        let item = json!({"efforts":["low","medium"],"defaultEffort":"medium"});
        let list = levels(&model, &item);
        assert_eq!((list.len(), list[1].0.as_str(), list[1].2), (2, "", true));
        assert_eq!(
            levels(&model, &model["agents"][0]["models"][0]).len(),
            3,
            "an unknown default is a choice of its own"
        );
        model["effort"] = "low".into();
        let list = levels(&model, &item);
        assert!(list[0].2 && !list[1].2);
        assert!(levels(&model, &json!({})).is_empty());
    }
}
