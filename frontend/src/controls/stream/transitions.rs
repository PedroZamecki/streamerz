//! OBS's transitions: the one in use, its time, the stingers made here, and the one a scene has of its
//! own. A stinger is drawn by the core; its frames come back as one picture to look at first.
use super::*;
use gpui_kit::component::switch::Switch;

/// The times offered for a transition, in milliseconds.
const TIMES: [u64; 7] = [150, 300, 500, 750, 1000, 1500, 2000];

/// A stinger being made: what is on its way, and the frames of the last preview.
#[derive(Default)]
pub(in super::super) struct Stinger {
    /// The action sent and not answered yet.
    busy: Option<&'static str>,
    frames: Option<Entity<StagePicture>>,
    note: String,
}

/// The transition of a scene, for its row's menu: the one in use, or one of its own.
pub(super) fn scene_commands(st: &Value, c: &Value, s: &Value) -> Vec<Value> {
    // The vertical canvas has a list of its own.
    let all = if c["vertical"] == true {
        &st["transitions"]["vertical"]
    } else {
        &st["transitions"]
    };
    if c["id"] != "main" && c["vertical"] != true || list(&all["list"]).len() < 2 || s["id"].is_null() {
        return vec![];
    }
    let own = &all["scenes"][text(&s["id"])]["transitionId"];
    let pick = |label: &str, to: &Value| {
        let mut cmd = command(
            "transition.scene",
            label,
            "",
            text(&s["id"]),
            json!({"transitionId": to, "connectionId": st["connectionId"], "generation": st["generation"]}),
        );
        cmd["checked"] = (own == to).into();
        cmd
    };
    let mut commands = vec![pick(tr("transitions.scene_default"), &Value::Null)];
    commands.extend(list(&all["list"]).iter().map(|t| pick(text(&t["name"]), &t["id"])));
    commands
}

/// Whether the vertical canvas has this one (`Some`), and uses it.
fn on_vertical(all: &Value, t: &Value) -> Option<bool> {
    let there = list(&all["vertical"]["list"]).iter().find(|v| v["id"] == t["id"])?;
    Some(there["current"] == true)
}

/// A transition's row: what can be done with it, the first on a double click.
fn commands(all: &Value, t: &Value, can_change: bool) -> Vec<Value> {
    let name = text(&t["name"]);
    let id = text(&t["id"]);
    let mut choose = command("transition.use", tr("transitions.use"), "check", id, json!({}));
    choose["enabled"] = (t["current"] != true).into();
    let mut out = vec![choose];
    if all["vertical"].is_object() && (all["vertical"]["follows"] != true || t["current"] == true) {
        let value = json!({"canvas": "vertical", "name": name});
        let mut there = command(
            "transition.use",
            tr("transitions.vertical_use"),
            "smartphone",
            id,
            value,
        );
        there["enabled"] = (on_vertical(all, t) != Some(true)).into();
        out.push(there);
    }
    if t["made"] == true && can_change {
        let value = json!({"look": t["look"], "name": name});
        out.push(command("local.stinger", tr("transitions.edit"), "pencil", id, value));
    }
    if can_change {
        let value = json!({"name": name});
        out.push(command("transition.remove", tr("btn.delete"), "trash-2", id, value));
    }
    out
}

/// The form of a new stinger filled in with one made before. OBS keeps a transition by its name, so
/// that stays; a page of its own changes only in what plays with it.
pub(super) fn filled(fields: &Value, look: &Value) -> Value {
    let own = look["own"] == true;
    list(fields)
        .iter()
        .filter(|f| !matches!(text(&f["key"]), "name" | "use"))
        .filter(|f| !own || matches!(text(&f["key"]), "sound" | "seconds"))
        .map(|f| {
            let mut f = f.clone();
            let value = &look[text(&f["key"])];
            if !value.is_null() {
                f["value"] = value.clone();
            }
            f
        })
        .collect()
}

