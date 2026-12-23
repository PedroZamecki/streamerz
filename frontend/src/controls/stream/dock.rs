//! Each canvas owns its own selection, destinations and menus. Viewing a
//! second canvas never changes the program scene or hides the other lists.
use super::*;

fn scope(st: &Value, c: &Value) -> Value {
    json!({"canvasId":c["id"],"sceneId":c["inspectedId"],"revision":st["revision"],
        "connectionId":st["connectionId"],"generation":st["generation"]})
}

fn creation(st: &Value, c: &Value) -> (Value, Vec<Value>) {
    let scope = scope(st, c);
    let mut scene = Value::Null;
    let mut add = Vec::new();
    for option in list(&st["create"]) {
        let mut value = scope.clone();
        for key in ["kind", "fields", "pages"] {
            value[key] = option[key].clone();
        }
        let cmd = command("local.create", text(&option["label"]), text(&option["icon"]), "", value);
        if option["kind"] == "scene" {
            scene = cmd;
        } else {
            add.push(cmd);
        }
    }
    let existing: Vec<_> = list(&st["inputs"])
        .iter()
        .map(|input| {
            let mut value = scope.clone();
            value["kind"] = "existing".into();
            value["sourceId"] = input["id"].clone();
            command("layer.create", text(&input["name"]), "layers", "", value)
        })
        .collect();
    if !existing.is_empty() {
        add.insert(
            0,
            json!({"label":tr("studio.existing"),"icon":"layers","items":existing}),
        );
    }
    (scene, add)
}

fn scene_commands(st: &Value, c: &Value, s: &Value) -> Vec<Value> {
    let mut target = scope(st, c);
    target["name"] = s["name"].clone();
    let mut commands: Vec<_> = list(&s["actions"])
        .iter()
        .map(|a| {
            let mut cmd = bind(a, text(&s["id"]), target.clone());
            cmd["inline"] = (a["id"] == "scene.activate" && a["icon"] == "play").into();
            cmd
        })
        .collect();
    // The row's menu opens them from their places after it (`rows::row_menu`).
    let mut within = |id: &str, key: &'static str, icon: &str, inner: Vec<Value>| {
        if inner.is_empty() {
            return;
        }
        let first = commands.len() + 1;
        let places: Vec<_> = (first..first + inner.len()).collect();
        commands.push(json!({"id":id,"label":tr(key),"icon":icon,"places":places}));
        commands.extend(inner.into_iter().map(|mut cmd| {
            cmd["within"] = true.into();
            cmd
        }));
    };
    let key = if c["vertical"] == true {
        "studio.links"
    } else {
        "studio.linked_vertical"
    };
    within("local.linked", key, "link", link_commands(st, c, s));
    let own = transitions::scene_commands(st, c, s);
    within("local.scene_transition", "transitions.scene", "film", own);
    commands
}

/// The links of a scene, as Aitum Vertical's own menu has them: on a vertical scene, a check for each main
/// scene that brings it on. On a main scene, the vertical one it brings on.
fn link_commands(st: &Value, c: &Value, s: &Value) -> Vec<Value> {
    let vertical = find(&st["canvases"], text(&st["secondaryCanvasId"]));
    if vertical.is_null() || s["id"].is_null() {
        return vec![];
    }
    let linked = |main: &Value| {
        list(&st["sceneLinks"])
            .iter()
            .find(|l| l["main"] == *main)
            .map_or(Value::Null, |l| l["vertical"].clone())
    };
    let link = |label: &str, main: &Value, to: Value, on: bool| {
        let mut value = scope(st, vertical);
        value["verticalId"] = to;
        let mut cmd = command("scene.link", label, "", text(main), value);
        cmd["checked"] = on.into();
        cmd
    };
    let mut commands = vec![];
    if c["vertical"] == true {
        for main in list(&st["canvases"][0]["scenes"]) {
            let now = linked(&main["id"]);
            let on = now == s["id"];
            let mut label = text(&main["name"]).to_owned();
            if !on && !now.is_null() {
                label = format!("{label} ({})", text(&find(&vertical["scenes"], text(&now))["name"]));
            }
            let to = if on { Value::Null } else { s["id"].clone() };
            commands.push(link(&label, &main["id"], to, on));
        }
    } else {
        let now = linked(&s["id"]);
        commands.push(link(tr("studio.link_none"), &s["id"], Value::Null, now.is_null()));
        for v in list(&vertical["scenes"]) {
            commands.push(link(text(&v["name"]), &s["id"], v["id"].clone(), now == v["id"]));
        }
    }
    // Without the module Streamerz switches them itself: what that means, and how OBS can do it.
    if c["vertical"] == true && st["nativeLinks"] != true {
        let mut target = scope(st, c);
        target["name"] = s["name"].clone();
        commands.push(json!({"separator":true}));
        commands.push(command(
            "local.links",
            tr("studio.links_in_obs"),
            "link",
            text(&s["id"]),
            target,
        ));
    }
    commands
}

