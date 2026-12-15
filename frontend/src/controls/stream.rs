//! The Stream page shares its forms, cards, replies and navigation with Sections.
use super::*;
use crate::controls::{body, dialog, health, notice, overlay, rows::Action, tabs};
use crate::i18n::{tr, trf};
use std::{
    rc::Rc,
    sync::{atomic::Ordering, Arc},
    time::Duration,
};

#[derive(Default)]
pub(super) struct Studio {
    tab: String,
    right: String,
    canvas: String,
    dual: Option<bool>,
    selected: String,
    doctor: String,
    editing: bool,
    drawer: bool,
    serial: u64,
    tables: HashMap<&'static str, Entity<TableState<Rows>>>,
    forms: HashMap<String, Entity<Form>>,
    feed: Feed,
    drag: Option<Gesture>,
}

#[derive(Default)]
struct Feed {
    fps: u64,
    paused: bool,
    serial: u64,
    flight: Option<(String, String)>,
    images: HashMap<String, Arc<RenderImage>>,
    failed: Vec<String>,
    next: Option<Task<()>>,
}

struct Gesture {
    start: Point<Pixels>,
    delta: (f32, f32),
    scale: f32,
    layer: String,
    revision: Value,
}

fn text(v: &Value) -> &str {
    v.as_str().or_else(|| v["text"].as_str()).unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn find<'a>(v: &'a Value, id: &str) -> &'a Value {
    list(v).iter().find(|row| row["id"] == id).unwrap_or(&Value::Null)
}
fn stack_col() -> Div {
    div().flex().flex_col().min_w_0().gap(px(SPACE_SM))
}
fn row() -> Div {
    div().flex().items_center().min_w_0().flex_wrap().gap(px(SPACE_SM))
}
fn heading(title: &str, cx: &App) -> Div {
    div()
        .text_size(px(FONT_SECTION_TITLE))
        .line_height(px(LINE_SECTION_TITLE))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::strong(cx))
        .child(title.to_owned())
}
fn state(v: &Value, cx: &App) -> Div {
    let (icon, tone) = health::appearance(text(&v["health"]), cx);
    row()
        .gap(px(SPACE_XS))
        .text_color(tone)
        .child(Icon::empty().path(format!("icons/{icon}.svg")).small())
        .child(text(&v["label"]).to_owned())
}

fn command(id: &str, label: &str, icon: &str, item: &str, value: Value) -> Value {
    json!({"studio":true,"id":id,"label":label,"icon":icon,"itemId":item,"value":value})
}
fn local(id: &str, key: &'static str, icon: &str) -> Value {
    command(id, tr(key), icon, "", json!({}))
}
fn bind(a: &Value, item: &str, mut value: Value) -> Value {
    if let Some(extra) = a["value"].as_object() {
        for (k, v) in extra {
            value[k] = v.clone();
        }
    }
    let mut b = command(text(&a["id"]), text(&a["label"]), text(&a["icon"]), item, value);
    b["enabled"] = a["enabled"].clone();
    b["primary"] = a["primary"].clone();
    b["reason"] = a["reason"].clone();
    if a["form"].is_string() {
        b["form"] = a["form"].clone();
        b["studio"] = false.into();
    }
    b
}

fn button(b: Value, short: bool, cx: &Context<Sections>) -> Button {
    let label = text(&b["label"]).to_owned();
    let icon = text(&b["icon"]).to_owned();
    let tip = if b["reason"].is_object() {
        text(&b["reason"])
    } else {
        &label
    }
    .to_owned();
    let id = SharedString::from(format!("studio-{}-{}-{}", text(&b["id"]), text(&b["itemId"]), label));
    let button = Button::new(id)
        .small()
        .h(px(CONTROL_HEIGHT))
        .when(b["primary"] == true, |b| b.primary())
        .accessibility_label(label.clone())
        .tooltip(tip)
        .disabled(b["enabled"] == false)
        .on_click(cx.listener(move |page, _, window, cx| page.press(b.clone(), window, cx)));
    body::with_body(
        button,
        (!icon.is_empty()).then_some(icon.as_str()),
        (!short).then_some(label),
        cx,
    )
}

fn name_of(canvas: &Value) -> String {
    if canvas["size"].is_null() {
        return text(&canvas["name"]).into();
    }
    trf(
        "studio.size",
        &[
            ("name", text(&canvas["name"])),
            ("width", &canvas["size"]["width"].to_string()),
            ("height", &canvas["size"]["height"].to_string()),
        ],
    )
}

fn table_row(id: &str, name: &str, icon: &str, status: &Value, commands: Vec<Value>) -> Value {
    json!({"id":id,"name":name,"commands":commands,"cells":[{"text":name,"icon":icon,"health":status["health"],"tip":name}]})
}

impl Sections {
    pub(super) fn sync_studio(&mut self, model: &Value, window: &mut Window, _cx: &mut Context<Self>) {
        let st = &model["studio"];
        let old = &self.model["studio"];
        if st["connectionId"] != old["connectionId"]
            || st["generation"] != old["generation"]
            || st["cutout"].is_object() != old["cutout"].is_object()
        {
            self.studio.feed.clear(window);
            self.studio.forms.clear();
            self.studio.drag = None;
        }
        if st["revision"] != old["revision"] {
            self.studio.drag = None;
        }
        if st["cutout"] != old["cutout"] {
            self.studio.forms.retain(|key, _| !key.starts_with("cutout"));
        }
        if find(&st["canvases"], &self.studio.canvas).is_null() {
            self.studio.canvas = "main".into();
        }
        if st["canvases"] != old["canvases"] {
            self.studio.feed.discard(window);
        }
    }

    fn studio_send(&mut self, id: &str, item: &str, mut value: Value) {
        let st = &self.model["studio"];
        for k in ["connectionId", "generation", "revision"] {
            if value[k].is_null() {
                value[k] = st[k].clone();
            }
        }
        self.studio.serial += 1;
        value["requestId"] = format!("{}-{}-{}", std::process::id(), self.route, self.studio.serial).into();
        send(
            json!({"request":"StreamerzCoreAction","domain":"stream","action":id,"itemId":item,"value":value,"id":format!("{}:act",self.route)}),
        );
    }

