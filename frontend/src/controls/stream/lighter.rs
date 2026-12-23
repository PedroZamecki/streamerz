//! What can make OBS lighter: a film or a picture in the place of a page that never changes, and a few
//! settings. Each is shown with what it brings, done only when ticked, and can be put back.
use super::*;
use crate::controls::list::List;
use gpui_kit::component::checkbox::Checkbox;

/// What was made: its row, and what can be done with it.
fn made_row(m: &Value) -> Value {
    let ids = json!({"ids": [m["id"]]});
    let mut commands = vec![];
    if m["changed"] == true || m["heavy"] == true {
        commands.push(command(
            "lighter.again",
            tr("lighter.again"),
            "refresh-cw",
            "",
            ids.clone(),
        ));
    }
    commands.push(command("lighter.undo", tr("lighter.undo"), "rotate-ccw", "", ids));
    let (health, how) = if m["unfinished"] == true {
        ("attention", tr("lighter.is_unfinished").to_owned())
    } else if m["changed"] == true {
        ("attention", trf("lighter.is_changed", &[("label", text(&m["label"]))]))
    } else if m["heavy"] == true {
        ("attention", trf("lighter.is_heavy", &[("label", text(&m["label"]))]))
    } else {
        ("up", text(&m["label"]).to_owned())
    };
    let icon = match text(&m["kind"]) {
        "film" => "film",
        "picture" => "image",
        _ => "sliders-horizontal",
    };
    let mut row = table_row(
        text(&m["id"]),
        text(&m["name"]),
        icon,
        &json!({"health": health}),
        commands,
    );
    if let Some(cells) = row["cells"].as_array_mut() {
        cells.push(json!({"text": how}));
    }
    row
}

/// The ids that are ticked: as the core suggests, unless the person said otherwise.
fn ticked(rows: &Value, said: &HashMap<String, bool>) -> Vec<Value> {
    let on = |r: &&Value| said.get(text(&r["id"])).copied().unwrap_or(r["ticked"] == true);
    list(rows).iter().filter(on).map(|r| r["id"].clone()).collect()
}