/// The scenes on the other canvas a scene is linked with, for its row.
fn partners(st: &Value, c: &Value, s: &Value) -> String {
    let (own, other, scenes) = if c["vertical"] == true {
        ("vertical", "main", &st["canvases"][0]["scenes"])
    } else {
        let vertical = find(&st["canvases"], text(&st["secondaryCanvasId"]));
        ("main", "vertical", &vertical["scenes"])
    };
    let names: Vec<_> = list(&st["sceneLinks"])
        .iter()
        .filter(|l| l[own] == s["id"])
        .map(|l| text(&find(scenes, text(&l[other]))["name"]))
        .filter(|n| !n.is_empty())
        .collect();
    names.join(", ")
}

pub(super) fn shortcut(row: &Value, key: &str) -> Option<usize> {
    let cmds = list(&row["commands"]);
    let ids: &[&str] = match key {
        "delete" => &["layer.remove", "scene.remove"],
        "f2" => &["layer.rename", "scene.rename"],
        "enter" => &["scene.inspect", "layer.edit", "local.properties"],
        "space" => &["layer.visible"],
        _ => return None,
    };
    ids.iter()
        .find_map(|id| cmds.iter().position(|cmd| cmd["id"] == *id && cmd["enabled"] != false))
}

impl Sections {
    pub(super) fn links_dialog(&mut self, cmd: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.entity().downgrade();
        let name = text(&cmd["value"]["name"]).to_owned();
        let canvas = cmd["value"]["canvasId"].clone();
        let target = cmd["itemId"].clone();
        window.open_dialog(cx, move |shell, window, cx| {
            let native = owner
                .upgrade()
                .is_some_and(|page| page.read(cx).model["studio"]["nativeLinks"] == true);
            let hint = if native {
                "studio.link_hint_native"
            } else {
                "studio.link_hint"
            };
            let body = owner
                .update(cx, |page, cx| {
                    let mut body = stack_col().child(notice::note(&trf(hint, &[("name", &name)]), cx));
                    let st = &page.model["studio"];
                    if !native && st["module"]["links"] != true {
                        body = body.child(page.module_setup(cx));
                    }
                    let c = find(&st["canvases"], text(&canvas));
                    let scene = find(&c["scenes"], text(&target));
                    for s in list(&st["canvases"][0]["scenes"]) {
                        let linked = list(&st["sceneLinks"]).iter().find(|l| l["main"] == s["id"]);
                        let checked = linked.is_some_and(|l| l["vertical"] == target);
                        let mut v = scope(st, c);
                        v["verticalId"] = if checked { Value::Null } else { target.clone() };
                        let id = text(&s["id"]).to_owned();
                        let page = owner.clone();
                        let mut label = text(&s["name"]).to_owned();
                        if let Some(other) = linked.filter(|_| !checked) {
                            label.push_str(&format!(
                                " ({})",
                                text(&find(&c["scenes"], text(&other["vertical"]))["name"])
                            ));
                        }
                        let mut line = row().justify_between();
                        let import =
                            checked && linked.is_some_and(|l| l["native"] == false) && st["module"]["adopt"] == true;
                        let adopt = import.then(|| {
                            let mut save = v.clone();
                            save["adopt"] = true.into();
                            save["verticalId"] = target.clone();
                            command("scene.link", tr("module.adopt"), "save", &id, save)
                        });
                        line = line.child(
                            gpui_kit::component::checkbox::Checkbox::new(SharedString::from(id.clone()))
                                .small()
                                .checked(checked)
                                .label(label)
                                .disabled(scene.is_null())
                                .on_click(move |_, window, cx| {
                                    let _ = page.update(cx, |p, _| p.studio_send("scene.link", &id, v.clone()));
                                    window.refresh();
                                }),
                        );
                        if let Some(adopt) = adopt {
                            line = line.child(button(adopt, false, cx));
                        }
                        body = body.child(line);
                    }
                    body
                })
                .unwrap_or_else(|_| stack_col());
            let close = Button::new("links-done")
                .small()
                .primary()
                .label(tr("dialogs.close"))
                .on_click(|_, window, cx| dialog::dismiss(window, cx));
            dialog::shell(shell, tr("studio.links"), 480., window, cx)
                .child(dialog::body(
                    div()
                        .id("link-body")
                        .max_h(px(dialog::fit_height(180., 140., 520., window)))
                        .overflow_y_scroll()
                        .child(body),
                ))
                .footer(dialog::footer(None, close, cx))
        });
    }