    pub(super) fn studio_press(&mut self, b: Value, window: &mut Window, cx: &mut Context<Self>) {
        let id = text(&b["id"]);
        let item = text(&b["itemId"]);
        let mut v = b["value"].clone();
        match id {
            "local.doctor" => {
                self.studio.doctor = item.into();
                self.studio.feed.clear(window);
                let page = cx.entity().downgrade();
                window.open_dialog(cx, move |shell, window, cx| {
                    let mut content = div();
                    let _ = page.update(cx, |p, cx| content = p.doctor(window, cx));
                    dialog::shell(shell, tr("doctor.title").to_owned(), 840., window, cx)
                        .child(dialog::body(
                            div()
                                .id("doctor-body")
                                .max_h(px(dialog::fit_height(180., 180., 680., window)))
                                .overflow_y_scroll()
                                .child(content),
                        ))
                        .footer(dialog::close_footer(cx))
                });
            }
            "local.plugin" => {
                self.studio.doctor = item.into();
                window.refresh();
            }
            "local.canvas" => {
                self.studio.canvas = item.into();
                self.studio.selected.clear();
                self.studio.feed.discard(window);
            }
            "local.select" => {
                self.studio.selected = item.into();
                self.studio.forms.remove("transform");
            }
            "local.edit" => self.studio.editing = !self.studio.editing,
            "local.drawer" => self.studio.drawer = !self.studio.drawer,
            "local.dual" => {
                self.studio.dual = Some(v["dual"] == true);
                self.studio.feed.discard(window);
            }
            "local.feed" => {
                if self.studio.feed.fps == 0 && !cfg!(feature = "test-support") {
                    self.studio.feed.fps = 2;
                } else {
                    self.studio.feed.clear(window);
                }
            }
            "local.pause" => {
                self.studio.feed.paused = !self.studio.feed.paused;
                self.studio.feed.next = None;
            }
            "local.fps" => {
                self.studio.feed.fps = if self.studio.feed.fps == 4 {
                    1
                } else {
                    self.studio.feed.fps * 2
                }
            }
            "local.retry" => self.studio.feed.failed.clear(),
            "local.fields" => {
                let key = text(&v["key"]);
                let Some(form) = self.studio.forms.get(key) else { return };
                let values = form.read(cx).by_key(cx);
                let mut fields = json!({});
                for (k, val) in values {
                    fields[&k] = if let Some(t) = val.as_str() {
                        t.trim().parse::<serde_json::Number>().map(Value::Number).unwrap_or(val)
                    } else {
                        val
                    };
                }
                match key {
                    "transform"=>self.studio_send("layer.transform",item,json!({"op":"patch","patch":fields,"canvasId":v["canvasId"],"sceneId":v["sceneId"],"revision":v["revision"]})),
                    "cutout.profile"=>self.studio_send("cutout.profileSave",item,json!({"name":fields["name"],"revision":v["revision"]})),
                    "cutout.region"|"cutout.place"=>{
                        let mut edits=json!({});
                        for k in ["radiusPx","featherPx"] {
                            if let Some(n)=fields.as_object_mut().and_then(|f|f.remove(k)){edits[k]=n;}
                        }
                        edits[if key=="cutout.region" {"region"}else{"placement"}]=fields;
                        self.studio_send("cutout.update",item,json!({"changes":edits,"revision":v["revision"]}));
                    }
                    _=>self.studio_send("mixer.volume",item,fields),
                }
            }
            _ => {
                if id == "everywhere.confirm" {
                    v["selected"] = list(&self.model["everywhere"]["targets"])
                        .iter()
                        .filter(|t| t["selected"] == true)
                        .map(|t| json!({"platform":t["platform"],"channelId":t["channelId"]}))
                        .collect();
                }
                self.studio_send(id, item, v);
            }
        }
        cx.notify();
    }

    fn studio_table(
        &mut self,
        key: &'static str,
        title: &str,
        items: Vec<Value>,
        (width, limit): (f32, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = items.len().clamp(1, limit);
        let model = json!({"columns":[{"key":"name","label":title,"width":width}],"rows":items,"actions":[]});
        let table = self
            .studio
            .tables
            .entry(key)
            .or_insert_with(|| {
                let owner = cx.entity().downgrade();
                let handler = Rc::new(move |action, index: usize, window: &mut Window, cx: &mut App| {
                    if let Action::Custom(i) = action {
                        let _ = owner.update(cx, |p, cx| {
                            let cmd =
                                p.studio.tables[key].read(cx).delegate().model["rows"][index]["commands"][i].clone();
                            if cmd.is_object() {
                                p.press(cmd, window, cx);
                            }
                        });
                    }
                });
                cx.new(|cx| {
                    TableState::new(Rows::new(Value::Null, handler, Rc::new(|_, _, _, _| {})), window, cx)
                        .row_selectable(true)
                        .col_selectable(false)
                        .sortable(false)
                })
            })
            .clone();
        if table.read(cx).delegate().model != model {
            table.update(cx, |table, cx| {
                let rows = table.delegate_mut();
                rows.model = model;
                rows.fit = width;
                rows.layout();
                table.refresh(cx);
            });
        }
        let keys = table.clone();
        div()
            .id(key)
            .min_w_0()
            .w_full()
            .h(px(theme::HEADER_ROW_HEIGHT + CONTROL_HEIGHT * count as f32 + SPACE_XS))
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if KeyMenu::wanted(&ev.keystroke) && Rows::open_key_menu(&keys, window, cx) {
                    cx.stop_propagation();
                }
            })
            .child(
                DataTable::new(&table)
                    .bordered(false)
                    .scrollbar_visible(true, false)
                    .header_row_height(px(theme::HEADER_ROW_HEIGHT))
                    .with_size(gpui_kit::component::Size::Size(px(CONTROL_HEIGHT))),
            )
            .into_any_element()
    }

    fn doctor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let plugins = list(&self.model["studio"]["plugins"]);
        let selected = plugins
            .iter()
            .find(|p| p["id"] == self.studio.doctor)
            .or_else(|| plugins.first())
            .cloned()
            .unwrap_or_default();
        let mut rows = Vec::new();
        for p in plugins {
            let mut cmds = vec![command(
                "local.plugin",
                text(&p["name"]),
                "puzzle",
                text(&p["id"]),
                json!({}),
            )];
            for a in list(&p["actions"]) {
                cmds.push(bind(a, text(&p["id"]), json!({})));
            }
            let label = format!("{} ({})", text(&p["name"]), text(&p["status"]["label"]));
            rows.push(table_row(text(&p["id"]), &label, "puzzle", &p["status"], cmds));
        }
        let width = (f32::from(window.viewport_size().width) - 4. * SPACE_LG).min(760.);
        let table = self.studio_table("plugins", tr("doctor.plugin"), rows, (width, 8), window, cx);
        let doctor = &self.model["studio"]["doctor"];
        let mut view = stack_col().child(notice::note(text(&doctor["summary"]), cx));
        if doctor["checked"].is_object() {
            view = view.child(notice::note(text(&doctor["checked"]), cx));
        }
        if self.model["studio"]["connectionId"].is_null() {
            view = view.child(notice::info(tr("doctor.offline"), cx));
        }
        let mut view = view
            .child(table)
            .child(heading(text(&selected["name"]), cx))
            .child(state(&selected["status"], cx))
            .child(text(&selected["benefit"]).to_owned());
        for line in list(&selected["evidence"]).iter().chain(list(&selected["guide"])) {
            view = view.child(notice::note(text(line), cx));
        }
        view.child(
            row().children(
                list(&selected["actions"])
                    .iter()
                    .map(|a| button(bind(a, text(&selected["id"]), json!({})), false, cx)),
            ),
        )
    }

    fn fields(&mut self, key: &str, fields: Vec<Value>, window: &mut Window, cx: &mut Context<Self>) -> Entity<Form> {
        self.studio
            .forms
            .entry(key.into())
            .or_insert_with(|| {
                cx.new(|cx| {
                    Form::new(
                        json!({"inline":true,"json":false,"fields":fields}),
                        String::new(),
                        window,
                        cx,
                    )
                })
            })
            .clone()
    }
}