impl Sections {
    fn lighter_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let all = self.model["studio"]["lighter"].clone();
        let busy = matches!(text(&all["state"]), "looking" | "making");
        let mut body = stack_col().child(notice::note(tr("lighter.about"), cx));
        if !text(&all["refused"]).is_empty() {
            body = body.child(notice::info(text(&all["refused"]), cx));
        }
        if busy {
            let (done, of) = (num(&all["done"]), num(&all["of"]));
            let name = text(&all["now"]);
            let line = if all["state"] == "looking" {
                trf(
                    "lighter.looking",
                    &[("done", &format!("{done:.0}")), ("of", &format!("{of:.0}"))],
                )
            } else {
                let at = format!("{:.0}", done + 1.);
                trf(
                    "lighter.making",
                    &[("name", name), ("at", &at), ("of", &format!("{of:.0}"))],
                )
            };
            let share = ((done + num(&all["share"])) / of.max(1.) * 100.).clamp(0., 100.);
            let icon = if all["state"] == "looking" { "search" } else { "film" };
            let progress = json!({"label": line.trim(), "percent": share, "icon": icon});
            body = body.children(List::progress_bar(&progress, cx));
        }
        for f in list(&all["failed"]) {
            let line = [text(&f["name"]), text(&f["why"])];
            let line = if line[0].is_empty() {
                line[1].to_owned()
            } else {
                line.join(": ")
            };
            body = body.child(notice::info(&line, cx));
        }
        if !text(&all["hint"]).is_empty() {
            body = body.child(notice::info(text(&all["hint"]), cx));
        }
        let rows = list(&all["rows"]);
        let none = rows.is_empty() && list(&all["made"]).is_empty() && list(&all["failed"]).is_empty();
        if none && all["state"] == "ready" {
            body = body.child(notice::info(tr("lighter.nothing"), cx));
        }
        for r in rows {
            let id = text(&r["id"]).to_owned();
            let on = !ticked(&json!([r]), &self.studio.lighter).is_empty();
            let about = notice::note(text(&r["text"]), cx);
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        Checkbox::new(SharedString::from(format!("lighter-{id}")))
                            .label(text(&r["name"]).to_owned())
                            .checked(on)
                            .disabled(busy)
                            .on_click(cx.listener(move |p, on: &bool, window, cx| {
                                p.studio.lighter.insert(id.clone(), *on);
                                cx.notify();
                                window.refresh();
                            })),
                    )
                    .child(about.pl(px(24.))),
            );
        }
        let made = list(&all["made"]);
        if !made.is_empty() {
            let width = dialog::fit_width(640., window) - 2. * SPACE_LG;
            let columns = vec![
                json!({"key":"name","label":tr("studio.profile_source"),"width":(width * 0.5).floor()}),
                json!({"key":"how","label":tr("lighter.how"),"width":(width * 0.5).floor()}),
            ];
            let rows = made.iter().map(made_row).collect();
            body = body
                .child(heading(tr("lighter.made"), cx))
                .child(self.studio_columns_table("lighter", columns, rows, (width, 6), window, cx));
        }
        let stay = list(&all["stay"]);
        if !stay.is_empty() {
            body = body.child(heading(tr("lighter.stay"), cx));
            let mut lines = div().flex().flex_col().gap(px(SPACE_XS));
            for s in stay {
                let line = trf(
                    "lighter.stay_line",
                    &[("name", text(&s["name"])), ("why", text(&s["why"]))],
                );
                lines = lines.child(notice::note(&line, cx));
            }
            body = body.child(lines);
        }
        body
    }

    pub(super) fn lighter_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        self.studio.lighter.clear();
        let now = &self.model["studio"]["lighter"];
        if text(&now["refused"]).is_empty() && text(&now["state"]).is_empty() {
            self.studio_send("lighter.check", "", json!({}));
        }
        window.open_dialog(cx, move |shell, window, cx| {
            let (body, all, picked) = page
                .update(cx, |p, cx| {
                    let body = p.lighter_body(window, cx);
                    let all = p.model["studio"]["lighter"].clone();
                    let picked = ticked(&all["rows"], &p.studio.lighter);
                    (body, all, picked)
                })
                .unwrap_or_else(|_| (stack_col(), Value::Null, vec![]));
            let busy = matches!(text(&all["state"]), "looking" | "making");
            let refused = !text(&all["refused"]).is_empty();
            let press = |id: &'static str, label: String, value: Value| {
                let owner = page.clone();
                Button::new(id)
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .label(label)
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |p, _| p.studio_send(id, "", value.clone()));
                    })
            };
            let left = if busy {
                press("lighter.stop", tr("lighter.stop").into(), json!({}))
            } else {
                press("lighter.check", tr("lighter.look_again").into(), json!({})).disabled(refused)
            };
            let close = Button::new("lighter-close")
                .small()
                .h(px(CONTROL_HEIGHT))
                .label(tr("dialogs.close"))
                .on_click(|_, window, cx| dialog::dismiss(window, cx));
            let count = picked.len().to_string();
            let apply = press(
                "lighter.apply",
                trf("lighter.apply", &[("count", &count)]),
                json!({"ids": picked}),
            );
            let right = row()
                .child(if picked.is_empty() { close.primary() } else { close })
                .when(!picked.is_empty(), |r| {
                    r.child(apply.primary().disabled(busy || refused))
                });
            dialog::shell(shell, tr("lighter.title"), 640., window, cx)
                .child(dialog::body(
                    div()
                        .id("lighter-body")
                        .max_h(px(dialog::fit_height(180., 160., 620., window)))
                        .overflow_y_scroll()
                        .child(body),
                ))
                .footer(dialog::footer(Some(left.into_any_element()), right, cx))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{json, made_row, ticked};
    use std::collections::HashMap;

    #[test]
    fn what_is_suggested_is_ticked_until_the_person_says_otherwise() {
        let rows = json!([{"id":"a","ticked":true},{"id":"b","ticked":false},{"id":"c","ticked":true}]);
        assert_eq!(ticked(&rows, &HashMap::new()), ["a", "c"]);
        let said = HashMap::from([("a".into(), false), ("b".into(), true)]);
        assert_eq!(ticked(&rows, &said), ["b", "c"]);
    }

    #[test]
    fn a_film_of_an_older_look_can_be_made_again() {
        let ids = |m: serde_json::Value| -> Vec<String> {
            let row = made_row(&m);
            let commands = row["commands"].as_array().unwrap().clone();
            commands.iter().map(|c| c["id"].as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(ids(json!({"id":"x","name":"Sky","kind":"film"})), ["lighter.undo"]);
        let old = json!({"id":"x","name":"Sky","kind":"film","changed":true});
        assert_eq!(ids(old), ["lighter.again", "lighter.undo"]);
    }
}