    pub(super) fn dock(
        &mut self,
        st: &Value,
        canvas: &Value,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let vertical = find(&st["canvases"], text(&st["secondaryCanvasId"]));
        let dual = !self.studio.single_canvas && vertical["inspectedId"].is_string();
        let panes = if dual {
            vec![&st["canvases"][0], vertical]
        } else {
            vec![canvas]
        };
        let paired = dual && width >= 824.;
        let beside = if dual { width >= 1060. } else { width >= 720. };
        let mixer_w = if beside {
            if dual {
                (width * 0.21).floor()
            } else {
                (width * 0.38).floor()
            }
        } else {
            width
        };
        let available = if beside { width - mixer_w - SPACE_SM } else { width };
        let pair_width = if paired {
            ((available - SPACE_SM) / 2.).floor()
        } else {
            available
        };
        let sw = (pair_width * 0.45).floor();
        let lw = pair_width - sw - SPACE_SM;
        let limit = if dual && !paired {
            if f32::from(window.viewport_size().height) < 750. {
                2
            } else {
                3
            }
        } else {
            5
        };
        let cache = if dual { "both" } else { text(&canvas["id"]) };
        let cached = self
            .studio
            .dock_layout
            .as_ref()
            .is_some_and(|(id, w)| id == cache && *w == width);
        self.studio.dock_layout = Some((cache.to_owned(), width));
        let mut tables = div()
            .flex()
            .gap(px(SPACE_SM))
            .items_start()
            .when(!paired, |d| d.flex_col());
        for c in panes {
            let tall = c["vertical"] == true;
            let (sk, lk, scene_title, layer_title) = if tall {
                (
                    "vertical-scenes",
                    "vertical-layers",
                    "studio.v_scenes",
                    "studio.v_sources",
                )
            } else {
                ("scenes", "layers", "studio.scenes", "studio.sources")
            };
            let scene = scene_of(c);
            let (scene_table, layer_table) = if cached {
                let reuse = |key: &'static str| {
                    let table = self.studio.tables[key].clone();
                    Self::table_view(key, table, limit)
                };
                (reuse(sk), reuse(lk))
            } else {
                let scenes = list(&c["scenes"])
                    .iter()
                    .map(|s| {
                        let mut r = table_row(
                            text(&s["id"]),
                            text(&s["name"]),
                            "layers",
                            &s["status"],
                            scene_commands(st, c, s),
                        );
                        r["selected"] = s["loaded"].clone();
                        let mut tip = format!("{} ({})", text(&s["name"]), text(&s["status"]["label"]));
                        let partners = partners(st, c, s);
                        if !partners.is_empty() {
                            r["cells"][0]["mark"] = "link".into();
                            tip = format!("{tip}\n{}", trf("studio.linked_with", &[("names", &partners)]));
                        }
                        r["cells"][0]["tip"] = tip.into();
                        r
                    })
                    .collect();
                let mut layers = vec![];
                add_layers(list(&scene["items"]), &scope(st, c), &mut layers);
                (
                    self.studio_table(sk, tr(scene_title), scenes, (sw, limit), window, cx),
                    self.studio_table(lk, tr(layer_title), layers, (lw, limit), window, cx),
                )
            };
            let (new_scene, add) = creation(st, c);
            let mut scenes = row()
                .flex_nowrap()
                .gap(px(SPACE_XS))
                .child(button(new_scene, sw < 214., cx));
            let mut sources = row().flex_nowrap().gap(px(SPACE_XS)).child(menu_with_label(
                if tall { "add-tall" } else { "add-wide" },
                "studio.add_source",
                "plus",
                add,
                lw >= if c["id"] == self.studio.canvas && !self.studio.selected.is_empty() {
                    246.
                } else {
                    146.
                },
                cx,
            ));
            for b in scene_commands(st, c, scene) {
                if matches!(text(&b["id"]), "scene.rename" | "scene.remove") {
                    scenes = scenes.child(button(b, true, cx));
                }
            }
            let links = link_commands(st, c, scene);
            if !links.is_empty() {
                let (id, key) = if tall {
                    ("links-tall", "studio.links")
                } else {
                    ("links-wide", "studio.linked_vertical")
                };
                scenes = scenes.child(menu_button(id, key, "link", links, cx));
            }
            if c["id"] == self.studio.canvas {
                if let Some(item) = layer(list(&scene["items"]), &self.studio.selected) {
                    for mut b in layer_commands(item, &scope(st, c)) {
                        if matches!(
                            text(&b["id"]),
                            "layer.edit" | "layer.up" | "layer.down" | "layer.remove"
                        ) {
                            b["location"] = "dock".into();
                            sources = sources.child(button(b, true, cx));
                        }
                    }
                }
            }
            tables = tables.child(
                div()
                    .flex()
                    .gap(px(SPACE_SM))
                    .child(stack_col().gap(px(SPACE_XS)).w(px(sw)).child(scene_table).child(scenes))
                    .child(
                        stack_col()
                            .gap(px(SPACE_XS))
                            .w(px(lw))
                            .child(layer_table)
                            .child(sources),
                    ),
            );
        }
        div()
            .flex()
            .items_start()
            .gap(px(SPACE_SM))
            .when(!beside, |d| d.flex_col())
            .child(tables)
            .child(self.mixer(st, mixer_w, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{creation, json, link_commands, partners, scene_commands, shortcut};
    #[test]
    fn links_are_checked_from_both_sides_and_name_the_scene_that_holds_them() {
        let mut st = json!({"revision":7,"nativeLinks":true,"secondaryCanvasId":"v","canvases":[
            {"id":"main","scenes":[{"id":"game","name":"Game"},{"id":"brb","name":"BRB"},{"id":"end","name":"End"}]},
            {"id":"v","vertical":true,"inspectedId":"tall","scenes":[{"id":"tall","name":"Tall"},{"id":"soon","name":"Soon"}]}],
            "sceneLinks":[{"main":"game","vertical":"tall"},{"main":"brb","vertical":"soon"}]});
        let tall = &st["canvases"][1]["scenes"][0];
        let menu = link_commands(&st, &st["canvases"][1], tall);
        let shown: Vec<_> = menu
            .iter()
            .map(|c| (c["label"].as_str().unwrap(), c["checked"] == true))
            .collect();
        assert_eq!(shown, [("Game", true), ("BRB (Soon)", false), ("End", false)]);
        assert!(menu[0]["value"]["verticalId"].is_null(), "a checked one is unlinked");
        assert_eq!(
            (&menu[2]["itemId"], &menu[2]["value"]["verticalId"]),
            (&json!("end"), &json!("tall"))
        );
        assert_eq!(menu[2]["value"]["canvasId"], "v");
        let game = &st["canvases"][0]["scenes"][0];
        let menu = link_commands(&st, &st["canvases"][0], game);
        assert_eq!(menu.iter().position(|c| c["checked"] == true), Some(1));
        assert_eq!(menu[2]["value"]["verticalId"], "soon");
        assert_eq!(partners(&st, &st["canvases"][1], tall), "Game");
        let row = scene_commands(&st, &st["canvases"][0], game);
        assert_eq!(row[0]["places"], json!([1, 2, 3]));
        st["nativeLinks"] = false.into();
        let menu = link_commands(&st, &st["canvases"][1], &st["canvases"][1]["scenes"][0]);
        assert_eq!(menu.last().unwrap()["id"], "local.links");
        st["secondaryCanvasId"] = json!(null);
        assert!(link_commands(&st, &st["canvases"][0], &st["canvases"][0]["scenes"][0]).is_empty());
    }
    #[test]
    fn both_docks_create_on_their_own_canvas_and_reuse_by_id() {
        let st =
            json!({"revision":7,"create":[{"kind":"scene"},{"kind":"image"}],"inputs":[{"id":"cam","name":"Camera"}]});
        for id in ["main", "vertical"] {
            let (scene, items) = creation(&st, &json!({"id":id,"inspectedId":"off-air"}));
            assert_eq!(scene["value"]["canvasId"], id);
            assert_eq!(items[1]["value"]["sceneId"], "off-air");
            assert_eq!(items[0]["items"][0]["value"]["sourceId"], "cam");
            assert_eq!(items[0]["items"][0]["value"]["canvasId"], id);
        }
    }
    #[test]
    fn keys_follow_enabled_commands_and_never_activate_program() {
        let row = json!({"commands":[{"id":"scene.activate"},{"id":"scene.inspect"},{"id":"scene.remove","enabled":false},{"id":"scene.rename"}]});
        assert_eq!(shortcut(&row, "enter"), Some(1));
        assert_eq!(shortcut(&row, "delete"), None);
        assert_eq!(shortcut(&row, "f2"), Some(3));
        assert_eq!(
            shortcut(&json!({"commands":[{"id":"layer.remove"}]}), "delete"),
            Some(0)
        );
    }
}