fn options(
    page: &Sections,
    selected: &str,
    choices: &[(&str, &'static str)],
    width: f32,
    right: bool,
    window: &Window,
    cx: &Context<Sections>,
) -> AnyElement {
    let owner = cx.entity().downgrade();
    let tabs = json!({"selected":selected,"availableWidth":width,"options":choices.iter().map(|(id,label)|json!({"id":id,"label":tr(label)})).collect::<Vec<_>>()});
    let _ = page;
    tabs::bar(&tabs, window, cx, move |tab, window, cx| {
        let _ = owner.update(cx, |p, cx| {
            if right {
                p.studio.right = tab;
            } else {
                p.studio.tab = tab;
                p.studio.feed.clear(window);
            }
            cx.notify();
        });
    })
    .into_any_element()
}

fn filter_buttons(source: &Value, cx: &Context<Sections>) -> Div {
    let input = if source["sourceId"].is_string() {
        &source["sourceId"]
    } else {
        &source["inputId"]
    };
    let mut out = row();
    if !list(&source["filters"]).is_empty() {
        out = out.child(notice::note(
            &trf("studio.shared_filter", &[("name", text(&source["name"]))]),
            cx,
        ));
    }
    for filter in list(&source["filters"]) {
        let mut cmd = bind(
            &filter["actions"][0],
            text(&filter["id"]),
            json!({"enabled":filter["enabled"]!=true,"sourceId":input}),
        );
        cmd["reason"] = cmd["label"].clone();
        cmd["label"] = filter["name"].clone();
        out = out.child(button(cmd, false, cx));
    }
    out
}

fn add_layers(items: &[Value], scope: &Value, rows: &mut Vec<Value>) {
    for item in items {
        let id = text(&item["id"]);
        let mut commands = vec![command("local.select", text(&item["name"]), "layers", id, json!({}))];
        for a in list(&item["actions"]) {
            let mut v = scope.clone();
            let key = text(&a["id"]);
            match key {
                "layer.visible" => v["enabled"] = (item["visible"] != true).into(),
                "layer.lock" => v["enabled"] = (item["locked"] != true).into(),
                "cutout.begin" => v["sourceId"] = item["sourceId"].clone(),
                _ => {}
            }
            let mut b = bind(a, id, v);
            b["inline"] = matches!(key, "layer.visible" | "layer.lock").into();
            commands.push(b);
        }
        let mut title = text(&item["name"]).to_owned();
        for badge in list(&item["badges"]) {
            let key = match badge.as_str() {
                Some("clone") => "studio.clone",
                Some("masked") => "studio.masked",
                Some("overlay") => "studio.overlay",
                _ => continue,
            };
            title.push_str(&format!(" ({})", tr(key)));
        }
        rows.push(table_row(id, &title, text(&item["icon"]), &Value::Null, commands));
        add_layers(list(&item["children"]), scope, rows);
    }
}

fn layer<'a>(items: &'a [Value], id: &str) -> Option<&'a Value> {
    items.iter().find_map(|i| {
        if i["id"] == id {
            Some(i)
        } else {
            layer(list(&i["children"]), id)
        }
    })
}

fn field(key: &str, label: &'static str, val: &Value, line: usize) -> Value {
    json!({"key":key,"label":tr(label),"value":val.to_string(),"widget":{"kind":"text"},"line":line})
}

impl Sections {
    fn inspector(
        &mut self,
        st: &Value,
        canvas: &Value,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut out = stack_col().w(px(width)).flex_shrink_0();
        for c in list(&st["canvases"]) {
            let mut cmd = command("local.canvas", &name_of(c), "monitor-play", text(&c["id"]), json!({}));
            cmd["primary"] = (c["id"] == canvas["id"]).into();
            cmd["enabled"] = (!list(&c["scenes"]).is_empty()).into();
            cmd["reason"] = c["status"]["reason"].clone();
            out = out.child(button(cmd, false, cx));
        }
        let scope = json!({"canvasId":canvas["id"],"sceneId":canvas["inspectedId"],"revision":st["revision"]});
        let scenes = list(&canvas["scenes"])
            .iter()
            .map(|s| {
                let mut title = text(&s["name"]).to_owned();
                for (tag, label) in [("program", "studio.program"), ("preview", "studio.preview")] {
                    if s[tag] == true {
                        title.push_str(&format!(" ({})", tr(label)));
                    }
                }
                table_row(
                    text(&s["id"]),
                    &title,
                    "layers",
                    &s["status"],
                    list(&s["actions"])
                        .iter()
                        .map(|a| bind(a, text(&s["id"]), scope.clone()))
                        .collect(),
                )
            })
            .collect();
        let scene = find(&canvas["scenes"], text(&canvas["inspectedId"]));
        let mut layers = vec![];
        add_layers(list(&scene["items"]), &scope, &mut layers);
        let no_layers = layers.is_empty();
        out = out
            .child(self.studio_table("scenes", tr("studio.scenes"), scenes, (width, 5), window, cx))
            .child(self.studio_table("layers", tr("studio.layers"), layers, (width, 8), window, cx));
        if no_layers {
            out = out.child(notice::note(tr("studio.no_layers"), cx));
        }
        if let Some(item) = layer(list(&scene["items"]), &self.studio.selected) {
            let id = text(&item["id"]);
            let mut tools = row();
            for a in list(&item["actions"]).iter().skip(2) {
                let mut v = scope.clone();
                v["sourceId"] = item["sourceId"].clone();
                tools = tools.child(button(bind(a, id, v), true, cx));
            }
            out = out
                .child(heading(text(&item["name"]), cx))
                .child(tools)
                .child(filter_buttons(item, cx));
            if self.studio.editing && item["locked"] != true {
                let fields = [
                    ("positionX", "cutout.x"),
                    ("positionY", "cutout.y"),
                    ("scaleX", "studio.scale_x"),
                    ("scaleY", "studio.scale_y"),
                    ("rotation", "studio.angle"),
                    ("cropLeft", "studio.left"),
                    ("cropTop", "studio.top"),
                    ("cropRight", "studio.right"),
                    ("cropBottom", "studio.bottom"),
                ]
                .iter()
                .enumerate()
                .filter(|(_, (k, _))| item["transform"][*k].is_number())
                .map(|(n, (k, label))| field(k, label, &item["transform"][*k], n / 2))
                .collect();
                let mut value = scope;
                value["key"] = "transform".into();
                out = out.child(self.fields("transform", fields, window, cx)).child(button(
                    command("local.fields", tr("studio.transform"), "check", id, value),
                    false,
                    cx,
                ));
            }
        }
        out
    }