impl Sections {
    fn transitions_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let all = self.model["studio"]["transitions"].clone();
        let can_change = all["canAdd"] == true;
        let tall = &all["vertical"];
        let width = dialog::fit_width(560., window) - 2. * SPACE_LG;
        let rows = list(&all["list"])
            .iter()
            .map(|t| {
                let on = t["current"] == true;
                let icon = if t["kind"] == "obs_stinger_transition" {
                    "film"
                } else {
                    "replace"
                };
                let status = json!({"health": if on { "up" } else { "off" }});
                let mut r = table_row(
                    text(&t["id"]),
                    text(&t["name"]),
                    icon,
                    &status,
                    commands(&all, t, can_change),
                );
                let kind = if on {
                    format!("{} ({})", text(&t["kindLabel"]), tr("transitions.used").to_lowercase())
                } else {
                    text(&t["kindLabel"]).to_owned()
                };
                if let Some(cells) = r["cells"].as_array_mut() {
                    cells.push(json!({"text": kind}));
                    if tall.is_object() {
                        let there = match on_vertical(&all, t) {
                            Some(true) => tr("transitions.used"),
                            Some(false) => tr("transitions.vertical_ready"),
                            None => "",
                        };
                        cells.push(json!({"text": there}));
                    }
                }
                r["selected"] = on.into();
                r
            })
            .collect::<Vec<_>>();
        let parts: &[f32] = if tall.is_object() {
            &[0.42, 0.33, 0.25]
        } else {
            &[0.56, 0.44]
        };
        let columns = [
            ("name", tr("studio.new_name")),
            ("kind", tr("field.type")),
            ("vertical", tr("transitions.vertical")),
        ];
        let columns = columns
            .into_iter()
            .zip(parts)
            .map(|((key, label), part)| json!({"key":key,"label":label,"width":(width * part).floor()}))
            .collect();
        let mut body = stack_col().child(notice::note(tr("transitions.about"), cx));
        body = body.child(self.studio_columns_table("transitions", columns, rows, (width, 8), window, cx));
        let time = if all["fixed"] == true {
            div()
                .text_color(theme::quiet(cx))
                .child(tr("transitions.own_time"))
                .into_any_element()
        } else {
            let now = all["ms"].as_u64().unwrap_or(0);
            let mut times = TIMES.to_vec();
            if now > 0 && !times.contains(&now) {
                times.push(now);
                times.sort_unstable();
            }
            let choices: Vec<Value> = times
                .into_iter()
                .map(|ms| {
                    let mut cmd = command("transition.duration", &ms.to_string(), "", "", json!({"ms": ms}));
                    cmd["checked"] = (ms == now).into();
                    cmd
                })
                .collect();
            let owner = cx.entity().downgrade();
            Button::new("transition-time")
                .small()
                .h(px(CONTROL_HEIGHT))
                .label(now.to_string())
                .dropdown_caret(true)
                .accessibility_label(tr("transitions.duration"))
                .dropdown_menu(move |menu, window, cx| popup(menu, &choices, &owner, window, cx))
                .into_any_element()
        };
        body = body.child(row().child(tr("transitions.duration")).child(time));
        if tall.is_object() {
            body = body.child(self.vertical_part(&all, cx));
        }
        if !can_change && all["local"] == true {
            body = body.child(self.module_setup(cx));
        }
        body
    }

    /// Whether the vertical canvas goes along, and what it uses when that is another one.
    fn vertical_part(&mut self, all: &Value, cx: &mut Context<Self>) -> Div {
        let tall = &all["vertical"];
        let follows = tall["follows"] == true;
        let now = list(&all["list"]).iter().find(|t| t["current"] == true);
        let mut part = stack_col().child(
            Switch::new("transitions-vertical")
                .checked(follows)
                .label(tr("transitions.vertical_follow"))
                .on_click(cx.listener(|p, on: &bool, _, _| {
                    p.studio_send("studio.preview", "", json!({"verticalTransitions": on}));
                })),
        );
        if let Some(now) = now.filter(|now| follows && on_vertical(all, now) != Some(true)) {
            let same = command(
                "transition.use",
                &trf("transitions.vertical_same", &[("name", text(&now["name"]))]),
                "smartphone",
                text(&now["id"]),
                json!({"canvas": "vertical", "name": now["name"]}),
            );
            let other = trf("transitions.vertical_other", &[("name", text(&tall["current"]))]);
            part = part.child(row().child(notice::note(&other, cx)).child(button(same, false, cx)));
        }
        part
    }

    pub(super) fn transitions_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        window.open_dialog(cx, move |shell, window, cx| {
            let (body, can_add) = page
                .update(cx, |p, cx| {
                    let can_add = p.model["studio"]["transitions"]["canAdd"] == true;
                    (p.transitions_body(window, cx), can_add)
                })
                .unwrap_or_else(|_| (stack_col(), false));
            let add = |id: &'static str, key: &'static str, icon: &str, fields: &'static str| {
                let owner = page.clone();
                Button::new(id)
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .icon(Icon::empty().path(SharedString::from(format!("icons/{icon}.svg"))))
                    .label(tr(key))
                    .on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |p, cx| {
                            let form = p.model["studio"]["transitions"][fields].clone();
                            p.stinger_dialog("", tr(key), form, window, cx);
                        });
                    })
            };
            let left = can_add.then(|| {
                row()
                    .child(add("stinger-new", "transitions.new", "plus", "fields"))
                    .child(add("stinger-file", "transitions.new_file", "film", "fileFields"))
                    .into_any_element()
            });
            let close = Button::new("transitions-close")
                .small()
                .h(px(CONTROL_HEIGHT))
                .primary()
                .label(tr("dialogs.close"))
                .on_click(|_, window, cx| dialog::dismiss(window, cx));
            dialog::shell(shell, tr("transitions.title"), 560., window, cx)
                .child(dialog::body(
                    div()
                        .id("transitions-body")
                        .max_h(px(dialog::fit_height(180., 160., 560., window)))
                        .overflow_y_scroll()
                        .child(body),
                ))
                .footer(dialog::footer(left, close, cx))
        });
    }

    /// The form of a stinger: a new one, a video file, or one made here (`item`).
    pub(super) fn stinger_dialog(
        &mut self,
        item: &str,
        title: &str,
        mut fields: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (i, field) in fields.as_array_mut().into_iter().flatten().enumerate() {
            if field["line"].is_null() {
                field["line"] = (i + 20).into();
            }
        }
        let drawn = fields
            .as_array()
            .is_some_and(|f| f.iter().any(|f| f["key"] == "seconds"));
        self.studio.forms.remove("create");
        self.studio.stinger = Stinger::default();
        let form = self.fields("create", list(&fields).to_vec(), window, cx);
        let (item, title, page) = (item.to_owned(), title.to_owned(), cx.entity().downgrade());
        let (new, sent) = (item.is_empty(), item.clone());
        window.open_dialog(cx, move |shell, window, cx| {
            let (busy, frames, note) = page
                .read_with(cx, |p, _| {
                    let s = &p.studio.stinger;
                    (s.busy, s.frames.clone(), s.note.clone())
                })
                .unwrap_or_default();
            let press = |id: &'static str, label: &'static str, action: &'static str| {
                let (owner, item) = (page.clone(), item.clone());
                Button::new(id)
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .label(tr(label))
                    .loading(busy == Some(action))
                    .disabled(busy.is_some())
                    .on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |p, cx| p.stinger_send(action, &item, window, cx));
                    })
            };
            let wide = dialog::fit_width(760., window) >= 700. && drawn;
            let hint = match busy {
                Some("transition.stinger") => tr("transitions.making"),
                Some("transition.preview") => tr("transitions.previewing"),
                _ if !note.is_empty() => &note,
                _ => tr("transitions.preview_hint"),
            };
            let look = drawn.then(|| {
                stack_col()
                    .when(wide, |d| d.w(px(340.)).flex_shrink_0())
                    .child(
                        div()
                            .w_full()
                            .h(px(if wide { 196. } else { 150. }))
                            .rounded(px(8.))
                            .overflow_hidden()
                            .bg(theme::row_surface(cx))
                            .children(frames),
                    )
                    .child(notice::note(hint, cx))
            });
            let content = div()
                .flex()
                .gap(px(SPACE_LG))
                .when(!wide, |d| d.flex_col())
                .child(div().flex_1().min_w_0().child(form.clone()))
                .children(look);
            let send = if drawn { "transition.stinger" } else { "transition.set" };
            let left =
                drawn.then(|| press("stinger-preview", "transitions.preview", "transition.preview").into_any_element());
            let label = if new { "transitions.add" } else { "transitions.save" };
            dialog::shell(shell, title.clone(), if drawn { 760. } else { 480. }, window, cx)
                .child(dialog::body(
                    div()
                        .id("stinger-body")
                        .max_h(px(dialog::fit_height(180., 160., 620., window)))
                        .overflow_y_scroll()
                        .child(content),
                ))
                .footer(dialog::footer(left, press("stinger-add", label, send).primary(), cx))
        });
        if drawn {
            // It opens with what the form says already drawn.
            self.stinger_send("transition.preview", &sent, window, cx);
        }
    }

    fn stinger_send(&mut self, action: &'static str, item: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.studio.forms.get("create") else {
            return;
        };
        let mut value = Value::Object(form.read(cx).by_key(cx));
        if action != "transition.preview" && item.is_empty() && text(&value["name"]).trim().is_empty() {
            window.push_notification(Notification::error(tr("studio.name_required")), cx);
            return;
        }
        self.studio.serial += 1;
        let st = &self.model["studio"];
        value["connectionId"] = st["connectionId"].clone();
        value["generation"] = st["generation"].clone();
        value["requestId"] = format!("{}-{}-{}", std::process::id(), self.route, self.studio.serial).into();
        self.studio.stinger.busy = Some(action);
        self.studio.stinger.note.clear();
        send(
            json!({"request":"StreamerzCoreAction","domain":"stream","action":action,"itemId":item,"value":value,
            "id":format!("{}:studio-frame:stinger-{action}",self.route)}),
        );
        cx.notify();
        window.refresh();
    }

    /// The answer to a preview or to a stinger made.
    pub(super) fn stinger_answer(&mut self, action: &str, v: &Value, window: &mut Window, cx: &mut Context<Self>) {
        self.studio.stinger.busy = None;
        if let Some(err) = crate::error::StreamerzError::from_response(v) {
            crate::controls::notice::raise(&err, window, cx);
            window.refresh();
            return;
        }
        let answer = if v["result"].is_object() { &v["result"] } else { v };
        self.studio.stinger.note = [&answer["warning"], &answer["next"], &answer["errors"][0]]
            .into_iter()
            .map(text)
            .find(|note| !note.is_empty())
            .unwrap_or_default()
            .to_owned();
        let done = action != "transition.preview" && answer["added"] != false;
        if done && window.has_active_dialog(cx) {
            dialog::dismiss(window, cx);
            self.studio.stinger = Stinger::default();
            self.studio.forms.remove("create");
        } else {
            let data = text(&answer["inlineImage"]["data"]);
            let picture = json!({"image": format!("data:image/png;base64,{data}")});
            self.studio.stinger.frames = frame_image(&picture, cx).map(|image| stage_picture(image, String::new(), cx));
        }
        window.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::{commands, filled, json, on_vertical, scene_commands};

    #[test]
    fn a_scene_shows_its_own_transition_from_the_list_of_its_canvas() {
        let st = json!({"transitions":{"list":[{"id":"f","name":"Fade"},{"id":"s","name":"Swoosh"}],
            "scenes":{"game":{"transitionId":"s","ms":null}},
            "vertical":{"list":[{"id":"c","name":"Cut"},{"id":"f","name":"Fade"}],"scenes":{"tall":{"transitionId":"f"}}}}});
        let shown = |scene: &str| {
            let menu = scene_commands(&st, &json!({"id":"main"}), &json!({"id":scene}));
            menu.iter().position(|c| c["checked"] == true)
        };
        assert_eq!((shown("game"), shown("chat")), (Some(2), Some(0)));
        assert!(scene_commands(&st, &json!({"id":"v"}), &json!({"id":"game"})).is_empty());
        let tall = scene_commands(&st, &json!({"id":"v","vertical":true}), &json!({"id":"tall"}));
        assert_eq!(tall.iter().position(|c| c["checked"] == true), Some(2));
        assert_eq!(tall[1]["label"], "Cut");
    }

    #[test]
    fn only_stingers_made_here_are_edited_and_nothing_changes_without_the_module() {
        let ids = |t: &serde_json::Value, can: bool| -> Vec<String> {
            commands(&json!({}), t, can)
                .iter()
                .map(|c| c["id"].as_str().unwrap().to_owned())
                .collect()
        };
        let fields = json!([{"key":"name","value":""},{"key":"style","value":"slats"},{"key":"sound","value":"a"},{"key":"use","value":true}]);
        let keys = |look: serde_json::Value| -> Vec<String> {
            let form = filled(&fields, &look);
            form.as_array()
                .unwrap()
                .iter()
                .map(|f| format!("{}={}", f["key"].as_str().unwrap(), f["value"]))
                .collect()
        };
        assert_eq!(
            keys(json!({"style":"waves","sound":""})),
            ["style=\"waves\"", "sound=\"\""]
        );
        assert_eq!(keys(json!({"style":"","sound":"b","own":true})), ["sound=\"b\""]);
        let made = json!({"id":"s","name":"Swoosh","made":true});
        assert_eq!(
            ids(&made, true),
            ["transition.use", "local.stinger", "transition.remove"]
        );
        assert_eq!(ids(&made, false), ["transition.use"]);
        assert_eq!(
            ids(&json!({"id":"f","made":false}), true),
            ["transition.use", "transition.remove"]
        );
        // The vertical canvas goes along, or has a choice of its own.
        let all = |follows: bool| json!({"vertical":{"follows":follows,"list":[{"id":"s","current":true},{"id":"f"}]}});
        let there = |all: serde_json::Value, t: serde_json::Value| {
            let found = commands(&all, &t, true)
                .into_iter()
                .find(|c| c["value"]["canvas"] == "vertical");
            found.map(|c| c["enabled"] == true)
        };
        assert_eq!(there(all(true), json!({"id":"f"})), None);
        assert_eq!(there(all(true), json!({"id":"f","current":true})), Some(true));
        assert_eq!(there(all(false), json!({"id":"s"})), Some(false));
        assert_eq!(on_vertical(&all(false), &json!({"id":"other"})), None);
    }
}