    fn mixer(&mut self, st: &Value, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut strips = row().items_start();
        let cols = ((width + SPACE_SM) / (124. + SPACE_SM)).floor().max(1.);
        let w = ((width + SPACE_SM) / cols - SPACE_SM).floor();
        for (i, a) in list(&st["mixer"]).iter().enumerate() {
            let id = text(&a["id"]);
            let mut actions = vec![bind(&a["actions"][0], id, json!({"muted":a["muted"]!=true}))];
            let slider = json!({"key":"volumeDb","label":trf("studio.db",&[("value",&a["volumeDb"].to_string())]),"value":a["volumeDb"],"widget":{"kind":"slider","min":-100,"max":26,"step":0.1}});
            actions.push(command("local.fields", tr("btn.save"), "check", id, json!({"key":id})));
            let next = match text(&a["monitor"]) {
                "off" => "both",
                "both" => "only",
                _ => "off",
            };
            for opt in list(&a["actions"][2]["options"]) {
                let mut b = command(
                    "mixer.monitor",
                    text(&opt["label"]),
                    "headphones",
                    id,
                    json!({"monitor":opt["id"]}),
                );
                if opt["id"] == "only" {
                    b["reason"] = json!({"text":tr("studio.monitor_warning")});
                }
                if opt["id"] == next {
                    actions.insert(2, b);
                } else {
                    actions.push(b);
                }
            }
            for f in list(&a["filters"]) {
                actions.push(bind(
                    &f["actions"][0],
                    text(&f["id"]),
                    json!({"sourceId":a["inputId"],"enabled":f["enabled"]!=true}),
                ));
            }
            let menu = json!({"buttons":actions});
            let strip = stack_col()
                .id(SharedString::from(format!("strip-{i}")))
                .w(px(w))
                .gap(px(SPACE_XS))
                .child(
                    div()
                        .id(("channel", i))
                        .truncate()
                        .font_weight(FontWeight::BOLD)
                        .child(text(&a["name"]).to_owned())
                        .tooltip(crate::controls::tip::tip(text(&a["name"]).to_owned(), true)),
                )
                .child(self.fields(id, vec![slider], window, cx))
                .child(
                    row()
                        .gap(px(SPACE_XS))
                        .children(actions.iter().take(3).map(|b| button(b.clone(), true, cx))),
                )
                .child(state(&a["status"], cx))
                .child(filter_buttons(a, cx));
            strips = strips.child(self.section_menu(strip, id, &menu, cx));
        }
        let empty = list(&st["mixer"]).is_empty();
        stack_col()
            .child(heading(tr("studio.audio"), cx))
            .when(empty, |d| d.child(notice::note(tr("studio.no_mixer"), cx)))
            .child(div().id("mix-scroll").max_h(px(168.)).overflow_y_scroll().child(strips))
    }

    fn right_pane(&mut self, model: &Value, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let st = &model["studio"];
        let mut pane = stack_col().w(px(width)).flex_shrink_0().child(options(
            self,
            &self.studio.right,
            &[
                ("outputs", "studio.destinations"),
                ("platforms", "studio.platforms"),
                ("chat", "studio.chat_alerts"),
            ],
            width,
            true,
            window,
            cx,
        ));
        match self.studio.right.as_str() {
            "chat" => {
                // The chat stays on its own page: the Stream model never copies messages.
                pane = pane.child(notice::note(tr("studio.chat_note"), cx));
                pane = pane.child(button(
                    json!({"id":"chat","go":"chat","icon":"message-circle","label":tr("studio.open_chat")}),
                    false,
                    cx,
                ));
            }
            "platforms" => pane = pane.child(self.manager(model, cx)),
            _ => {
                let mut rows = Vec::new();
                for d in list(&st["destinations"]) {
                    let id = text(&d["id"]);
                    let label = trf(
                        if d["selected"] == true {
                            "studio.exclude"
                        } else {
                            "studio.include_output"
                        },
                        &[("name", text(&d["name"]))],
                    );
                    let mut toggle = command(
                        "everywhere.toggle",
                        &label,
                        if d["selected"] == true {
                            "circle-check"
                        } else {
                            "circle"
                        },
                        id,
                        json!({"connectionId":d["connectionId"],"outputId":id,"selected":d["selected"]!=true}),
                    );
                    toggle["enabled"] = (d["controllable"] == true && d["required"] == true).into();
                    toggle["inline"] = true.into();
                    let title = format!("{} ({})", text(&d["name"]), text(&d["status"]["label"]));
                    rows.push(table_row(
                        id,
                        &title,
                        "radio",
                        &d["status"],
                        vec![toggle, bind(&d["actions"][0], id, json!({}))],
                    ));
                }
                if rows.is_empty() {
                    pane = pane.child(notice::note(tr("studio.no_destinations"), cx));
                }
                pane = pane
                    .child(notice::note(tr("studio.include_note"), cx))
                    .child(self.studio_table("outputs", tr("studio.include"), rows, (width, 10), window, cx));
                for d in list(&st["destinations"]).iter().filter(|d| d["limitation"].is_object()) {
                    pane = pane.child(notice::note(text(&d["limitation"]), cx));
                }
                pane = pane.child(self.manager(model, cx));
            }
        }
        pane
    }

    fn manager(&self, model: &Value, cx: &mut Context<Self>) -> Div {
        let mut out = stack_col().child(heading(tr("studio.manager"), cx));
        for (index, section) in list(&model["sections"]).iter().enumerate() {
            if section["card"] == true {
                out = out.child(self.card(section, index, cx));
            } else if section["id"] != "stream-overview" && section["id"] != "obs-outputs" {
                out = out.child(self.workspace_block(section, index, cx));
            }
        }
        for (key, title) in [
            ("liveSetup", "studio.live_setup"),
            ("preparedLive", "studio.prepare"),
            ("nextLiveTitle", "studio.next_title"),
        ] {
            let setup = &model[key];
            if !setup.is_object() {
                continue;
            }
            let scope = json!({"revision":setup["revision"],"broadcastId":setup["broadcastId"]});
            let id = text(&setup["channelId"]);
            out = out.child(heading(tr(title), cx));
            for field in ["title", "value", "help", "reason"] {
                if !text(&setup[field]).is_empty() {
                    out = out.child(notice::note(text(&setup[field]), cx));
                }
            }
            let mut tools = row();
            for a in list(&setup["buttons"])
                .iter()
                .chain(list(&setup["actions"]))
                .chain(setup.get("button"))
            {
                tools = tools.child(button(bind(a, id, scope.clone()), false, cx));
            }
            for task in list(&setup["studio"]["tasks"]) {
                let mut v = scope.clone();
                v["taskId"] = task["id"].clone();
                v["checked"] = (task["checked"] != true).into();
                tools = tools.child(button(
                    command(
                        "setup.studio_done",
                        text(&task["label"]),
                        if task["checked"] == true {
                            "circle-check"
                        } else {
                            "circle"
                        },
                        id,
                        v,
                    ),
                    false,
                    cx,
                ));
            }
            out = out.child(tools);
        }
        out
    }
}

impl Feed {
    fn discard(&mut self, window: &mut Window) {
        for (_, image) in self.images.drain() {
            let _ = window.drop_image(image);
        }
        self.flight = None;
        self.failed.clear();
        self.next = None;
        self.serial += 1;
    }
    fn clear(&mut self, window: &mut Window) {
        self.discard(window);
        self.fps = 0;
        self.paused = false;
    }
}

fn allows_picture(window: &mut Window, cx: &mut App) -> bool {
    !cfg!(feature = "test-support")
        && window.is_visible()
        && !window.has_active_dialog(cx)
        && !overlay::WINDOW_SHOT.load(Ordering::Relaxed)
}

fn fitted(size: &Value, width: f32, height: f32) -> (f32, f32, f32) {
    let w = size["width"].as_f64().unwrap_or_default() as f32;
    let h = size["height"].as_f64().unwrap_or_default() as f32;
    if w <= 0. || h <= 0. {
        return (width, height, 0.);
    }
    let scale = (width / w).min(height / h);
    (w * scale, h * scale, scale)
}

fn bounds_of(item: &Value) -> Option<(f32, f32, f32, f32)> {
    let corners = list(&item["geometry"]["corners"]);
    if corners.len() != 4 {
        return None;
    }
    let (mut x, mut y, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for pt in corners {
        let (u, v) = (pt[0].as_f64()? as f32, pt[1].as_f64()? as f32);
        x = x.min(u);
        y = y.min(v);
        right = right.max(u);
        bottom = bottom.max(v);
    }
    Some((x, y, right - x, bottom - y))
}

impl Sections {
    fn demand(&mut self, canvases: &[&Value], window: &mut Window, cx: &mut Context<Self>) {
        let feed = &mut self.studio.feed;
        if feed.fps == 0 || feed.paused || feed.flight.is_some() || feed.next.is_some() || !allows_picture(window, cx) {
            return;
        }
        let available: Vec<_> = canvases
            .iter()
            .filter(|c| {
                c["canSample"] == true && c["inspectedId"].is_string() && !feed.failed.iter().any(|id| c["id"] == *id)
            })
            .collect();
        if available.is_empty() {
            return;
        }
        let c = available[feed.serial as usize % available.len()];
        feed.serial += 1;
        let ticket = feed.serial.to_string();
        feed.flight = Some((ticket.clone(), text(&c["id"]).into()));
        let st = &self.model["studio"];
        send(
            json!({"request":"StreamerzStudioFrame","id":format!("{}:studio-frame:{ticket}",self.route),
            "connectionId":st["connectionId"],"generation":st["generation"],"sceneId":c["inspectedId"],"canvasId":c["id"],"maxEdge":640}),
        );
    }
    pub(super) fn studio_frame(&mut self, ticket: &str, v: Value, window: &mut Window, cx: &mut Context<Self>) {
        let feed = &mut self.studio.feed;
        if !feed.flight.as_ref().is_some_and(|(seq, _)| seq == ticket) {
            return;
        }
        let Some((_, id)) = feed.flight.take() else { return };
        if feed.fps == 0 || !allows_picture(window, cx) {
            feed.clear(window);
            return;
        }
        if v["skipped"] != true {
            let image = v["image"]
                .as_str()
                .and_then(|s| s.split_once(','))
                .and_then(|(_, data)| {
                    let bytes = overlay::base64(data);
                    let reader =
                        image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Jpeg);
                    let (w, h) = reader.into_dimensions().ok()?;
                    if w > 640 || h > 640 || w == 0 || h == 0 {
                        return None;
                    }
                    Image::from_bytes(ImageFormat::Jpeg, bytes)
                        .to_image_data(cx.svg_renderer())
                        .ok()
                });
            if let Some(old) = feed.images.remove(&id) {
                let _ = window.drop_image(old);
            }
            if let Some(image) = image {
                feed.images.insert(id, image);
            } else {
                feed.failed.push(id);
            }
        }
        let wait = Duration::from_millis(1000 / feed.fps);
        // Only the next visible frame can request a sample. Dropping the page cancels this wakeup.
        feed.next = Some(cx.spawn(async move |page, cx| {
            cx.background_executor().timer(wait).await;
            let _ = page.update(cx, |page, cx| {
                page.studio.feed.next = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn surface(&self, c: &Value, width: f32, height: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scene = find(&c["scenes"], text(&c["inspectedId"]));
        let (w, h, scale) = fitted(&c["size"], width, height);
        let id = text(&c["id"]).to_owned();
        let (dark, light) = theme::preview_checker(cx);
        let mut stage = div()
            .id(SharedString::from(format!("stage-{id}")))
            .relative()
            .overflow_hidden()
            .w(px(w))
            .h(px(h))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, win, _| {
                        win.paint_quad(fill(bounds, dark));
                        for square in overlay::light_squares(bounds, 16.) {
                            win.paint_quad(fill(square, light));
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
        let image = self.studio.feed.images.get(&id).filter(|_| allows_picture(window, cx));
        if let Some(image) = image {
            stage = stage.child(
                img(ImageSource::Render(image.clone()))
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            );
        }
        for item in list(&scene["items"]).iter().rev().filter(|i| i["visible"] == true) {
            let Some((x, y, iw, ih)) = bounds_of(item) else {
                continue;
            };
            let layer = text(&item["id"]).to_owned();
            let selected = self.studio.selected == layer;
            let delta = self
                .studio
                .drag
                .as_ref()
                .filter(|d| d.layer == layer)
                .map(|d| d.delta)
                .unwrap_or_default();
            let locked = item["locked"] == true;
            let target = id.clone();
            let mut box_el = div()
                .id(SharedString::from(format!("item-{layer}")))
                .absolute()
                .left(px(x * scale + delta.0))
                .top(px(y * scale + delta.1))
                .w(px(iw * scale))
                .h(px(ih * scale))
                .overflow_hidden()
                .cursor_pointer()
                .when(image.is_none(), |el| {
                    el.bg(cx.theme().muted.opacity(0.8))
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_size(px(FONT_CAPTION))
                        .child(text(&item["name"]).to_owned())
                })
                .when(selected, |el| el.border_2().border_color(cx.theme().ring));
            box_el = box_el.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |p, ev: &MouseDownEvent, _, cx| {
                    p.studio.selected = layer.clone();
                    p.studio.canvas = target.clone();
                    p.studio.forms.remove("transform");
                    if p.studio.editing && !locked && scale > 0. {
                        p.studio.drag = Some(Gesture {
                            start: ev.position,
                            delta: (0., 0.),
                            scale,
                            layer: layer.clone(),
                            revision: p.model["studio"]["revision"].clone(),
                        });
                    }
                    cx.notify();
                }),
            );
            stage = stage.child(box_el);
        }
        let scene_id = c["inspectedId"].clone();
        let scope = id.clone();
        stage=stage.on_mouse_move(cx.listener(|p,ev:&MouseMoveEvent,_,cx|{
            if let Some(g)=&mut p.studio.drag {g.delta=(f32::from(ev.position.x-g.start.x),f32::from(ev.position.y-g.start.y));cx.notify();}
        })).on_mouse_up(MouseButton::Left,cx.listener(move |p,_,_,cx|{
            if let Some(g)=p.studio.drag.take(){
                let (dx,dy)=((g.delta.0/g.scale).round(),(g.delta.1/g.scale).round());
                if (dx!=0.||dy!=0.) && scope==p.studio.canvas {
                    p.studio_send("layer.transform",&g.layer,json!({"canvasId":scope,"sceneId":scene_id,"revision":g.revision,"op":"move","dx":dx,"dy":dy}));
                }
                cx.notify();
            }
        })).on_mouse_up_out(MouseButton::Left,cx.listener(|p,_,_,cx|{p.studio.drag=None;cx.notify();}));
        let mut out = stack_col()
            .w(px(width))
            .items_center()
            .child(notice::note(&name_of(c), cx))
            .child(div().w_full().truncate().child(text(&scene["name"]).to_owned()))
            .child(div().flex().items_center().justify_center().h(px(height)).child(stage));
        if self.studio.feed.failed.contains(&id) {
            out = out.child(notice::note(tr("studio.sample_failed"), cx)).child(button(
                local("local.retry", "studio.check_again", "refresh-cw"),
                true,
                cx,
            ));
        }
        out
    }

    fn stage(&mut self, st: &Value, active: &Value, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let main = &st["canvases"][0];
        let vertical = find(&st["canvases"], text(&st["secondaryCanvasId"]));
        let pair = vertical["inspectedId"].is_string();
        let dual = pair && self.studio.dual.unwrap_or(width >= 460.);
        let mut tools = row();
        if pair {
            tools = tools.child(button(
                command(
                    "local.dual",
                    tr(if dual { "studio.single" } else { "studio.dual" }),
                    "layout-template",
                    "",
                    json!({"dual":!dual}),
                ),
                false,
                cx,
            ));
        }
        let on = self.studio.feed.fps > 0;
        let mut switch = local(
            "local.feed",
            if on { "studio.schematic" } else { "studio.live_feed" },
            "video",
        );
        if cfg!(feature = "test-support") || active["canSample"] != true {
            switch["enabled"] = false.into();
            switch["reason"] =
                json!({"text":tr(if cfg!(feature="test-support"){"studio.private_disabled"}else{"studio.local_only"})});
        }
        tools = tools.child(button(switch, false, cx)).child(button(
            local("local.edit", "studio.edit_layout", "pencil"),
            true,
            cx,
        ));
        if on {
            let paused = self.studio.feed.paused;
            tools = tools
                .child(button(
                    local(
                        "local.pause",
                        if paused {
                            "studio.resume_feed"
                        } else {
                            "studio.pause_feed"
                        },
                        if paused { "play" } else { "pause" },
                    ),
                    true,
                    cx,
                ))
                .child(button(
                    command(
                        "local.fps",
                        &trf("studio.preview_rate", &[("value", &self.studio.feed.fps.to_string())]),
                        "gauge",
                        "",
                        json!({}),
                    ),
                    false,
                    cx,
                ));
        }
        let height = (f32::from(window.viewport_size().height) - 480.).clamp(200., 520.);
        let mut images = div().flex().items_center().min_w_0().gap(px(SPACE_SM));
        if dual {
            self.demand(&[main, vertical], window, cx);
            let left = ((width - SPACE_SM) * 0.7).floor();
            images = images
                .child(self.surface(main, left, height, window, cx))
                .child(self.surface(vertical, width - SPACE_SM - left, height, window, cx));
        } else {
            self.demand(&[active], window, cx);
            images = images.child(self.surface(active, width, height, window, cx));
        }
        stack_col()
            .child(tools)
            .child(images)
            .child(notice::note(
                tr(if on { "studio.privacy" } else { "studio.schematic" }),
                cx,
            ))
            .when(
                self.studio.editing && active["inspectedId"] == active["programId"],
                |d| d.child(notice::note(tr("studio.on_program"), cx)),
            )
    }
}

fn update_draft(d: &Value, label: &str, changes: Value) -> Value {
    command(
        "cutout.update",
        label,
        "",
        text(&d["id"]),
        json!({"changes":changes,"revision":d["revision"]}),
    )
}
fn choose_draft(d: &Value, choices: &Value, key: &str, selected: &Value, cx: &Context<Sections>) -> Div {
    row().children(list(choices).iter().map(|choice| {
        let label = if choice["name"].is_string() {
            text(&choice["name"])
        } else {
            text(&choice["label"])
        };
        let mut b = update_draft(d, label, json!({(key):choice["id"]}));
        b["primary"] = (&choice["id"] == selected).into();
        b["enabled"] = (choice["canClone"] != false && choice["canPlace"] != false).into();
        button(b, false, cx)
    }))
}

impl Sections {
    fn wizard(&mut self, st: &Value, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let d = &st["cutout"];
        let id = text(&d["id"]);
        let step = d["step"].as_u64().unwrap_or(1);
        let r = &d["recipe"];
        let scope = json!({"revision":d["revision"]});
        let mut panel = stack_col().child(heading(&trf("cutout.step", &[("step", &step.to_string())]), cx));
        let mut footer = row();
        let mut back = button(bind(&d["actions"][2], id, scope.clone()), false, cx);
        if step == 1 {
            let target = find(&st["canvases"], text(&d["canvasId"]));
            panel = panel
                .child(notice::note(tr("cutout.source"), cx))
                .child(choose_draft(d, &st["inputs"], "sourceId", &d["sourceId"], cx))
                .child(notice::note(tr("cutout.target_canvas"), cx))
                .child(choose_draft(d, &st["canvases"], "canvasId", &d["canvasId"], cx))
                .child(notice::note(tr("cutout.target_scene"), cx))
                .child(choose_draft(d, &target["scenes"], "sceneId", &d["sceneId"], cx));
            if !r.is_null() {
                footer = footer.child(button(update_draft(d, tr("field.next"), json!({"step":2})), false, cx));
            }
        } else {
            footer = footer.child(back);
            back = button(update_draft(d, tr("cutout.back"), json!({"step":step-1})), false, cx);
            let crop = step == 2;
            let (key, region, size) = if crop {
                ("cutout.region", &r["region"], &r["sourceSize"])
            } else {
                ("cutout.place", &r["placement"], &r["targetSize"])
            };
            let (w, h, k) = fitted(size, (self.fit - SPACE_LG).clamp(120., 560.), 230.);
            let n = |key: &str| region[key].as_f64().unwrap_or_default() as f32 * k;
            let radius = match text(&r["shape"]["kind"]) {
                "circle" | "ellipse" => n("width").min(n("height")) / 2.,
                _ => r["shape"]["radiusPx"].as_f64().unwrap_or_default() as f32 * k,
            };
            let guide = div()
                .relative()
                .overflow_hidden()
                .bg(cx.theme().muted)
                .w(px(w))
                .h(px(h))
                .child(
                    div()
                        .absolute()
                        .left(px(n("x")))
                        .top(px(n("y")))
                        .w(px(n("width")))
                        .h(px(n("height")))
                        .rounded(px(radius))
                        .bg(cx.theme().primary.opacity(0.15))
                        .border_2()
                        .border_color(cx.theme().ring),
                );
            panel = panel.child(guide);
            let mut fields = vec![];
            for (i, (k, label)) in [
                ("x", "cutout.x"),
                ("y", "cutout.y"),
                ("width", "cutout.width"),
                ("height", "cutout.height"),
            ]
            .iter()
            .enumerate()
            {
                fields.push(field(k, label, &region[*k], i / 2));
            }
            if crop {
                panel=panel.child(heading(tr("cutout.region"),cx)).child(choose_draft(d,&d["regions"],"regionPreset",&r["regionPreset"],cx))
                    .child(heading(tr("cutout.shape"),cx)).child(choose_draft(d,&d["shapes"],"shapeKind",&r["shape"]["kind"],cx))
                    .child(choose_draft(d,&json!([{"id":"auto","label":tr("cutout.auto")},{"id":"advanced","label":tr("cutout.advanced")},{"id":"builtin","label":tr("cutout.builtin")}]),"backend",&r["backend"],cx));
                for (k, label) in [("radiusPx", "cutout.radius"), ("featherPx", "cutout.feather")] {
                    fields.push(field(k, label, &r["shape"][k], 2));
                }
                footer = footer.child(button(update_draft(d, tr("field.next"), json!({"step":3})), false, cx));
            } else {
                panel = panel.child(choose_draft(
                    d,
                    &d["placements"],
                    "placementPreset",
                    &r["placementPreset"],
                    cx,
                ));
                if d["plan"].is_object() {
                    for line in list(&d["plan"]["creates"]).iter().chain(list(&d["plan"]["warnings"])) {
                        panel = panel.child(notice::note(text(line), cx));
                    }
                    panel = panel.child(state(&d["status"], cx));
                    if d["status"]["reason"].is_object() {
                        panel = panel.child(notice::info(text(&d["status"]["reason"]), cx));
                    }
                    footer = footer.child(button(
                        bind(
                            &d["actions"][0],
                            id,
                            json!({"revision":d["revision"],"planId":d["plan"]["id"]}),
                        ),
                        false,
                        cx,
                    ));
                } else {
                    footer = footer.child(button(bind(&d["actions"][1], id, scope.clone()), false, cx));
                }
            }
            panel = panel.child(self.fields(key, fields, window, cx)).child(button(
                command(
                    "local.fields",
                    tr("studio.adjust"),
                    "check",
                    id,
                    json!({"key":key,"revision":d["revision"]}),
                ),
                false,
                cx,
            ));
            let mut profiles = row();
            for p in list(&st["profiles"]) {
                profiles = profiles.child(button(
                    command(
                        "cutout.profileLoad",
                        text(&p["name"]),
                        "folder",
                        id,
                        json!({"profileId":p["id"],"profileRevision":p["revision"],"revision":d["revision"]}),
                    ),
                    false,
                    cx,
                ));
            }
            panel = panel
                .child(profiles)
                .child(self.fields(
                    "cutout.profile",
                    vec![json!({"key":"name","label":tr("cutout.profile_name"),"value":"","widget":{"kind":"text"}})],
                    window,
                    cx,
                ))
                .child(button(
                    command(
                        "local.fields",
                        tr("cutout.save"),
                        "save",
                        id,
                        json!({"key":"cutout.profile","revision":d["revision"]}),
                    ),
                    false,
                    cx,
                ));
        }
        panel.child(
            footer
                .child(back)
                .child(button(local("local.doctor", "doctor.title", "puzzle"), true, cx)),
        )
    }

    fn review(&self, ew: &Value, cx: &Context<Self>) -> Div {
        let mut out = stack_col().child(heading(tr("studio.review"), cx));
        for target in list(&ew["targets"]).iter().filter(|t| t["selected"] == true) {
            out = out.child(
                row()
                    .child(text(&target["channel"]).to_owned())
                    .child(state(&target["status"], cx)),
            );
        }
        for step in list(&ew["steps"]) {
            let mut line = row().child(text(&step["label"]).to_owned());
            for k in ["reason", "result"] {
                if step[k].is_object() {
                    line = line.child(notice::note(text(&step[k]), cx));
                }
            }
            out = out.child(line);
        }
        let mut tools = row();
        for k in ["cancel", "confirm", "retry"] {
            if ew[k].is_object() {
                tools = tools.child(button(
                    bind(
                        &ew[k],
                        "",
                        json!({"reviewId":ew["reviewId"],"operationId":ew["operationId"]}),
                    ),
                    false,
                    cx,
                ));
            }
        }
        if ew["operationId"].is_string() {
            tools = tools.child(button(
                command(
                    "everywhere.check",
                    tr("studio.check_again"),
                    "refresh-cw",
                    "",
                    json!({"reviewId":ew["reviewId"],"operationId":ew["operationId"]}),
                ),
                false,
                cx,
            ));
        }
        out.child(tools)
    }

    pub(super) fn render_studio(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let model = std::rc::Rc::clone(&self.model);
        let st = &model["studio"];
        let width = self.fit.max(200.);
        let narrow = width < 640.;
        let wide = width >= 960.;
        let mut page = stack_col()
            .id("studio")
            .w_full()
            .text_size(px(FONT_BODY))
            .line_height(px(LINE_BODY))
            .on_key_down(cx.listener(|p, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    p.studio.drag = None;
                    p.studio.drawer = false;
                    cx.notify();
                    return;
                }
                if !p.studio.editing || p.studio.selected.is_empty() {
                    return;
                }
                let n = if event.keystroke.modifiers.shift { 10 } else { 1 };
                let (dx, dy) = match event.keystroke.key.as_str() {
                    "left" => (-n, 0),
                    "right" => (n, 0),
                    "up" => (0, -n),
                    "down" => (0, n),
                    _ => return,
                };
                let c = find(&p.model["studio"]["canvases"], &p.studio.canvas);
                let v = json!({"op":"move","dx":dx,"dy":dy,"canvasId":c["id"],"sceneId":c["inspectedId"]});
                p.studio_send("layer.transform", &p.studio.selected.clone(), v);
                cx.stop_propagation();
            }));
        if let Some(err) = &self.error {
            page = page.child(notice::error(err, cx));
        }
        if st["cutout"].is_object() {
            return page.child(self.wizard(st, window, cx)).into_any_element();
        }
        let ew = &model["everywhere"];
        let mut header = row().child(state(&st["summary"]["status"], cx));
        let overview = find(&model["sections"], "stream-overview");
        if let Some(about) = overview["rows"][0]["about"].as_str().filter(|s| !s.is_empty()) {
            header = header.child(notice::note(about, cx));
        }
        if !list(&st["destinations"]).is_empty() {
            header = header.child(button(bind(&ew["button"], "", json!({})), false, cx));
        }
        let mut tools = row();
        for b in list(&overview["rows"][0]["control"]["buttons"]) {
            tools = tools.child(button(b.clone(), narrow, cx));
        }
        tools = tools.child(button(local("local.doctor", "doctor.title", "puzzle"), false, cx));
        let transport = &st["transport"];
        for a in list(&transport["actions"]) {
            let mut value = json!({"canvasId":"main"});
            match text(&a["id"]) {
                "studio.record" => value["enabled"] = (transport["record"] == "stopped").into(),
                "studio.pause" => value["enabled"] = (transport["record"] == "recording").into(),
                "studio.virtualCam" => value["enabled"] = (transport["virtualCamActive"] != true).into(),
                "studio.mode" => value["enabled"] = (transport["studioMode"] != true).into(),
                "studio.transition" => {
                    value["previewId"] = st["canvases"][0]["previewId"].clone();
                    value["transitionId"] = transport["transitionId"].clone();
                }
                _ => {}
            }
            tools = tools.child(button(bind(a, "", value), true, cx));
        }
        if list(&st["connections"]).len() > 1 {
            for conn in list(&st["connections"]).iter().filter(|c| c["connected"] == true) {
                tools = tools.child(button(
                    command(
                        "studio.pick",
                        text(&conn["name"]),
                        "radio",
                        "",
                        json!({"connectionId":conn["id"]}),
                    ),
                    false,
                    cx,
                ));
            }
        }
        if !narrow && !wide {
            tools = tools.child(button(
                local("local.drawer", "studio.destinations_info", "panel-right-open"),
                true,
                cx,
            ));
        }
        page = page.child(header).child(tools);
        if ew["reviewId"].is_string() {
            page = page.child(self.review(ew, cx));
        }
        if list(&st["canvases"]).is_empty() {
            return page
                .child(notice::info(
                    tr(if st["state"] == "loading" {
                        "stream.checking"
                    } else if st["state"] == "partial" {
                        "studio.failed"
                    } else {
                        "stream.obs_disconnected_notice"
                    }),
                    cx,
                ))
                .child(self.manager(&model, cx))
                .into_any_element();
        }
        let active = find(&st["canvases"], &self.studio.canvas);
        let mut telemetry = row().gap(px(SPACE_MD));
        for (k, label, arg) in [
            ("fps", "studio.fps", "value"),
            ("renderMs", "studio.render", "value"),
            ("droppedFrames", "studio.dropped", "count"),
            ("profile", "studio.profile", "name"),
            ("collection", "studio.collection", "name"),
        ] {
            let val = &st["telemetry"][k];
            if val.is_null() {
                continue;
            }
            let val = val.as_str().map(str::to_owned).unwrap_or_else(|| val.to_string());
            telemetry = telemetry.child(
                div()
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .text_color(theme::quiet(cx))
                    .child(trf(label, &[(arg, &val)])),
            );
        }
        page = page.child(telemetry);
        if narrow {
            page = page.child(options(
                self,
                &self.studio.tab,
                &[
                    ("stage", "studio.stage"),
                    ("scenes", "studio.scenes_audio"),
                    ("right", "studio.destinations_info"),
                ],
                width,
                false,
                window,
                cx,
            ));
            return match self.studio.tab.as_str() {
                "scenes" => page
                    .child(self.inspector(st, active, width, window, cx))
                    .child(self.mixer(st, width, window, cx)),
                "right" => page.child(self.right_pane(&model, width, window, cx)),
                _ => page.child(self.stage(st, active, width, window, cx)),
            }
            .into_any_element();
        }
        let left = if !wide {
            200.
        } else if width >= 1120. {
            224.
        } else {
            208.
        };
        let right = if width >= 1120. { 336. } else { 300. };
        let center = width - left - SPACE_MD - if wide { right + SPACE_MD } else { 0. };
        let mut deck = div()
            .flex()
            .items_start()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_MD))
            .child(self.inspector(st, active, left, window, cx));
        if !wide && self.studio.drawer {
            self.studio.feed.clear(window);
            deck = deck.child(self.right_pane(&model, center, window, cx));
        } else {
            deck = deck.child(
                stack_col()
                    .w(px(center))
                    .gap(px(SECTION_GAP))
                    .child(self.stage(st, active, center, window, cx))
                    .child(self.mixer(st, center, window, cx)),
            );
            if wide {
                deck = deck.child(self.right_pane(&model, right, window, cx));
            }
        }
        page.child(deck).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::fitted;
    use serde_json::json;

    #[test]
    fn stage_contains_the_canvas_in_both_orientations() {
        let (w, h, k) = fitted(&json!({"width":1920,"height":1080}), 372., 300.);
        assert_eq!(w, 372.);
        assert!((h - 209.25).abs() < 0.01);
        assert!((10. * k / k - 10.).abs() < 0.001);
        let (w, h, _) = fitted(&json!({"width":1080,"height":1920}), 160., 300.);
        assert_eq!(w, 160.);
        assert!((h - 284.444).abs() < 0.01);
    }
}
