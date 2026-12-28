//! The Stream page shares its forms, cards, replies and navigation with Sections.
#[path = "stream/dock.rs"]
mod dock;
#[path = "stream/feed.rs"]
mod feed;
#[path = "stream/lighter.rs"]
mod lighter;
#[path = "stream/live.rs"]
pub(crate) mod live;
#[path = "stream/maker.rs"]
mod maker;
#[path = "stream/mirror.rs"]
mod mirror;
#[path = "stream/performance.rs"]
mod performance;
#[path = "stream/transitions.rs"]
mod transitions;
use super::*;
use crate::controls::{body, dialog, health, notice, rows::Action, tabs};
use crate::i18n::{tr, trf};
use gpui_kit::component::{
    menu::DropdownMenu,
    slider::{Slider, SliderEvent, SliderState},
};
use gpui_kit::component::{notification::Notification, scroll::ScrollableElement};
use std::{
    cell::Cell,
    collections::HashSet,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// Below this width the canvas picker leaves the top bar for the context bar's first row.
const NARROW_BAR: f32 = 1000.;

#[derive(Default)]
pub(super) struct Studio {
    maker: Option<Box<maker::Maker>>,
    mirror: Option<Box<mirror::Mirror>>,
    tab: String,
    right: String,
    canvas: String,
    single_canvas: bool,
    selected: String,
    doctor: String,
    snap_off: bool,
    zoom: i8,
    serial: u64,
    dock_layout: Option<(String, f32)>,
    tables: HashMap<&'static str, Entity<TableState<Rows>>>,
    forms: HashMap<String, Entity<Form>>,
    stinger: transitions::Stinger,
    /// What the person ticked or unticked of what can make OBS lighter.
    lighter: HashMap<String, bool>,
    faders: HashMap<String, Fader>,
    meter_ticket: Option<String>,
    moving: bool,
    previews: Value,
    /// What the drawn view draws itself, by source id: texts and picture files on this computer.
    sources: Rc<Value>,
    /// The layers it reads that way, by source name, with how often their settings changed.
    source_sig: Vec<(String, u64)>,
    /// Counts connection changes: answers read for an older one are dropped.
    source_epoch: u64,
    /// Picture files decoded for the drawn view, by path, with the longest side they were decoded at.
    files: HashMap<String, (u32, Entity<StagePicture>)>,
    file_busy: HashSet<String>,
    file_failed: HashSet<String>,
    /// OBS's pictures of the layers the drawn view can't draw itself, by canvas and source name.
    layer_pics: HashMap<String, Entity<StagePicture>>,
    layer_pending: HashSet<String>,
    layer_failed: HashMap<String, String>,
    /// Layers set to no pictures: drawn as their card until the preview settings change.
    layer_off: HashSet<String>,
    layer_epoch: u64,
    /// The layers on the stage that want a picture, with the size each is drawn at.
    layers_on_stage: Vec<(String, u64)>,
    /// The window is in the background: the stage shows only the layout.
    away: bool,
    drag: Option<Gesture>,
    focus: Option<FocusHandle>,
    /// What OBS shows on each canvas, live while the stage is on screen.
    pictures: HashMap<String, Entity<StagePicture>>,
    /// Where those and the sound levels are painted, under and over the page.
    layers: Option<[Entity<live::Live>; 2]>,
    /// The views read from OBS's shared memory, by canvas, and whether the reader runs.
    feeds: HashMap<String, feed::Feed>,
    feeding: bool,
    /// Where OBS leaves a view's textures while it is being opened, by canvas.
    #[cfg(target_os = "linux")]
    doors: HashMap<String, feed::Door>,
    /// This graphics card couldn't show them: views go through memory.
    no_textures: bool,
    /// The sound levels read from OBS's memory, and what they were asked for: the connection and its inputs.
    levels: Option<feed::Levels>,
    levels_for: Option<String>,
    /// What there is no memory for: OBS sends those instead.
    levels_sent: Option<String>,
    /// New sound levels wait for the reader's next turn.
    levels_moved: bool,
    /// Canvases with a picture on its way.
    frame_pending: HashSet<String>,
    /// Canvases whose picture failed, by connection generation and scene: not asked again until those change.
    frame_failed: HashMap<String, String>,
    /// Canvases drawn by the last render, with the picture size each wants.
    on_stage: Vec<(String, u64)>,
    /// Pictures skipped in a row (a snapshot being read): retried a few times, then left to the next model.
    frame_skips: u8,
    /// The layer under the pointer, outlined on the live picture.
    hover: String,
    /// Arrow-key moves not sent yet, and whether one is on its way: one at a time, the rest added up.
    nudge: (i32, i32),
    nudging: bool,
    /// Redraws the page when the window gains or loses focus: nothing from OBS moves while it's away.
    activation: Option<Subscription>,
}

/// Picture files larger than this aren't read for the drawn view (shown as OBS draws them).
const FILE_MOST: u64 = 64 << 20;
/// Decoded bytes one picture file may take, every frame of an animation together.
const FILE_BUDGET: usize = 16 << 20;

/// What a change of the preview settings touches: None when it changes how every layer is shown,
/// else the sources whose own rate or preview picture changed.
fn preview_change(new: &Value, was: &Value) -> Option<Vec<String>> {
    let global = ["mode", "fps", "pace", "quality", "layerFps", "localMedia", "webPages"];
    if global.iter().any(|k| new[*k] != was[*k]) {
        return None;
    }
    let (empty, none) = (serde_json::Map::new(), vec![]);
    let (a, b) = (
        new["layers"].as_object().unwrap_or(&empty),
        was["layers"].as_object().unwrap_or(&empty),
    );
    let mut names: Vec<String> = a
        .keys()
        .chain(b.keys())
        .filter(|n| a.get(*n) != b.get(*n))
        .cloned()
        .collect();
    let (a, b) = (
        new["placeholders"].as_array().unwrap_or(&none),
        was["placeholders"].as_array().unwrap_or(&none),
    );
    names.extend(
        a.iter()
            .filter(|n| !b.contains(n))
            .chain(b.iter().filter(|n| !a.contains(n)))
            .map(|n| text(n).to_owned()),
    );
    names.sort();
    names.dedup();
    Some(names)
}

/// Transparent layers use PNG. Video and the raw feed use JPEG.
fn frame_image(v: &Value, cx: &App) -> Option<Arc<RenderImage>> {
    let (_, data) = text(&v["image"]).split_once("base64,")?;
    let format = if text(&v["image"]).starts_with("data:image/png;") {
        ImageFormat::Png
    } else {
        ImageFormat::Jpeg
    };
    Image::from_bytes(format, crate::controls::overlay::base64(data))
        .to_image_data(cx.svg_renderer())
        .ok()
}

/// A picture of the stage in its own entity, its memory freed with it.
fn stage_picture(image: Arc<RenderImage>, scene: String, cx: &mut App) -> Entity<StagePicture> {
    cx.new(|cx: &mut Context<StagePicture>| {
        cx.on_release(|p, cx| {
            if let Some(image) = p.image.take() {
                crate::controls::moving::let_go(vec![image], cx);
            }
        })
        .detach();
        StagePicture {
            image: Some(image),
            scene,
        }
    })
}

/// One canvas's (or layer's, or file's) picture: its own entity, so a new picture redraws only itself.
struct StagePicture {
    image: Option<Arc<RenderImage>>,
    scene: String,
}

impl Render for StagePicture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let Some(image) = &self.image else {
            return div().into_any_element();
        };
        crate::controls::picture::played(image.clone()).into_any_element()
    }
}

struct Fader {
    slider: Entity<SliderState>,
    meter: Entity<Vu>,
    last: Option<Instant>,
    _listener: Subscription,
}

/// Sound levels, and the picture of them on screen.
#[derive(Default)]
struct Vu([u8; 4], Option<live::Strip>);

/// A menu of commands: `separator` entries split it, `submenu` ones (with `items`) open another,
/// and `checked` ones show the choice in force.
fn popup(
    mut menu: PopupMenu,
    commands: &[Value],
    owner: &WeakEntity<Sections>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    for a in commands {
        if a["separator"] == true {
            menu = menu.separator();
            continue;
        }
        if let Some(items) = a["items"].as_array() {
            let (items, page) = (items.clone(), owner.clone());
            menu = menu.submenu_with_icon(
                Some(Icon::empty().path(format!("icons/{}.svg", text(&a["icon"])))),
                text(&a["label"]).to_owned(),
                window,
                cx,
                move |m, window, cx| popup(m, &items, &page, window, cx),
            );
            continue;
        }
        let page = owner.clone();
        let b = a.clone();
        let mut item = PopupMenuItem::new(text(&a["label"]).to_owned())
            .disabled(a["enabled"] == false)
            .on_click(move |_, window, cx| {
                let _ = page.update(cx, |p, cx| p.press(b.clone(), window, cx));
            });
        item = if a["checked"].is_boolean() {
            item.checked(a["checked"] == true)
        } else {
            item.icon(Icon::empty().path(format!("icons/{}.svg", text(&a["icon"]))))
        };
        menu = menu.item(item);
    }
    menu
}

fn rate_label(n: u64) -> String {
    if n == 0 {
        tr("studio.rate_off").to_owned()
    } else {
        trf("studio.rate", &[("count", &n.to_string())])
    }
}

/// OBS's own picture is live with the Streamerz module, and a series of screenshots without it.
fn view_name(p: &Value, raw: bool) -> &'static str {
    match (raw, p["shared"] == true) {
        (true, true) => "studio.view_obs",
        (true, false) => "studio.view_raw",
        (false, _) => "studio.view_drawn",
    }
}

/// The preview's own menu: drawn view or raw feed, the raw feed's speed and quality, and how often
/// the layers Streamerz can't draw are shown.
fn preview_commands(p: &Value) -> Vec<Value> {
    let choice = |label: String, value: Value, on: bool| {
        let mut c = command("studio.preview", &label, "", "", value);
        c["checked"] = on.into();
        c
    };
    let raw = p["mode"] == "raw";
    let mut feed: Vec<Value> = list(&p["feedRates"])
        .iter()
        .filter_map(Value::as_u64)
        .map(|n| choice(rate_label(n), json!({"fps": n}), p["fps"] == n))
        .collect();
    feed.push(command("local.create",tr("studio.custom_rate"),"gauge","",json!({"kind":"fps","fields":[
        {"key":"fps","label":tr("studio.custom_rate"),"widget":{"kind":"slider","min":1,"max":30,"step":1},"value":p["fps"]}]})));
    let quality: Vec<Value> = ["studio.quality_low", "studio.quality_normal", "studio.quality_high"]
        .iter()
        .enumerate()
        .map(|(q, key)| choice(tr(key).to_owned(), json!({"quality": q}), p["quality"] == q))
        .collect();
    let mut layers: Vec<Value> = list(&p["layerRates"])
        .iter()
        .filter_map(Value::as_u64)
        .map(|n| choice(rate_label(n), json!({"layerFps": n}), p["layerFps"] == n))
        .collect();
    layers.insert(
        0,
        choice(
            tr("studio.still").into(),
            json!({"layerFps":"still"}),
            p["layerFps"] == "still",
        ),
    );
    let mut items = vec![
        choice(tr(view_name(p, true)).to_owned(), json!({"mode": "raw"}), raw),
        choice(tr(view_name(p, false)).to_owned(), json!({"mode": "drawn"}), !raw),
        json!({"separator": true}),
    ];
    // Only what the view in use listens to.
    if raw {
        items.push(json!({"label": tr("studio.feed_rate"), "icon": "gauge", "items": feed}));
        items.push(json!({"label": tr("studio.feed_quality"), "icon": "image", "items": quality}));
        return items;
    }
    items.push(choice(
        tr("studio.local_media").into(),
        json!({"localMedia":p["localMedia"]!=true}),
        p["localMedia"] == true,
    ));
    items.push(choice(
        tr("studio.web_pages").into(),
        json!({"webPages":p["webPages"]!=true}),
        p["webPages"] == true,
    ));
    items.push(json!({"label": tr("studio.layer_rates"), "icon": "layers", "items": layers}));
    items
}

/// How often one layer the drawn view can't draw shows OBS's picture of it: its own rate, or back to
/// the default. None for a layer drawn some other way, or in the raw feed.
fn layer_rate(item: &Value, p: &Value, sources: &Value) -> Option<Value> {
    if p["mode"] == "raw" || drawn_kind(item, sources).0 != "live" {
        return None;
    }
    let name = text(&item["name"]);
    let own = p["layers"][name].as_u64();
    let base = if matches!(text(&item["category"]), "game" | "screen" | "window") {
        rate_label(0)
    } else {
        p["layerFps"]
            .as_u64()
            .map(rate_label)
            .unwrap_or_else(|| tr("studio.still").into())
    };
    let mut items = vec![{
        let mut c = command(
            "studio.preview",
            &trf(
                "studio.rate_default",
                &[(
                    "rate",
                    if matches!(text(&item["category"]), "browser" | "overlay" | "media") {
                        tr("studio.auto")
                    } else {
                        &base
                    },
                )],
            ),
            "",
            "",
            json!({"layer": name, "fps": null}),
        );
        c["checked"] = p["layers"][name].is_null().into();
        c
    }];
    let mut still = command(
        "studio.preview",
        tr("studio.still"),
        "",
        "",
        json!({"layer":name,"fps":"still"}),
    );
    still["checked"] = (p["layers"][name] == "still").into();
    items.push(still);
    for n in list(&p["layerRates"]).iter().filter_map(Value::as_u64) {
        let mut c = command(
            "studio.preview",
            &rate_label(n),
            "",
            "",
            json!({"layer": name, "fps": n}),
        );
        c["checked"] = (own == Some(n)).into();
        items.push(c);
    }
    Some(json!({"label": tr("studio.layer_rate"), "icon": "gauge", "items": items}))
}

fn menu_button(
    id: impl Into<ElementId>,
    key: &'static str,
    icon: &str,
    commands: Vec<Value>,
    cx: &Context<Sections>,
) -> impl IntoElement {
    menu_with_label(id, key, icon, commands, false, cx)
}

fn menu_with_label(
    id: impl Into<ElementId>,
    key: &'static str,
    icon: &str,
    commands: Vec<Value>,
    label: bool,
    cx: &Context<Sections>,
) -> impl IntoElement {
    let owner = cx.entity().downgrade();
    body::with_body(
        Button::new(id)
            .small()
            .h(px(CONTROL_HEIGHT))
            .tooltip(tr(key))
            .accessibility_label(tr(key))
            .disabled(commands.is_empty()),
        Some(icon),
        label.then(|| tr(key).to_owned()),
        cx,
    )
    .dropdown_menu(move |menu, window, cx| popup(menu, &commands, &owner, window, cx))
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

fn button_id(b: &Value, label: &str, short: bool) -> SharedString {
    SharedString::from(format!(
        "studio-{}-{}-{}-{}-{}-{}",
        text(&b["location"]),
        text(&b["value"]["canvasId"]),
        text(&b["id"]),
        text(&b["itemId"]),
        label,
        if short { "s" } else { "f" }
    ))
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
    let id = button_id(&b, &label, short);
    let primary = b["primary"] == true;
    let button = Button::new(id)
        .small()
        .h(px(CONTROL_HEIGHT))
        .when(b["primary"] == true, |b| b.primary())
        .accessibility_label(label.clone())
        .tooltip(tip)
        .disabled(b["enabled"] == false)
        .on_click(cx.listener(move |page, _, window, cx| page.press(b.clone(), window, cx)));
    body::filled(
        button,
        (!icon.is_empty()).then_some(icon.as_str()),
        (!short).then_some(label),
        primary,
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
    pub(super) fn sync_studio(&mut self, model: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let st = &model["studio"];
        let previous = self.model.clone();
        let old = &previous["studio"];
        self.studio.dock_layout = None;
        if st["connectionId"] != old["connectionId"]
            || st["generation"] != old["generation"]
            || st["cutout"].is_object() != old["cutout"].is_object()
        {
            self.request_meters(false);
            self.studio.forms.clear();
            self.studio.faders.clear();
            self.studio.drag = None;
            self.studio.selected.clear();
            self.studio.frame_failed.clear();
            self.studio.nudge = (0, 0);
            self.studio.nudging = false;
            self.drop_pictures(window, cx);
        }
        // A studio action that failed: a short red notice, not a card on the page.
        if let Some(note) = st["note"]
            .as_str()
            .filter(|n| st["note"] != old["note"] && !n.is_empty())
        {
            window.push_notification(Notification::error(note.to_owned()), cx);
        }
        self.studio.faders.retain(|id, f| {
            let input = find(&st["mixer"], id);
            if f.last.is_none() && input["volumeDb"].is_number() {
                let db = num(&input["volumeDb"]);
                if (f.slider.read(cx).value().end() - db).abs() > 0.05 {
                    f.slider.update(cx, |s, cx| s.set_value(db, window, cx));
                }
            }
            !input.is_null()
        });
        if st["cutout"] != old["cutout"] {
            self.studio.forms.retain(|key, _| !key.starts_with("cutout"));
        }
        if find(&st["canvases"], &self.studio.canvas).is_null() {
            self.studio.canvas = "main".into();
        }
        let c = find(&st["canvases"], &self.studio.canvas);
        if c["inspectedId"] != find(&old["canvases"], &self.studio.canvas)["inspectedId"] {
            self.studio.drag = None;
            self.studio.selected.clear();
        }
        // Texts and picture files the drawn view draws itself: read again when their settings change.
        let signature = |st: &Value| {
            let mut sig: Vec<(String, u64)> = list(&st["canvases"])
                .iter()
                .flat_map(|c| list(&scene_of(c)["items"]))
                .filter(|i| {
                    (matches!(text(&i["category"]), "text" | "image" | "media" | "browser" | "overlay")
                        || list(&st["preview"]["placeholders"]).contains(&i["name"]))
                        && i["visible"] == true
                })
                .map(|i| (text(&i["name"]).to_owned(), i["settingsRev"].as_u64().unwrap_or(0)))
                .collect();
            sig.sort();
            sig.dedup();
            sig
        };
        if st["generation"] != old["generation"] || st["connectionId"] != old["connectionId"] {
            self.studio.previews = Value::Null;
            self.studio.sources = Rc::new(Value::Null);
            self.studio.source_sig.clear();
            self.studio.source_epoch += 1;
            self.drop_files(window, cx);
        }
        if c["inspectedId"] != find(&old["canvases"], &self.studio.canvas)["inspectedId"] {
            // Layers the new scene shares keep their pictures; the stage drops the others.
            self.studio.frame_failed.clear();
            self.studio.layer_failed.clear();
        }
        let (new, was) = (&st["preview"], &old["preview"]);
        if new != was && was.is_object() {
            if let Some(names) = preview_change(new, was) {
                // One layer's own rate or preview picture: only that layer starts over.
                let keys: Vec<String> = self
                    .studio
                    .layers_on_stage
                    .iter()
                    .map(|(k, _)| k.clone())
                    .filter(|k| k.split('\u{1f}').nth(1).is_some_and(|n| names.iter().any(|x| x == n)))
                    .collect();
                self.forget_layers(&keys);
                // Their sources are read again: a preview picture added or taken away.
                self.studio.source_sig.retain(|(n, _)| !names.contains(n));
            } else {
                self.reset_layers();
                self.end_feeds(cx);
                self.studio.frame_failed.clear();
                self.studio.layer_failed.clear();
            }
        }
        let sig = signature(st);
        if sig != self.studio.source_sig {
            let changed: Vec<&str> = sig
                .iter()
                .filter(|e| !self.studio.source_sig.contains(e))
                .map(|(name, _)| name.as_str())
                .collect();
            if !changed.is_empty() {
                self.studio.serial += 1;
                send(
                    json!({"request":"StreamerzStudioFrame","textPreview":true,"names":changed,
                    "connectionId":st["connectionId"],"generation":st["generation"],
                    "id":format!("{}:studio-frame:src-{}-{}",self.route,self.studio.source_epoch,self.studio.serial)}),
                );
            }
            self.studio.source_sig = sig;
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
        let route = if id == "studio.ask_ai" {
            "studio-frame:ask"
        } else if id == "layer.transform" && value["op"] == "move" {
            "studio-frame:nudge"
        } else if value["intermediate"] == true {
            if self.studio.moving {
                return;
            }
            self.studio.moving = true;
            "studio-frame:motion"
        } else {
            "act"
        };
        send(
            json!({"request":"StreamerzCoreAction","domain":"stream","action":id,"itemId":item,"value":value,"id":format!("{}:{route}",self.route)}),
        );
    }

    pub(super) fn studio_press(&mut self, b: Value, window: &mut Window, cx: &mut Context<Self>) {
        let id = text(&b["id"]);
        let item = text(&b["itemId"]);
        let mut v = b["value"].clone();
        match id {
            "local.performance" => self.performance_dialog(window, cx),
            "local.lighter" => self.lighter_dialog(window, cx),
            "local.links" => self.links_dialog(&b, window, cx),
            "local.transitions" => self.transitions_dialog(window, cx),
            "local.stinger" => {
                let fields = transitions::filled(&self.model["studio"]["transitions"]["fields"], &v["look"]);
                self.stinger_dialog(item, tr("transitions.edit"), fields, window, cx);
            }
            "scene.remove" | "layer.remove" | "filter.remove" | "transition.remove" => {
                let key = match id {
                    "transition.remove" => "transitions.remove_ask",
                    "scene.remove" => "studio.remove_scene_confirm",
                    "filter.remove" => "studio.remove_filter_confirm",
                    _ => "studio.remove_confirm",
                };
                let question = trf(key, &[("name", text(&v["name"]))]);
                let (id, item) = (id.to_owned(), item.to_owned());
                v["confirm"] = true.into();
                let owner = cx.entity().downgrade();
                dialog::confirm(window, cx, tr("btn.delete").into(), question, true, move |_, cx| {
                    let _ = owner.update(cx, |p, _| p.studio_send(&id, &item, v.clone()));
                });
            }
            "scene.rename" | "layer.rename" => {
                v["fields"] =
                    json!([{"key":"name","label":tr("studio.new_name"),"value":v["name"],"widget":{"kind":"text"}}]);
                v["operation"] = id.into();
                self.studio_press(
                    command("local.create", tr("studio.rename"), "pencil", item, v),
                    window,
                    cx,
                );
            }
            "layer.edit" => {
                self.studio.serial += 1;
                v["request"] = "StreamerzStudioFrame".into();
                v["properties"] = true.into();
                v["itemId"] = item.into();
                v["connectionId"] = self.model["studio"]["connectionId"].clone();
                v["generation"] = self.model["studio"]["generation"].clone();
                v["id"] = format!("{}:studio-frame:properties", self.route).into();
                send(v);
            }
            "local.doctor" => {
                self.studio.doctor = item.into();

                let page = cx.entity().downgrade();
                self.studio_send("doctor.module", "", json!({}));
                window.open_dialog(cx, move |shell, window, cx| {
                    let mut content = div();
                    let _ = page.update(cx, |p, cx| content = p.doctor(window, cx));
                    let refresh_page = page.clone();
                    let refresh = Button::new("doctor-refresh")
                        .small()
                        .h(px(CONTROL_HEIGHT))
                        .icon(Icon::empty().path("icons/refresh-cw.svg"))
                        .label(tr("studio.check_again"))
                        .on_click(move |_, _, cx| {
                            let _ = refresh_page.update(cx, |p, cx| {
                                let action = if p.model["studio"]["connectionId"].is_string() {
                                    "doctor.check"
                                } else {
                                    "doctor.module"
                                };
                                p.studio_send(action, "", json!({}));
                                cx.notify();
                            });
                        })
                        .into_any_element();
                    let close = Button::new("doctor-close")
                        .small()
                        .h(px(CONTROL_HEIGHT))
                        .primary()
                        .label(tr("dialogs.close"))
                        .on_click(|_, window, cx| dialog::dismiss(window, cx));
                    dialog::shell(shell, tr("doctor.title").to_owned(), 840., window, cx)
                        .child(dialog::body(
                            div()
                                .id("doctor-body")
                                .max_h(px(dialog::fit_height(180., 180., 680., window)))
                                .overflow_y_scroll()
                                .child(content),
                        ))
                        .footer(dialog::footer(Some(refresh), close, cx))
                });
            }
            "local.plugin" => {
                self.studio.doctor = item.into();
                window.refresh();
            }
            "local.canvas" => {
                self.studio.canvas = item.into();
                self.studio.selected.clear();
                self.studio.single_canvas = true;
            }
            "local.select" => {
                if let Some(canvas) = v["canvasId"].as_str() {
                    self.studio.canvas = canvas.to_owned();
                }
                self.studio.selected = item.into();
                if let Some(focus) = &self.studio.focus {
                    focus.focus(window, cx);
                }
            }
            "local.placeholder" => {
                let source = item.to_owned();
                let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: None,
                });
                cx.spawn(async move |page, cx| {
                    if let Ok(Ok(Some(files))) = picked.await {
                        if let Some(file) = files.first() {
                            let _ = page.update(cx, |page, _| {
                                page.studio_send("studio.preview", "", json!({"layer":source,"placeholder":file}))
                            });
                        }
                    }
                })
                .detach();
            }
            "local.create" | "local.filter" => {
                let target = item.to_owned();
                let filter = id == "local.filter";
                if filter {
                    let presets = &self.model["studio"]["filterPresets"];
                    v["fields"] = json!([
                        {"key":"effect","label":tr("studio.effect"),"value":0,
                         "widget":{"kind":"pick","options":list(presets).iter().map(|p|&p["label"]).collect::<Vec<_>>()}},
                        {"key":"name","label":tr("studio.new_name"),"value":"","widget":{"kind":"text"}}
                    ]);
                }
                let label = text(&b["label"]).to_owned();
                if let Some(fields) = v["fields"].as_array_mut() {
                    for (i, f) in fields.iter_mut().enumerate() {
                        f["line"] = i.into();
                    }
                }
                self.studio.forms.remove("create");
                let form = self.fields("create", list(&v["fields"]).to_vec(), window, cx);
                let owner = cx.entity().downgrade();
                let apply = v["kind"] == "fps" || v["operation"].is_string();
                let shared = matches!(v["operation"].as_str(), Some("layer.rename" | "layer.edit"));
                let submit = move |window: &mut Window, cx: &mut App| {
                    let _ = owner.update(cx, |p, cx| {
                        let mut data = v.clone();
                        let Some(form) = p.studio.forms.get("create") else {
                            window.push_notification(Notification::error(tr("studio.changed")), cx);
                            dialog::dismiss(window, cx);
                            return;
                        };
                        for (k, val) in form.read(cx).by_key(cx) {
                            data[k] = val;
                        }
                        if filter {
                            let index = data["effect"].as_u64().unwrap_or(0) as usize;
                            let preset = &p.model["studio"]["filterPresets"][index];
                            data["preset"] = preset["id"].clone();
                            if text(&data["name"]).trim().is_empty() {
                                data["name"] = preset["label"].clone();
                            }
                            if let Some(map) = data.as_object_mut() {
                                map.remove("fields");
                                map.remove("effect");
                            }
                            p.studio_send("filter.create", &target, data);
                        } else if data["kind"] == "fps" {
                            p.studio_send("studio.preview", "", json!({"fps":num(&data["fps"]).round() as u64}));
                        } else {
                            if data["operation"] != "layer.edit" && text(&data["name"]).trim().is_empty() {
                                window.push_notification(Notification::error(tr("studio.name_required")), cx);
                                return;
                            }
                            if let Some(idx) = data["page"].as_u64() {
                                data["group"] = data["pages"][idx as usize]["group"].clone();
                                data["file"] = data["pages"][idx as usize]["file"].clone();
                                data["style"] = data["pages"][idx as usize]["style"].clone();
                            }
                            if let Some(map) = data.as_object_mut() {
                                map.remove("pages");
                                map.remove("fields");
                            }
                            let operation = match data["operation"].as_str() {
                                Some("layer.edit") => "layer.edit",
                                Some("scene.rename") => "scene.rename",
                                Some("layer.rename") => "layer.rename",
                                _ if data["kind"] == "scene" => "scene.create",
                                _ => "layer.create",
                            };
                            p.studio_send(operation, &target, data);
                        }
                        dialog::dismiss(window, cx);
                    });
                };
                let enter = submit.clone();
                window
                    .subscribe(
                        &form,
                        cx,
                        move |_, _: &crate::controls::form::InlineConfirm, window, cx| enter(window, cx),
                    )
                    .detach();
                window.open_dialog(cx, move |shell, window, cx| {
                    let submit = submit.clone();
                    let ok = Button::new("studio-commit")
                        .small()
                        .primary()
                        .label(tr(if apply { "studio.apply" } else { "studio.add" }))
                        .on_click(move |_, window, cx| submit(window, cx));
                    dialog::shell(shell, label.clone(), 480., window, cx)
                        .child(dialog::body(
                            stack_col()
                                .when(shared, |d| d.child(notice::note(tr("studio.shared"), cx)))
                                .when(filter, |d| d.child(notice::note(tr("studio.filter_scope"), cx)))
                                .child(form.clone()),
                        ))
                        .footer(dialog::footer(None, ok, cx))
                });
            }
            "local.properties" => {
                self.studio.canvas = text(&v["canvasId"]).into();
                self.studio.selected = item.into();
                self.properties(item, window, cx);
            }
            "local.dual" => self.studio.single_canvas = false,
            "local.snap" => self.studio.snap_off = !self.studio.snap_off,
            "local.zoom_out" => self.studio.zoom = (self.studio.zoom - 1).max(-4),
            "local.zoom_in" => self.studio.zoom = (self.studio.zoom + 1).min(6),
            "local.fit" => self.studio.zoom = 0,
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
                    "transform" => {
                        let c = find(&self.model["studio"]["canvases"], text(&v["canvasId"]));
                        let Some(source) = layer(list(&scene_of(c)["items"]), item) else {
                            return;
                        };
                        for (size, scale, bounds) in
                            [("width", "scaleX", "boundsWidth"), ("height", "scaleY", "boundsHeight")]
                        {
                            let next = fields[size].take();
                            fields.as_object_mut().unwrap().remove(size);
                            if source["bounded"] == true {
                                fields[bounds] = next;
                            } else {
                                fields[scale] = (num(&source["transform"][scale]) * num(&next)
                                    / num(&source["geometry"]["frame"][size]))
                                .into();
                            }
                        }
                        self.studio_send("layer.transform",item,json!({"op":"patch","patch":fields,"canvasId":v["canvasId"],"sceneId":v["sceneId"],"revision":v["revision"]}));
                    }
                    "cutout.profile" => self.studio_send(
                        "cutout.profileSave",
                        item,
                        json!({"name":fields["name"],"revision":v["revision"]}),
                    ),
                    "cutout.region" | "cutout.place" => {
                        let mut edits = json!({});
                        for k in ["radiusPx", "featherPx"] {
                            if let Some(n) = fields.as_object_mut().and_then(|f| f.remove(k)) {
                                edits[k] = n;
                            }
                        }
                        edits[if key == "cutout.region" { "region" } else { "placement" }] = fields;
                        self.studio_send("cutout.update", item, json!({"changes":edits,"revision":v["revision"]}));
                    }
                    _ => return,
                }
            }
            _ => {
                if id == "scene.inspect" && v["canvasId"].is_string() {
                    self.studio.canvas = text(&v["canvasId"]).into();
                    self.studio.selected.clear();
                }
                if id == "studio.refresh" {
                    self.reset_layers();
                    self.studio.layer_failed.clear();
                    self.drop_files(window, cx);
                }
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

    fn studio_columns_table(
        &mut self,
        key: &'static str,
        columns: Vec<Value>,
        items: Vec<Value>,
        (width, limit): (f32, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = if matches!(key, "scenes" | "layers" | "vertical-scenes" | "vertical-layers") {
            limit
        } else {
            items.len().clamp(1, limit)
        };
        let model = json!({"columns":columns,"rows":items,"actions":[]});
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
        if table.read(cx).delegate().model.as_ref() != &model || table.read(cx).delegate().fit != width {
            table.update(cx, |table, cx| {
                let rows = table.delegate_mut();
                rows.model = model.into();
                rows.fit = width;
                rows.layout();
                let selected = list(&rows.model["rows"]).iter().position(|r| r["selected"] == true);
                table.refresh(cx);
                if let Some(row) = selected.filter(|row| table.selected_row() != Some(*row)) {
                    table.set_selected_row(row, cx);
                    table.scroll_to_row(row, cx);
                }
            });
        }
        Self::table_view(key, table, count)
    }

    fn table_view(key: &'static str, table: Entity<TableState<Rows>>, count: usize) -> AnyElement {
        let keys = table.clone();
        div()
            .id(key)
            .min_w_0()
            .w_full()
            .h(px(theme::HEADER_ROW_HEIGHT + CONTROL_HEIGHT * count as f32 + SPACE_XS))
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if window.has_active_dialog(cx)
                    || ev.keystroke.modifiers.control
                    || ev.keystroke.modifiers.alt
                    || ev.keystroke.modifiers.platform
                    || ev.is_held
                {
                    return;
                }
                if KeyMenu::wanted(&ev.keystroke) && Rows::open_key_menu(&keys, window, cx) {
                    cx.stop_propagation();
                } else if let Some(row) = keys.read(cx).selected_row() {
                    let rows = keys.read(cx).delegate();
                    if let Some(i) = dock::shortcut(&rows.model["rows"][row], &ev.keystroke.key) {
                        let action = rows.action.clone();
                        action(Action::Custom(i), row, window, cx);
                        cx.stop_propagation();
                    }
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

    fn studio_table(
        &mut self,
        key: &'static str,
        title: &str,
        items: Vec<Value>,
        (width, limit): (f32, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.studio_columns_table(
            key,
            vec![json!({"key":"name","label":title,"width":width})],
            items,
            (width, limit),
            window,
            cx,
        )
    }

    fn module_setup(&self, cx: &Context<Self>) -> Div {
        let module = &self.model["studio"]["module"];
        let mut line = row().justify_between().child(heading(tr("module.title"), cx));
        if module["canInstall"] == true {
            let key = if module["update"] == true {
                "module.update"
            } else {
                "module.install"
            };
            let mut install = local("doctor.install", key, "download");
            install["primary"] = true.into();
            line = line.child(button(install, false, cx));
        } else if module["status"].is_object() {
            line = line.child(state(&module["status"], cx));
        }
        stack_col()
            .child(line)
            .child(notice::note(text(&module["message"]), cx))
    }

    fn doctor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let plugins = list(&self.model["studio"]["plugins"]);
        let selected = plugins
            .iter()
            .find(|p| p["id"] == self.studio.doctor)
            .or_else(|| plugins.first())
            .cloned()
            .unwrap_or_default();
        let width = (f32::from(window.viewport_size().width) - 4. * SPACE_LG).min(780.);
        let col_plugin = (width * 0.27).clamp(150., 210.).floor();
        let col_status = (width * 0.21).clamp(120., 170.).floor();
        let col_enables = (width - col_plugin - col_status).max(200.);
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
            let name = text(&p["name"]).to_owned();
            let status_label = text(&p["status"]["label"]).to_owned();
            let benefit = text(&p["benefit"]).to_owned();
            rows.push(json!({
                "id": text(&p["id"]),
                "name": name,
                "commands": cmds,
                "cells": [
                    {"text": name, "icon": "puzzle", "tip": name},
                    {"text": status_label, "health": p["status"]["health"], "tip": status_label},
                    {"text": benefit, "tip": benefit}
                ]
            }));
        }
        let cols = vec![
            json!({"key":"name","label":tr("doctor.plugin"),"width":col_plugin}),
            json!({"key":"status","label":tr("doctor.status"),"width":col_status}),
            json!({"key":"enables","label":tr("doctor.enables"),"width":col_enables}),
        ];
        let table = self.studio_columns_table("plugins", cols, rows, (width, 8), window, cx);
        let doctor = &self.model["studio"]["doctor"];
        let conn_id = self.model["studio"]["connectionId"].as_str().unwrap_or_default();
        let conn_name = list(&self.model["studio"]["connections"])
            .iter()
            .find(|c| c["id"] == conn_id)
            .and_then(|c| c["name"].as_str())
            .unwrap_or_default();
        let mut parts = Vec::new();
        if !conn_name.is_empty() {
            parts.push(trf("doctor.connection", &[("name", conn_name)]));
        }
        parts.push(text(&doctor["summary"]).to_owned());
        if doctor["checked"].is_object() {
            parts.push(text(&doctor["checked"]).to_owned());
        }
        let meta = notice::note(&parts.join(". "), cx);
        let mut view = stack_col()
            .child(self.module_setup(cx))
            .child(meta)
            .child(notice::note(tr("doctor.recommended"), cx));
        if self.model["studio"]["connectionId"].is_null() {
            view = view.child(notice::info(tr("doctor.offline"), cx));
        }
        let benefit_text = text(&selected["benefit"]).to_owned();
        let mut detail = stack_col()
            .p(px(SPACE_MD))
            .rounded(px(6.))
            .border_1()
            .border_color(theme::row_border(cx))
            .bg(theme::row_surface(cx))
            .child(
                row()
                    .justify_between()
                    .child(heading(text(&selected["name"]), cx))
                    .child(state(&selected["status"], cx)),
            )
            .child(benefit_text.clone());
        let mut seen = std::collections::HashSet::new();
        seen.insert(benefit_text);
        for line in list(&selected["evidence"]).iter().chain(list(&selected["guide"])) {
            let line_text = text(line).trim().to_owned();
            if !line_text.is_empty() && seen.insert(line_text.clone()) {
                detail = detail.child(notice::note(&line_text, cx));
            }
        }
        let actions: Vec<_> = list(&selected["actions"])
            .iter()
            .filter(|a| text(&a["id"]) != "doctor.check")
            .map(|a| button(bind(a, text(&selected["id"]), json!({})), false, cx))
            .collect();
        if !actions.is_empty() {
            detail = detail.child(row().children(actions));
        }
        view.child(table).child(detail)
    }

    fn fields(&mut self, key: &str, fields: Vec<Value>, window: &mut Window, cx: &mut Context<Self>) -> Entity<Form> {
        self.studio
            .forms
            .entry(key.into())
            .or_insert_with(|| {
                cx.new(|cx| {
                    Form::new(
                        json!({"inline":true,"autofocus":key=="create","json":false,"fields":fields}),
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
    selected: &str,
    choices: &[(&str, &'static str)],
    width: f32,
    right: bool,
    window: &Window,
    cx: &Context<Sections>,
) -> AnyElement {
    let owner = cx.entity().downgrade();
    let tabs = json!({"selected":selected,"availableWidth":width,"options":choices.iter().map(|(id,label)|json!({"id":id,"label":tr(label)})).collect::<Vec<_>>()});

    tabs::bar(&tabs, window, cx, move |tab, _window, cx| {
        let _ = owner.update(cx, |p, cx| {
            if right {
                p.studio.right = tab;
            } else {
                p.studio.tab = tab;
            }
            cx.notify();
        });
    })
    .into_any_element()
}

fn layer_commands(item: &Value, scope: &Value) -> Vec<Value> {
    let id = text(&item["id"]);
    let mut props = command(
        "local.properties",
        tr("studio.transform"),
        "sliders-horizontal",
        id,
        scope.clone(),
    );
    props["enabled"] = (item["locked"] != true && item["geometry"].is_object()).into();
    let mut commands = vec![props];
    for a in list(&item["actions"]) {
        let mut v = scope.clone();
        let key = text(&a["id"]);
        match key {
            "layer.visible" => v["enabled"] = (item["visible"] != true).into(),
            "layer.lock" => v["enabled"] = (item["locked"] != true).into(),
            "cutout.begin" => v["sourceId"] = item["sourceId"].clone(),
            _ => {}
        }
        if matches!(key, "layer.rename" | "layer.remove") {
            v["name"] = item["name"].clone();
        }
        let mut b = bind(a, id, v);
        b["inline"] = matches!(key, "layer.visible" | "layer.lock").into();
        commands.push(b);
    }
    if item["category"] != "audio" {
        commands.push(command(
            "local.filter",
            tr("studio.add_filter"),
            "plus",
            id,
            scope.clone(),
        ));
        commands.push(command(
            "local.placeholder",
            tr("studio.placeholder"),
            "image",
            text(&item["name"]),
            json!({}),
        ));
        if item["placeholder"] == true {
            commands.push(command(
                "studio.preview",
                tr("studio.remove_placeholder"),
                "rotate-ccw",
                "",
                json!({"layer":item["name"],"placeholder":null}),
            ));
        }
    }
    if let Some(row) = item["overlay"]["id"].as_str() {
        commands.push(json!({"id":"overlay_settings","form":format!("overlay:settings:{row}"),"icon":"settings","label":tr("studio.overlay_settings")}));
        if item["overlay"]["controls"].as_u64().unwrap_or(0) > 0 {
            commands.push(json!({"id":"overlay_controls","form":format!("overlay:controls:{row}"),"icon":"zap","label":tr("studio.overlay_controls")}));
        }
    }
    for f in list(&item["filters"]) {
        let mut remove = scope.clone();
        remove["name"] = f["name"].clone();
        remove["sourceId"] = item["sourceId"].clone();
        commands.push(command(
            "filter.remove",
            &trf("studio.remove_filter", &[("name", text(&f["name"]))]),
            "trash-2",
            text(&f["id"]),
            remove,
        ));
        commands.push(bind(&f["actions"][0], text(&f["id"]), {
            let mut v = scope.clone();
            v["enabled"] = (f["enabled"] != true).into();
            v["sourceId"] = item["sourceId"].clone();
            v
        }));
    }
    commands
}

fn add_layers(items: &[Value], scope: &Value, rows: &mut Vec<Value>) {
    for item in items {
        let id = text(&item["id"]);
        let mut commands = vec![command(
            "local.select",
            text(&item["name"]),
            "layers",
            id,
            scope.clone(),
        )];
        commands.extend(layer_commands(item, scope));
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
    fn properties(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let st = &model["studio"];
        let canvas = find(&st["canvases"], &self.studio.canvas);
        let scene = find(&canvas["scenes"], text(&canvas["inspectedId"]));
        let Some(item) = layer(list(&scene["items"]), id) else {
            return;
        };
        let mut t = item["transform"].clone();
        for k in ["width", "height"] {
            t[k] = item["geometry"]["frame"][k].clone();
        }
        let fields = [
            ("positionX", "cutout.x"),
            ("positionY", "cutout.y"),
            ("width", "cutout.width"),
            ("height", "cutout.height"),
            ("rotation", "studio.angle"),
            ("cropLeft", "studio.left"),
            ("cropTop", "studio.top"),
            ("cropRight", "studio.right"),
            ("cropBottom", "studio.bottom"),
        ]
        .iter()
        .enumerate()
        .map(|(i, (k, label))| field(k, label, &t[*k], i / 2))
        .collect();
        self.studio.forms.remove("transform");
        let form = self.fields("transform", fields, window, cx);
        let owner = cx.entity().downgrade();
        let apply = command(
            "local.fields",
            tr("studio.transform"),
            "check",
            id,
            json!({"key":"transform","canvasId":canvas["id"],"sceneId":canvas["inspectedId"],"revision":st["revision"]}),
        );
        window.open_dialog(cx, move |shell, window, cx| {
            let owner = owner.clone();
            let apply = apply.clone();
            let ok = Button::new("apply-transform")
                .primary()
                .small()
                .label(tr("studio.transform"))
                .on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |p, cx| p.press(apply.clone(), window, cx));
                    dialog::dismiss(window, cx);
                });
            dialog::shell(shell, tr("studio.transform"), 560., window, cx)
                .child(dialog::body(
                    div()
                        .id("studio-properties")
                        .max_h(px(dialog::fit_height(180., 140., 500., window)))
                        .overflow_y_scroll()
                        .child(form.clone()),
                ))
                .footer(dialog::footer(None, ok, cx))
        });
    }

    /// Sends the arrow-key moves added up since the last one, unless one is still on its way: held
    /// keys repeat faster than OBS answers, and a second move while one runs would be refused.
    fn send_nudge(&mut self) {
        if self.studio.nudging || self.studio.nudge == (0, 0) {
            return;
        }
        let (dx, dy) = std::mem::take(&mut self.studio.nudge);
        let c = find(&self.model["studio"]["canvases"], &self.studio.canvas);
        let value =
            json!({"op":"move","dx":dx,"dy":dy,"canvasId":c["id"],"sceneId":c["inspectedId"],"intermediate":false});
        self.studio.nudging = true;
        self.studio_send("layer.transform", &self.studio.selected.clone(), value);
    }

    fn request_meters(&mut self, on: bool) {
        if !on && self.studio.meter_ticket.is_none() {
            return;
        }
        self.studio.levels = None;
        let shared = self.levels_key();
        let st = &self.model["studio"];
        self.studio.serial += 1;
        let ticket = format!("meters-{}", self.studio.serial);
        send(
            json!({"request":"StreamerzStudioFrame","id":format!("{}:studio-frame:{ticket}",self.route),
            "connectionId":st["connectionId"],"generation":st["generation"],"meters":on,"shared":shared.is_some()}),
        );
        self.studio.meter_ticket = on.then_some(ticket);
        self.studio.levels_for = shared.filter(|_| on);
    }

    /// What the levels in OBS's memory would be asked for. None when this OBS has none.
    fn levels_key(&self) -> Option<String> {
        let st = &self.model["studio"];
        let key = (st["module"]["levels"] == true).then(|| {
            let ids = list(&st["mixer"]).iter().map(|input| text(&input["id"]));
            let ids = ids.collect::<Vec<_>>().join(" ");
            format!("{} {} {ids}", st["connectionId"], st["generation"])
        });
        key.filter(|key| self.studio.levels_sent.as_ref() != Some(key))
    }

    /// OBS let the levels go, as after the computer slept: the page asks for them again.
    fn levels_lost(&mut self, cx: &mut Context<Self>) {
        self.studio.levels_for = None;
        cx.notify();
    }

    /// Asks for the next picture of a canvas on screen, one at a time (the core keeps the pace).
    fn request_frame(&mut self, cid: &str, edge: u64) {
        let st = &self.model["studio"];
        let c = find(&st["canvases"], cid);
        if c["canSample"] != true || !c["inspectedId"].is_string() || self.studio.frame_pending.contains(cid) {
            return;
        }
        let key = format!("{}/{}", st["generation"], text(&c["inspectedId"]));
        if self.studio.frame_failed.get(cid) == Some(&key) {
            return;
        }
        // OBS shares this scene already, at this size or close to it.
        if self
            .studio
            .feeds
            .get(cid)
            .is_some_and(|f| f.scene == text(&c["inspectedId"]) && edge <= f.edge + f.edge / 4 && f.edge <= edge * 2)
        {
            return;
        }
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut ask = json!({"request":"StreamerzStudioFrame","id":format!("{}:studio-frame:pic-{cid}",self.route),
            "connectionId":st["connectionId"],"generation":st["generation"],"canvasId":cid,
            "sceneId":c["inspectedId"],"maxEdge":edge});
        #[cfg(target_os = "linux")]
        if st["preview"]["shared"] == true && !self.studio.no_textures {
            if let Some(door) = feed::Door::open() {
                ask["socket"] = door.path().into();
                self.studio.doors.insert(cid.to_owned(), door);
            }
        }
        self.studio.frame_pending.insert(cid.to_owned());
        send(ask);
    }

    fn take_picture(&mut self, cid: &str, v: Value, cx: &mut Context<Self>) {
        self.studio.frame_pending.remove(cid);
        #[cfg(target_os = "linux")]
        if !v["shared"].is_object() {
            self.studio.doors.remove(cid);
        }
        let edge = self.studio.on_stage.iter().find(|(c, _)| c == cid).map(|(_, e)| *e);
        if crate::error::StreamerzError::from_response(&v).is_some() {
            let st = &self.model["studio"];
            let c = find(&st["canvases"], cid);
            self.studio.frame_failed.insert(
                cid.to_owned(),
                format!("{}/{}", st["generation"], text(&c["inspectedId"])),
            );
            cx.notify();
            return;
        }
        if v["skipped"] == true {
            // A snapshot was being read: try again shortly, a few times, while the stage shows.
            if edge.is_some() && self.studio.frame_skips < 20 {
                self.studio.frame_skips += 1;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(250)).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
            return;
        }
        self.studio.frame_skips = 0;
        // Off the stage now (another page, or the window in the background): not kept.
        if edge.is_none() {
            return;
        }
        if v["shared"].is_object() {
            let textures = v["shared"]["slots"].is_u64();
            if !self.follow_feed(cid, &v, cx) && textures {
                self.studio.no_textures = true;
                cx.notify();
            } else if !self.studio.feeds.contains_key(cid) {
                // An OBS in a sandbox keeps its memory to itself: the core falls back to the other views.
                let st = &self.model["studio"];
                send(
                    json!({"request":"StreamerzStudioFrame","id":format!("{}:studio-frame:refuse",self.route),
                    "connectionId":st["connectionId"],"generation":st["generation"],"refuseShared":true}),
                );
            }
            return;
        }
        let Some(image) = frame_image(&v, cx) else { return };
        self.show_picture(cid, image, text(&v["sceneId"]).to_owned(), None, cx);
        if let Some(edge) = edge {
            self.request_frame(cid, edge);
        }
    }

    /// Puts a canvas's new picture on the stage, letting the one before go unless it comes back (is in `kept`).
    fn show_picture(
        &mut self,
        cid: &str,
        image: Arc<RenderImage>,
        scene: String,
        kept: Option<&Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        let old = match self.studio.pictures.get(cid) {
            Some(picture) => {
                let (old, other) = picture.update(cx, |p, _| {
                    let other = p.scene != scene;
                    p.scene = scene;
                    (p.image.replace(image), other)
                });
                if other {
                    cx.notify();
                }
                self.redraw_pictures(cx);
                old
            }
            None => {
                let picture = stage_picture(image, scene, cx);
                self.studio.pictures.insert(cid.to_owned(), picture);
                // The stage switches from the layout drawing to the picture.
                cx.notify();
                None
            }
        };
        if let Some(old) = old.filter(|old| Some(old) != kept) {
            crate::controls::moving::let_go(vec![old], cx);
        }
    }

    /// Forgets the pictures of some layers here; their pages restart when next asked for.
    fn forget_layers(&mut self, keys: &[String]) {
        for key in keys {
            self.studio.layer_pending.remove(key);
            self.studio.layer_off.remove(key);
            self.studio.layer_failed.remove(key);
            self.studio.layer_pics.remove(key);
        }
    }

    /// Tells the core which layers are still on the stage: the others close, these run on untouched.
    fn keep_layers(&self) {
        let names: Vec<&str> = self
            .studio
            .layers_on_stage
            .iter()
            .filter_map(|(k, _)| k.split('\u{1f}').nth(1))
            .collect();
        send(
            json!({"request":"StreamerzStudioFrame","id":format!("{}:studio-frame:keep",self.route),
            "keepLayers":names}),
        );
    }

    /// Starts every layer over: another connection, or a change to how all of them are shown.
    fn reset_layers(&mut self) {
        self.studio.layer_epoch += 1;
        self.studio.layer_pending.clear();
        self.studio.layer_off.clear();
        self.studio.layer_pics.clear();
        send(
            json!({"request":"StreamerzStudioFrame","id":format!("{}:studio-frame:reset",self.route),"resetLayers":true}),
        );
    }

    fn drop_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, picture) in self.studio.pictures.drain().chain(self.studio.layer_pics.drain()) {
            if let Some(old) = picture.update(cx, |p, _| p.image.take()) {
                let _ = window.drop_image(old.clone());
                crate::controls::moving::let_go(vec![old], cx);
            }
        }
        self.studio.on_stage.clear();
        self.end_feeds(cx);
        // Nothing on screen costs OBS now, so it isn't watched either.
        send(json!({"request":"StreamerzStudioFrame","id":format!("{}:studio-frame:ended",self.route),"ended":true}));
        // The core keeps the layers' pages (paused, as nothing asks): back on the stage, each
        // shows its last picture at once and keeps what it showed.
        self.studio.layer_epoch += 1;
        self.studio.layer_pending.clear();
        // A still is asked for again: its picture just went.
        self.studio.layer_off.clear();
        self.studio.layers_on_stage.clear();
    }

    /// Forgets the decoded picture files (another connection, or the page left).
    fn drop_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, (_, picture)) in self.studio.files.drain() {
            if let Some(old) = picture.update(cx, |p, _| p.image.take()) {
                let _ = window.drop_image(old);
            }
        }
        self.studio.file_failed.clear();
    }

    /// Decodes a layer's picture file at the size it is drawn, off the window's thread. A file
    /// decoded smaller than it is now drawn is decoded again.
    fn load_file(&mut self, path: &str, edge: u32, cx: &mut Context<Self>) {
        if self.studio.file_busy.contains(path) || self.studio.file_failed.contains(path) {
            return;
        }
        if self
            .studio
            .files
            .get(path)
            .is_some_and(|(done, _)| edge <= done + done / 4)
        {
            return;
        }
        self.studio.file_busy.insert(path.to_owned());
        let file = path.to_owned();
        cx.spawn(async move |this, cx| {
            let read = file.clone();
            let decoded = cx
                .background_executor()
                .spawn(async move {
                    let meta = std::fs::metadata(&read).ok()?;
                    if meta.len() > FILE_MOST {
                        return None;
                    }
                    crate::controls::picture::decode_stage(&std::fs::read(&read).ok()?, edge, FILE_BUDGET)
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.studio.file_busy.remove(&file);
                let Some(image) = decoded else {
                    p.studio.file_failed.insert(file);
                    cx.notify();
                    return;
                };
                let image = Arc::new(image);
                match p.studio.files.get_mut(&file) {
                    Some((done, picture)) => {
                        *done = edge;
                        let old = picture.update(cx, |pic, cx| {
                            cx.notify();
                            pic.image.replace(image)
                        });
                        if let Some(old) = old {
                            cx.drop_image(old, None);
                        }
                    }
                    None => {
                        let picture = stage_picture(image, file.clone(), cx);
                        p.studio.files.insert(file, (edge, picture));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks for the next picture of one layer the drawn view can't draw itself (the core keeps the pace).
    fn request_layer(&mut self, key: &str, edge: u64) {
        if self.studio.layer_pending.contains(key) || self.studio.layer_off.contains(key) {
            return;
        }
        let Some((cid, source)) = key.split_once('\u{1f}') else {
            return;
        };
        let st = &self.model["studio"];
        let c = find(&st["canvases"], cid);
        if c["canSample"] != true || !c["inspectedId"].is_string() {
            return;
        }
        let sig = format!("{}/{}", st["generation"], text(&c["inspectedId"]));
        if self.studio.layer_failed.get(key) == Some(&sig) {
            return;
        }
        self.studio.layer_pending.insert(key.to_owned());
        send(
            json!({"request":"StreamerzStudioFrame","id":format!("{}:studio-frame:lay-{}-{key}",self.route,self.studio.layer_epoch),
            "connectionId":st["connectionId"],"generation":st["generation"],"canvasId":cid,
            "sceneId":c["inspectedId"],"source":source,"maxEdge":edge,
            "have":self.studio.layer_pics.contains_key(key)}),
        );
    }

    fn take_layer(&mut self, key: &str, v: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.studio.layer_pending.remove(key);
        let edge = self
            .studio
            .layers_on_stage
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, e)| *e);
        if crate::error::StreamerzError::from_response(&v).is_some() {
            let st = &self.model["studio"];
            let cid = key.split('\u{1f}').next().unwrap_or_default();
            let c = find(&st["canvases"], cid);
            self.studio.layer_failed.insert(
                key.to_owned(),
                format!("{}/{}", st["generation"], text(&c["inspectedId"])),
            );
            cx.notify();
            return;
        }
        if v["off"] == true {
            self.studio.layer_off.insert(key.to_owned());
            if let Some(old) = self.studio.layer_pics.remove(key) {
                if let Some(image) = old.update(cx, |p, _| p.image.take()) {
                    let _ = window.drop_image(image);
                }
            }
            cx.notify();
            return;
        }
        if v["skipped"] == true {
            if edge.is_some() && self.studio.frame_skips < 20 {
                self.studio.frame_skips += 1;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(250)).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
            return;
        }
        let Some(edge) = edge else { return };
        self.studio.frame_skips = 0;
        if v["still"] == true {
            self.studio.layer_off.insert(key.to_owned());
        }
        let Some(image) = frame_image(&v, cx) else { return };
        match self.studio.layer_pics.get(key) {
            Some(picture) => {
                let old = picture.update(cx, |p, cx| {
                    cx.notify();
                    p.image.replace(image)
                });
                if let Some(old) = old {
                    let _ = window.drop_image(old);
                }
            }
            None => {
                let picture = stage_picture(image, key.to_owned(), cx);
                self.studio.layer_pics.insert(key.to_owned(), picture);
                cx.notify();
            }
        }
        self.request_layer(key, edge);
    }

    pub(super) fn studio_frame(&mut self, ticket: &str, v: Value, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cid) = ticket.strip_prefix("pic-") {
            self.take_picture(cid, v, cx);
        } else if ticket == "properties" {
            if v["properties"].is_object() && !window.has_active_dialog(cx) {
                self.studio_press(v["properties"].clone(), window, cx);
            } else if !v["properties"].is_object() {
                window.push_notification(Notification::error(tr("studio.failed")), cx);
            }
        } else if ticket == "ask" {
            if let Some(err) = crate::error::StreamerzError::from_response(&v) {
                // Opting out of the assistant is normal. Keep the mixer visible.
                window.push_notification(err.description, cx);
            }
        } else if let Some(action) = ticket.strip_prefix("stinger-") {
            self.stinger_answer(action, &v, window, cx);
        } else if ticket == "motion" {
            self.studio.moving = false;
        } else if ticket == "nudge" {
            self.studio.nudging = false;
            if let Some(err) = crate::error::StreamerzError::from_response(&v) {
                self.studio.nudge = (0, 0);
                crate::controls::notice::raise(&err, window, cx);
            } else {
                self.send_nudge();
            }
        } else if let Some(key) = ticket.strip_prefix("lay-") {
            if let Some((epoch, name)) = key.split_once('-') {
                if epoch.parse() == Ok(self.studio.layer_epoch) {
                    self.take_layer(name, v, window, cx);
                }
            }
        } else if let Some(rest) = ticket.strip_prefix("src-") {
            if rest.split('-').next() != Some(self.studio.source_epoch.to_string().as_str()) {
                return;
            }
            if !self.studio.previews.is_object() {
                self.studio.previews = json!({});
            }
            for (id, preview) in v["previews"].as_object().into_iter().flatten() {
                self.studio.previews[id] = preview.clone();
            }
            let mut sources = (*self.studio.sources).clone();
            if !sources.is_object() {
                sources = json!({});
            }
            for (id, drawn) in v["sources"].as_object().into_iter().flatten() {
                sources[id] = drawn.clone();
            }
            self.studio.sources = Rc::new(sources);
            cx.notify();
        } else if self.studio.meter_ticket.as_deref() == Some(ticket) {
            if self.follow_levels(&v["memory"], cx) {
                return;
            }
            // Asked for in memory and not there: from here on OBS sends them.
            if let Some(asked) = self.studio.levels_for.take() {
                self.studio.levels_sent = Some(asked);
            }
            self.studio.meter_ticket = None;
            if v["memory"].is_object() {
                self.request_meters(true);
                return;
            }
            let Some(levels) = v["levels"].as_str() else { return };
            let mut moved = false;
            for (input, bytes) in list(&self.model["studio"]["mixer"])
                .iter()
                .zip(levels.as_bytes().as_chunks::<8>().0)
            {
                let Some(fader) = self.studio.faders.get(text(&input["id"])) else {
                    continue;
                };
                let Ok(raw) = u32::from_str_radix(std::str::from_utf8(bytes).unwrap_or_default(), 16) else {
                    continue;
                };
                let next = raw.to_be_bytes();
                if next != fader.meter.read(cx).0 {
                    fader.meter.update(cx, |v, _| v.0 = next);
                    moved = true;
                }
            }
            // The next picture is near: one redraw shows both.
            self.studio.levels_moved |= moved && self.studio.feeding;
            if moved && !self.studio.feeding && self.show_levels(cx) {
                crate::controls::moving::present_again(cx);
            }
            self.request_meters(true);
        }
    }

    fn mixer(&mut self, st: &Value, width: f32, cx: &mut Context<Self>) -> Div {
        let inputs = list(&st["mixer"]);
        let over = self.studio.layers.as_ref().map(|l| l[1].clone());
        let mut out = stack_col()
            .w(px(width))
            .gap(px(SPACE_XS))
            .child(heading(tr("studio.audio"), cx));
        if inputs.is_empty() {
            return out.child(notice::note(tr("studio.no_mixer"), cx));
        }
        let count = (((width + SPACE_SM) / 164.).floor() as usize).clamp(1, inputs.len());
        let w = ((width + SPACE_SM) / count as f32 - SPACE_SM).floor().min(300.);
        let mut strips = div()
            .id("mixer-strips")
            .flex()
            .w_full()
            .gap(px(SPACE_SM))
            .pb(px(SPACE_SM));
        for (i, input) in inputs.iter().enumerate() {
            let id = text(&input["id"]);
            let fader = self.studio.faders.entry(id.into()).or_insert_with(|| {
                let db = input["volumeDb"].as_f64().unwrap_or_default() as f32;
                let slider = cx.new(|_| SliderState::new().min(-100.).max(26.).step(0.1).default_value(db));
                let key = id.to_owned();
                let listener = cx.subscribe(&slider, move |page, _, event: &SliderEvent, cx| {
                    let Some(f) = page.studio.faders.get_mut(&key) else {
                        return;
                    };
                    let (v, done) = match event {
                        SliderEvent::Change(v) => (v, false),
                        SliderEvent::Release(v) => (v, true),
                    };
                    if done || f.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(50)) {
                        f.last = (!done).then(Instant::now);
                        page.studio_send("mixer.volume", &key, json!({"volumeDb":v.end(),"intermediate":!done}));
                    }
                    cx.notify();
                });
                Fader {
                    slider,
                    meter: live::meter(cx),
                    last: None,
                    _listener: listener,
                }
            });
            let db = fader.slider.read(cx).value().end();
            let mut mute = bind(&input["actions"][0], id, json!({"muted":input["muted"]!=true}));
            mute["primary"] = (input["muted"] == true).into();
            let options: Vec<_> = list(&input["actions"][2]["options"])
                .iter()
                .map(|opt| {
                    let mut a = command(
                        "mixer.monitor",
                        text(&opt["label"]),
                        "headphones",
                        id,
                        json!({"monitor":opt["id"]}),
                    );
                    if opt["id"] == input["monitor"] {
                        a["icon"] = "circle-check".into();
                    }
                    a
                })
                .collect();
            let filters: Vec<_> = list(&input["filters"])
                .iter()
                .map(|f| {
                    bind(
                        &f["actions"][0],
                        text(&f["id"]),
                        json!({"sourceId":input["inputId"],"enabled":f["enabled"]!=true}),
                    )
                })
                .collect();
            let strip = stack_col()
                .id(("channel", i))
                .flex_shrink_0()
                .w(px(w))
                .p(px(SPACE_SM))
                .gap(px(SPACE_XS))
                .rounded(px(SPACE_SM))
                .border_1()
                .border_color(theme::row_border(cx))
                .bg(theme::row_surface(cx))
                .child(
                    row()
                        .flex_nowrap()
                        .child(
                            div()
                                .id(("audio-name", i))
                                .flex_1()
                                .truncate()
                                .font_weight(FontWeight::BOLD)
                                .child(text(&input["name"]).to_owned())
                                .tooltip(crate::controls::tip::tip(text(&input["name"]).to_owned(), true)),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(FONT_CAPTION))
                                .text_color(theme::quiet(cx))
                                .child(trf(
                                    "studio.db",
                                    &[("value", &streamerz_common::fmt::shown_decimal(f64::from(db), 1))],
                                )),
                        ),
                )
                .child(
                    div().relative().w_full().h(px(14.)).flex_shrink_0().children(
                        over.as_ref()
                            .map(|l| l.read(cx).place(live::Show::Meter(fader.meter.clone()))),
                    ),
                )
                .child(
                    div()
                        .h(px(CONTROL_HEIGHT))
                        .flex()
                        .items_center()
                        .child(Slider::new(&fader.slider)),
                )
                .child(
                    row()
                        .gap(px(SPACE_XS))
                        .flex_nowrap()
                        .child(button(mute.clone(), true, cx))
                        .child(menu_button(
                            ("monitor", i),
                            "studio.monitor",
                            "headphones",
                            options.clone(),
                            cx,
                        ))
                        .child(menu_button(
                            ("filters", i),
                            "studio.filters",
                            "filter",
                            filters.clone(),
                            cx,
                        )),
                )
                .child(
                    div()
                        .truncate()
                        .line_height(px(LINE_CAPTION))
                        .text_size(px(FONT_CAPTION))
                        .text_color(theme::quiet(cx))
                        .child(
                            text(&find(&input["actions"][2]["options"], text(&input["monitor"]))["label"]).to_owned(),
                        ),
                );
            let commands: Vec<_> = std::iter::once(mute).chain(options).chain(filters).collect();
            strips = strips.child(self.section_menu(strip, id, &json!({"buttons":commands}), cx));
        }
        out = out.child(strips.overflow_x_scrollbar());
        out
    }

    fn right_pane(&mut self, model: &Value, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let st = &model["studio"];
        let mut pane = stack_col().w(px(width)).flex_shrink_0().child(options(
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
                    json!({"id":"chat","go":"Chat","icon":"message-circle","label":tr("studio.open_chat")}),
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
                let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
                for d in list(&st["destinations"]).iter().filter(|d| d["limitation"].is_object()) {
                    let msg = text(&d["limitation"]).trim().to_owned();
                    if msg.is_empty() {
                        continue;
                    }
                    let name = text(&d["name"]).to_owned();
                    if let Some((_, names)) = grouped.iter_mut().find(|(m, _)| *m == msg) {
                        if !names.contains(&name) {
                            names.push(name);
                        }
                    } else {
                        grouped.push((msg, vec![name]));
                    }
                }
                for (msg, names) in grouped {
                    let line = if names.is_empty() {
                        msg
                    } else {
                        format!("{}: {msg}", names.join(", "))
                    };
                    pane = pane.child(notice::note(&line, cx));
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

fn fitted(size: &Value, width: f32, height: f32) -> (f32, f32, f32) {
    let w = size["width"].as_f64().unwrap_or_default() as f32;
    let h = size["height"].as_f64().unwrap_or_default() as f32;
    if w <= 0. || h <= 0. {
        return (width, height, 0.);
    }
    let scale = (width / w).min(height / h);
    (w * scale, h * scale, scale)
}

// Share space by the actual aspect ratios so both pictures get the same height.
fn split_width(main: &Value, other: &Value, width: f32) -> f32 {
    let ratio = |s: &Value| num(&s["width"]) / num(&s["height"]);
    let (a, b) = (ratio(main), ratio(other));
    if a > 0. && b > 0. && (a + b).is_finite() {
        (width * a / (a + b)).round()
    } else {
        (width * 0.75).round()
    }
}

type Rect = (f32, f32, f32, f32);
const HANDLES: [(i8, i8); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

struct Gesture {
    start: Point<Pixels>,
    scale: f32,
    layer: String,
    canvas: String,
    scene: String,
    handle: (i8, i8),
    crop: bool,
    initial: Rect,
    current: Rect,
    transform: Value,
    frame: Value,
    bounded: bool,
    targets: [Vec<f32>; 2],
    guides: [Option<f32>; 2],
    last: Option<Instant>,
}

fn num(v: &Value) -> f32 {
    v.as_f64().unwrap_or_default() as f32
}

fn snap(points: &[f32], targets: &[f32], threshold: f32) -> (f32, Option<f32>) {
    let mut best = (threshold, None);
    for p in points {
        for &target in targets {
            if (target - p).abs() < best.0.abs() {
                best = (target - p, Some(target));
            }
        }
    }
    if best.1.is_some() {
        best
    } else {
        (0., None)
    }
}

impl Gesture {
    fn update(&mut self, pos: Point<Pixels>, magnetic: bool) {
        let (x, y, w, h) = self.initial;
        let (dx, dy) = (
            f32::from(pos.x - self.start.x) / self.scale,
            f32::from(pos.y - self.start.y) / self.scale,
        );
        let mut rect = [x, y, w, h];
        for (axis, (a, length, d, handle)) in [(x, w, dx, self.handle.0), (y, h, dy, self.handle.1)]
            .into_iter()
            .enumerate()
        {
            let moving = self.handle == (0, 0);
            if !moving && handle == 0 {
                continue;
            }
            let points = [a + d, a + length + d, a + length * 0.5 + d];
            let edge = usize::from(handle > 0);
            let (adjust, guide) = if magnetic && !self.crop {
                snap(
                    if moving { &points } else { &points[edge..=edge] },
                    &self.targets[axis],
                    6. / self.scale,
                )
            } else {
                (0., None)
            };
            self.guides[axis] = guide;
            let mut delta = (d + adjust).round();
            if !moving {
                if self.crop {
                    let (key, s) = self.crop_key(axis);
                    let limit = num(&self.transform[key]);
                    let side = f32::from(handle);
                    let pixels = (-delta * side / s).round().clamp(-limit, (length / s - 1.).max(0.));
                    delta = -side * pixels * s;
                }
                let next = (length + delta * f32::from(handle)).max(1.);
                rect[axis + 2] = next;
                if handle < 0 {
                    rect[axis] = a + length - next;
                }
            } else {
                rect[axis] = a + delta;
            }
        }
        self.current = (rect[0], rect[1], rect[2], rect[3]);
    }

    fn crop_key(&self, axis: usize) -> (&'static str, f32) {
        let (side, scale, low, high) = if axis == 0 {
            (self.handle.0, "scaleX", "cropLeft", "cropRight")
        } else {
            (self.handle.1, "scaleY", "cropTop", "cropBottom")
        };
        let s = num(&self.transform[scale]);
        (if (side < 0) != (s < 0.) { low } else { high }, s.abs().max(0.001))
    }

    fn patch(&self) -> Value {
        let (x, y, w, h) = self.initial;
        let (nx, ny, nw, nh) = self.current;
        let mut patch = json!({});
        for (axis, (pos, scale, bounds, origin, a, b, len, next)) in [
            ("positionX", "scaleX", "boundsWidth", "originX", x, nx, w, nw),
            ("positionY", "scaleY", "boundsHeight", "originY", y, ny, h, nh),
        ]
        .into_iter()
        .enumerate()
        {
            let ratio = next / len;
            patch[pos] = (num(&self.transform[pos]) + b - a + num(&self.frame[origin]) * (ratio - 1.)).into();
            if [self.handle.0, self.handle.1][axis] == 0 {
                continue;
            }
            if self.crop {
                let (key, s) = self.crop_key(axis);
                patch[key] = ((num(&self.transform[key]) + (len - next) / s).round().max(0.) as u32).into();
            } else if self.bounded {
                patch[bounds] = next.into();
            } else {
                patch[scale] = (num(&self.transform[scale]) * ratio).into();
            }
        }
        json!({"op":"patch","patch":patch,"canvasId":self.canvas,"sceneId":self.scene})
    }
}

fn place_schematic_labels(boxes: &[(f32, f32, f32, f32, &str)], stage_w: f32, stage_h: f32) -> Vec<(f32, f32, f32)> {
    // Reserve the actual clipping width. Prefer spots clear of foreground boxes
    // so a background label never crosses a smaller overlay or its center icon;
    // if none fit, fall back to avoiding only foreground label pills.
    let mut slots = vec![(0., 0., 0.); boxes.len()];
    for (i, &(x, y, w, h, name)) in boxes.iter().enumerate().rev() {
        let left = x.max(0.) + 4.;
        let width = ((x + w).min(stage_w) - left - 4.).min(name.chars().count() as f32 * 7. + 44.);
        if width < 32. {
            continue;
        }
        let max_y = (y + h).min(stage_h);
        let clear_of_pills = |top: f32| {
            slots[i + 1..].iter().all(|&(a, b, c)| {
                c == 0. || a + c + 4. <= left || a >= left + width + 4. || b + 24. <= top || b >= top + 24.
            })
        };
        let mut placed = None;
        let mut top = y.max(0.) + 4.;
        while top + 20. <= max_y {
            let blocker = boxes[i + 1..].iter().find(|&&(bx, by, bw, bh, _)| {
                bx + bw + 4. > left && bx < left + width + 4. && by + bh + 4. > top && by < top + 24.
            });
            if let Some(&(_, by, _, bh, _)) = blocker {
                top = (top + 24.).max(by + bh + 6.);
                continue;
            }
            if clear_of_pills(top) {
                placed = Some((left, top, width));
                break;
            }
            top += 24.;
        }
        if placed.is_none() {
            let mut top = y.max(0.) + 4.;
            while top + 20. <= max_y {
                if clear_of_pills(top) {
                    placed = Some((left, top, width));
                    break;
                }
                top += 24.;
            }
        }
        if let Some(slot) = placed {
            slots[i] = slot;
        }
    }
    slots
}

fn stage_box(rect: Rect) -> Div {
    div()
        .absolute()
        .left(px(rect.0))
        .top(px(rect.1))
        .w(px(rect.2))
        .h(px(rect.3))
}

fn layer_label(item: &Value, previews: &Value, live: bool) -> String {
    let name = text(&item["name"]);
    let size = &item["sourceSize"];
    let mut label = match text(&item["category"]) {
        "text" => {
            let preview = text(&previews[text(&item["sourceId"])]);
            if !preview.is_empty() {
                return preview.to_owned();
            }
            name.to_owned()
        }
        "overlay" => format!(
            "{}  {}  {}",
            text(&item["overlay"]["name"]),
            text(&item["overlay"]["file"]),
            tr(if live { "studio.program" } else { "studio.preview" })
        ),
        _ => name.to_owned(),
    };
    if size.is_object() {
        label = trf(
            "studio.size",
            &[
                ("name", &label),
                ("width", &size["width"].to_string()),
                ("height", &size["height"].to_string()),
            ],
        );
    }
    label
}

/// A layer drawn from the layout alone, until OBS's picture of the canvas arrives (or when it can't).
fn card(item: &Value, rect: Rect, cx: &App) -> Div {
    let mut panel = stage_box(rect).overflow_hidden();
    let accent = theme::link_color(cx);
    let masked = list(&item["badges"]).iter().any(|b| b == "masked");
    if masked {
        panel = panel.rounded(px(rect.2.min(rect.3) * 0.22));
    }
    match text(&item["category"]) {
        "color" => {
            if let Ok(color) = u32::from_str_radix(text(&item["color"]).trim_start_matches('#'), 16) {
                panel = panel.bg(rgba(color));
            }
        }
        "overlay" => panel = panel.bg(accent.opacity(0.14)).border_1().border_color(accent),
        "text" => panel = panel.bg(cx.theme().foreground.opacity(0.08)),
        _ => {
            panel = panel
                .bg(theme::row_surface(cx).opacity(0.55))
                .border_1()
                .border_color(accent.opacity(0.5))
                .when(rect.2 > 50. && rect.3 > 60., |d| {
                    d.flex().justify_center().items_center().child(
                        Icon::empty()
                            .path(format!("icons/{}.svg", text(&item["icon"])))
                            .size(px((rect.3 * 0.18).clamp(20., 56.)))
                            .text_color(accent.opacity(0.48)),
                    )
                });
        }
    }
    panel
}

/// How the drawn view shows a layer: `card` (its layout drawing), `text`, `file` (with its path) or
/// `live` (OBS's picture of it). A text or picture whose settings aren't read yet waits as a card.
fn drawn_kind<'a>(item: &Value, sources: &'a Value) -> (&'static str, &'a str) {
    let rotated = (num(&item["geometry"]["frame"]["rotation"]) % 360.).abs() > 0.01;
    if rotated || !item["geometry"].is_object() {
        return ("card", "");
    }
    let drawn = &sources[text(&item["sourceId"])];
    if item["placeholder"] == true {
        return if drawn["kind"] == "placeholder" {
            ("file", text(&drawn["path"]))
        } else {
            ("card", "")
        };
    }
    match text(&item["category"]) {
        "color" | "audio" => ("card", ""),
        "text" | "image" | "media" if drawn.is_null() => ("card", ""),
        "text" if drawn["text"].is_string() => ("text", ""),
        "image" | "media" if drawn["kind"] == "file" => ("file", text(&drawn["path"])),
        _ => ("live", ""),
    }
}

/// What the drawn view needs for a canvas: picture files by path and layers' own pictures by key, each
/// with the longest side it is drawn at.
type Needs = (Vec<(String, u32)>, Vec<(String, u64)>);

/// The key of a layer's own picture: its canvas and source name.
fn layer_key(cid: &str, item: &Value) -> String {
    format!("{cid}\u{1f}{}", text(&item["name"]))
}

/// Where a layer's source goes inside its box on the stage, `rect` (in screen pixels): the part its
/// crop keeps fills the content box (bounds can fit it inside a bigger one), the rest is cut off.
/// Returns the box, the source's full size on screen and screen pixels per source pixel.
fn placement(item: &Value, rect: Rect) -> Option<(Rect, Rect, f32)> {
    let g = &item["geometry"];
    let f = &g["frame"];
    let (fw, fh) = (num(&f["width"]), num(&f["height"]));
    if fw <= 0. || fh <= 0. {
        return None;
    }
    let (kx, ky) = (rect.2 / fw, rect.3 / fh);
    let ct = &g["content"];
    let content = (
        num(&ct["x"]) * kx,
        num(&ct["y"]) * ky,
        num(&ct["width"]) * kx,
        num(&ct["height"]) * ky,
    );
    let size = &item["sourceSize"];
    let (sw, sh) = (num(&size["width"]), num(&size["height"]));
    let crop = &g["crop"];
    let (l, t, r, b) = (
        num(&crop["left"]),
        num(&crop["top"]),
        num(&crop["right"]),
        num(&crop["bottom"]),
    );
    let (vw, vh) = ((sw - l - r).max(1.), (sh - t - b).max(1.));
    let (px_x, px_y) = (content.2 / vw, content.3 / vh);
    Some((content, (-l * px_x, -t * px_y, sw * px_x, sh * px_y), px_y))
}

fn css(color: &Value) -> Option<Hsla> {
    let hex = text(color).strip_prefix('#')?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(match hex.len() {
        8 => rgba(n).into(),
        6 => rgb(n).into(),
        _ => return None,
    })
}

/// A text layer as OBS draws it: its font, size, colours and alignment, at the stage's scale.
fn text_layer(style: &Value, k: f32) -> Div {
    let mut d = div()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .font_family(SharedString::from(text(&style["face"]).to_owned()))
        .text_size(px((num(&style["size"]) * k).max(1.)))
        .line_height(relative(1.15))
        .child(text(&style["text"]).to_owned());
    if let Some(color) = css(&style["color"]) {
        d = d.text_color(color);
    }
    if let Some(bg) = css(&style["background"]) {
        d = d.bg(bg);
    }
    if style["bold"] == true {
        d = d.font_weight(FontWeight::BOLD);
    }
    if style["italic"] == true {
        d = d.italic();
    }
    d = match text(&style["align"]) {
        "center" => d.text_center(),
        "right" => d.text_right(),
        _ => d,
    };
    match text(&style["valign"]) {
        "center" => d.justify_center(),
        "bottom" => d.justify_end(),
        _ => d,
    }
}

fn scene_of(c: &Value) -> &Value {
    find(&c["scenes"], text(&c["inspectedId"]))
}

fn hit(c: &Value, point: (f32, f32), cycle: &str) -> Option<String> {
    let mut first = None;
    let mut take = cycle.is_empty();
    for item in list(&scene_of(c)["items"]) {
        if item["visible"] != true {
            continue;
        }
        let Some((x, y, w, h)) = bounds_of(item) else {
            continue;
        };
        if point.0 < x || point.0 > x + w || point.1 < y || point.1 > y + h {
            continue;
        }
        let id = text(&item["id"]);
        if take {
            return Some(id.to_owned());
        }
        if first.is_none() {
            first = Some(id.to_owned());
        }
        take = id == cycle;
    }
    first
}

impl Sections {
    fn begin_drag(
        &mut self,
        c: &Value,
        scale: f32,
        at: (f32, f32),
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scene = scene_of(c);
        let items = list(&scene["items"]);
        let mut handle = (0, 0);
        if self.studio.canvas == c["id"] {
            if let Some(item) =
                layer(items, &self.studio.selected).filter(|i| i["locked"] != true && i["visible"] == true)
            {
                if let Some((x, y, w, h)) = bounds_of(item) {
                    for (a, b) in HANDLES {
                        if (at.0 - x - (a + 1) as f32 * w * 0.5).abs() * scale <= 7.
                            && (at.1 - y - (b + 1) as f32 * h * 0.5).abs() * scale <= 7.
                        {
                            handle = (a, b);
                            break;
                        }
                    }
                }
            }
        }
        if handle == (0, 0) {
            self.studio.selected = hit(
                c,
                at,
                if ev.modifiers.control || ev.click_count > 1 {
                    &self.studio.selected
                } else {
                    ""
                },
            )
            .unwrap_or_default();
        }
        self.studio.canvas = text(&c["id"]).to_owned();
        if let Some(focus) = &self.studio.focus {
            focus.focus(window, cx);
        }
        self.studio.drag = None;
        cx.notify();
        let Some(item) = layer(items, &self.studio.selected).filter(|i| i["locked"] != true) else {
            return;
        };
        let Some(initial) = bounds_of(item).filter(|r| r.2 > 0. && r.3 > 0.) else {
            return;
        };
        let (w, h) = (num(&c["size"]["width"]), num(&c["size"]["height"]));
        let mut targets = [vec![0., w / 2., w], vec![0., h / 2., h]];
        for other in items.iter().filter(|i| i["visible"] == true && i["id"] != item["id"]) {
            if let Some((x, y, w, h)) = bounds_of(other) {
                targets[0].extend([x, x + w]);
                targets[1].extend([y, y + h]);
            }
        }
        self.studio.drag = Some(Gesture {
            start: ev.position,
            layer: self.studio.selected.clone(),
            canvas: self.studio.canvas.clone(),
            scene: text(&c["inspectedId"]).into(),
            scale,
            handle,
            crop: handle != (0, 0) && ev.modifiers.alt,
            initial,
            current: initial,
            transform: item["transform"].clone(),
            frame: item["geometry"]["frame"].clone(),
            bounded: item["bounded"] == true,
            targets,
            guides: [None, None],
            last: None,
        });
    }

    fn drag_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(g) = &mut self.studio.drag else { return };
        g.update(ev.position, !self.studio.snap_off && !ev.modifiers.shift);
        if g.current != g.initial && g.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(50)) {
            g.last = Some(Instant::now());
            let mut patch = g.patch();
            patch["intermediate"] = true.into();
            let id = g.layer.clone();
            self.studio_send("layer.transform", &id, patch);
        }
        cx.notify();
    }

    fn finish_drag(&mut self, cancel: bool, cx: &mut Context<Self>) {
        if let Some(mut g) = self.studio.drag.take() {
            if cancel {
                g.current = g.initial;
            }
            if g.last.is_some() || g.current != g.initial {
                let mut patch = g.patch();
                patch["intermediate"] = false.into();
                self.studio_send("layer.transform", &g.layer, patch);
            }
            cx.notify();
        }
    }

    /// One layer of the drawn view: a text or picture file drawn here, OBS's picture of a layer
    /// Streamerz can't draw, else its layout drawing.
    fn drawn_layer(&self, cid: &str, item: &Value, rect: Rect, cx: &App) -> AnyElement {
        let (kind, path) = drawn_kind(item, &self.studio.sources);
        let body = match kind {
            "text" => placement(item, rect).map(|p| {
                (
                    p,
                    text_layer(&self.studio.sources[text(&item["sourceId"])], p.2).into_any_element(),
                )
            }),
            "file" if !self.studio.file_failed.contains(path) => self
                .studio
                .files
                .get(path)
                .and_then(|(_, pic)| Some((placement(item, rect)?, pic.clone().into_any_element()))),
            "live" | "file" => self
                .studio
                .layer_pics
                .get(&layer_key(cid, item))
                .and_then(|pic| Some((placement(item, rect)?, pic.clone().into_any_element()))),
            _ => None,
        };
        let Some(((content, full, _), body)) = body else {
            return card(item, rect, cx).into_any_element();
        };
        // Text fills the box the crop keeps; a picture is the whole source, cut by the crop.
        let inner = if kind == "text" {
            div().absolute().size_full().child(body)
        } else {
            stage_box(full).child(body)
        };
        stage_box(rect)
            .when(item["geometry"]["frame"]["cropToBounds"] == true, |d| {
                d.overflow_hidden()
            })
            .child(stage_box(content).overflow_hidden().child(inner))
            .into_any_element()
    }

    /// What the drawn view needs for one canvas on screen: picture files and layers' own pictures,
    /// each with the longest side (in device pixels) it is drawn at.
    fn stage_needs(&self, c: &Value, width: f32, height: f32, density: f32) -> Needs {
        let zoom = 1.25_f32.powi(self.studio.zoom.into());
        let (w, h, scale) = fitted(&c["size"], width * zoom, height * zoom);
        let (mut files, mut layers) = (vec![], vec![]);
        if scale <= 0. {
            return (files, layers);
        }
        let cid = text(&c["id"]);
        for item in list(&scene_of(c)["items"]).iter().filter(|i| i["visible"] == true) {
            let Some(b) = bounds_of(item) else { continue };
            let rect = (b.0 * scale, b.1 * scale, b.2 * scale, b.3 * scale);
            if rect.2 <= 0.
                || rect.3 <= 0.
                || rect.0 >= w
                || rect.1 >= h
                || rect.0 + rect.2 <= 0.
                || rect.1 + rect.3 <= 0.
            {
                continue;
            }
            let Some((_, full, _)) = placement(item, rect) else {
                continue;
            };
            let side = full.2.max(full.3) * density;
            match drawn_kind(item, &self.studio.sources) {
                ("file", path) if !self.studio.file_failed.contains(path) => {
                    let edge = ((side / 128.).ceil() * 128.).clamp(128., 1920.) as u32;
                    match files.iter_mut().find(|(p, _): &&mut (String, u32)| p == path) {
                        Some((_, e)) => *e = (*e).max(edge),
                        None => files.push((path.to_owned(), edge)),
                    }
                }
                ("live" | "file", _) => {
                    let edge = ((side / 64.).ceil() * 64.).clamp(64., 960.) as u64;
                    let key = layer_key(cid, item);
                    match layers.iter_mut().find(|(k, _): &&mut (String, u64)| *k == key) {
                        Some((_, e)) => *e = (*e).max(edge),
                        None => layers.push((key, edge)),
                    }
                }
                _ => {}
            }
        }
        (files, layers)
    }

    fn surface(&self, c: &Value, width: f32, height: f32, cx: &Context<Self>) -> AnyElement {
        let zoom = 1.25_f32.powi(self.studio.zoom.into());
        let (w, h, scale) = fitted(&c["size"], width * zoom, height * zoom);
        if scale <= 0. {
            return notice::note(tr("studio.no_size"), cx).into_any_element();
        }
        let id = text(&c["id"]).to_owned();
        let scene = scene_of(c);
        let origin = Rc::new(Cell::new(Point::<Pixels>::default()));
        let measured = origin.clone();
        // OBS's own picture of this scene (the raw feed), once it came: the layers are then only outlined
        // on it. The drawn view draws each layer itself; in the background only the layout is drawn.
        let raw = self.model["studio"]["preview"]["mode"] == "raw";
        let picture = self
            .studio
            .pictures
            .get(&id)
            .filter(|p| raw && p.read(cx).scene == text(&c["inspectedId"]))
            .cloned();
        let drawn = !raw && !self.studio.away;
        let live = picture.is_some() || drawn;
        let under = self.studio.layers.as_ref().map(|l| l[0].read(cx));
        let mut stage = div()
            .id(SharedString::from(format!("stage-{id}")))
            .relative()
            .overflow_hidden()
            .flex_shrink_0()
            .w(px(w))
            .h(px(h))
            .when(picture.is_none(), |d| {
                d.bg(if live { black() } else { cx.theme().background })
            })
            .child(
                canvas(move |b, _, _| measured.set(b.origin), |_, _, _, _| ())
                    .absolute()
                    .size_full(),
            )
            .children(
                under
                    .zip(picture)
                    .map(|(l, picture)| l.place(live::Show::Picture(picture))),
            );
        let mut labels = vec![];
        let mut selected = None;
        let mut hovered = None;
        let active = self.studio.canvas == id;
        for item in list(&scene["items"]).iter().rev().filter(|i| i["visible"] == true) {
            let Some(mut rect) = bounds_of(item) else { continue };
            let chosen = active && self.studio.selected == item["id"];
            if chosen {
                if let Some(g) = &self.studio.drag {
                    rect = g.current;
                }
            }
            let (x, y, iw, ih) = (rect.0 * scale, rect.1 * scale, rect.2 * scale, rect.3 * scale);
            if iw <= 0. || ih <= 0. || x >= w || y >= h || x + iw <= 0. || y + ih <= 0. {
                continue;
            }
            if drawn {
                stage = stage.child(self.drawn_layer(&id, item, (x, y, iw, ih), cx));
            } else if !live {
                stage = stage.child(card(item, (x, y, iw, ih), cx));
            }
            if chosen {
                selected = Some((item, x, y, iw, ih));
            } else if self.studio.hover == item["id"] && self.studio.drag.is_none() {
                hovered = Some((x, y, iw, ih));
            }
            // On the live picture only the hovered and selected layers are named.
            if (item["category"] != "color" || chosen) && (!live || chosen || self.studio.hover == item["id"]) {
                labels.push((
                    item,
                    x,
                    y,
                    iw,
                    ih,
                    layer_label(item, &self.studio.previews, scene["program"] == true),
                ));
            }
        }
        let specs: Vec<_> = labels
            .iter()
            .map(|(_, x, y, w, h, s)| (*x, *y, *w, *h, s.as_str()))
            .collect();
        let slots = place_schematic_labels(&specs, w, h);
        for ((item, _, _, _, _, label), (x, y, cap)) in labels.into_iter().zip(slots) {
            if cap == 0. {
                continue;
            }
            stage = stage.child(
                stage_box((x, y, cap, 20.))
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .px(px(SPACE_XS))
                    .rounded(px(4.))
                    .bg(cx.theme().background.opacity(0.94))
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .text_color(if item["category"] == "overlay" {
                        theme::link_color(cx)
                    } else {
                        theme::strong(cx)
                    })
                    .child(
                        Icon::empty()
                            .path(format!("icons/{}.svg", text(&item["icon"])))
                            .size(px(12.)),
                    )
                    .when(item["locked"] == true, |d| {
                        d.child(Icon::empty().path("icons/lock.svg").size(px(12.)))
                    })
                    .child(div().min_w_0().truncate().child(label)),
            );
        }
        if let Some(rect) = hovered {
            stage = stage.child(
                stage_box(rect)
                    .border_1()
                    .border_color(theme::link_color(cx).opacity(0.7)),
            );
        }
        if let Some((item, x, y, iw, ih)) = selected {
            let drag = self.studio.drag.as_ref();
            let accent = theme::link_color(cx);
            let green = theme::health("up", cx);
            stage = stage.child(stage_box((x, y, iw, ih)).border_2().border_color(accent));
            if item["locked"] != true {
                for (a, b) in HANDLES {
                    let px_x = x + (a + 1) as f32 * iw * 0.5;
                    let px_y = y + (b + 1) as f32 * ih * 0.5;
                    let cropping = drag.is_some_and(|g| g.crop && g.handle == (a, b));
                    if cropping {
                        if a != 0 {
                            stage = stage.child(stage_box((px_x - 1., y, 3., ih)).bg(green));
                        }
                        if b != 0 {
                            stage = stage.child(stage_box((x, px_y - 1., iw, 3.)).bg(green));
                        }
                    }
                    stage = stage.child(
                        stage_box((
                            (px_x - 4.).clamp(0., (w - 8.).max(0.)),
                            (px_y - 4.).clamp(0., (h - 8.).max(0.)),
                            8.,
                            8.,
                        ))
                        .bg(if cropping { green } else { accent })
                        .border_1()
                        .border_color(cx.theme().background)
                        .cursor_pointer(),
                    );
                }
            }
            if let Some(g) = drag {
                if let Some(x) = g.guides[0] {
                    stage = stage.child(stage_box(((x * scale).min(w - 1.), 0., 1., h)).bg(accent));
                }
                if let Some(y) = g.guides[1] {
                    stage = stage.child(stage_box((0., (y * scale).min(h - 1.), w, 1.)).bg(accent));
                }
            }
        }
        let at = move |pos: Point<Pixels>| {
            (
                f32::from(pos.x - origin.get().x) / scale,
                f32::from(pos.y - origin.get().y) / scale,
            )
        };
        let down_at = at.clone();
        let hover_at = at.clone();
        let hover_canvas = id.clone();
        let cid = id.clone();
        let owner = cx.entity().downgrade();
        let menu_model = self.model.clone();
        let menu_sources = self.studio.sources.clone();
        let stage = stage
            .on_mouse_move(cx.listener(move |p, ev: &MouseMoveEvent, _, cx| {
                if p.studio.drag.is_some() {
                    return;
                }
                let c = find(&p.model["studio"]["canvases"], &hover_canvas);
                let over = hit(c, hover_at(ev.position), "").unwrap_or_default();
                if over != p.studio.hover {
                    p.studio.hover = over;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|p, over: &bool, _, cx| {
                if !*over && !p.studio.hover.is_empty() {
                    p.studio.hover.clear();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |p, ev: &MouseDownEvent, win, cx| {
                    let model = p.model.clone();
                    p.begin_drag(
                        find(&model["studio"]["canvases"], &cid),
                        scale,
                        down_at(ev.position),
                        ev,
                        win,
                        cx,
                    );
                }),
            )
            .context_menu(move |menu, win, mcx| {
                let st = &menu_model["studio"];
                let c = find(&st["canvases"], &id);
                let Some(layer_id) = hit(c, at(win.mouse_position()), "") else {
                    return menu;
                };
                let Some(item) = layer(list(&scene_of(c)["items"]), &layer_id) else {
                    return menu;
                };
                let scope = json!({"canvasId":id,"sceneId":c["inspectedId"],"revision":st["revision"]});
                let mut commands = layer_commands(item, &scope);
                if let Some(rate) = layer_rate(item, &st["preview"], &menu_sources) {
                    commands.push(rate);
                }
                popup(menu, &commands, &owner, win, mcx)
            });
        div()
            .id(SharedString::from(format!("viewport-{}", text(&c["id"]))))
            .w(px(width))
            .h(px(height))
            .flex()
            .when(w <= width, |d| d.justify_center())
            .when(h <= height, |d| d.items_center())
            .child(stage)
            .overflow_scrollbar()
            .into_any_element()
    }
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
        let cancel_cmd = bind(&d["actions"][2], id, scope.clone());
        let mut body_col = stack_col().gap(px(SPACE_MD));
        let mut right_actions = row().gap(px(SPACE_SM));
        if step == 1 {
            let target = find(&st["canvases"], text(&d["canvasId"]));
            let inputs_with_size: Value = list(&st["inputs"])
                .iter()
                .filter(|inp| inp["canClone"] == true)
                .map(|inp| {
                    let mut copy = inp.clone();
                    if inp["size"].is_object() {
                        copy["name"] = trf(
                            "studio.size",
                            &[
                                ("name", text(&inp["name"])),
                                ("width", &inp["size"]["width"].to_string()),
                                ("height", &inp["size"]["height"].to_string()),
                            ],
                        )
                        .into();
                    }
                    copy
                })
                .collect();
            let chosen_input = find(&st["inputs"], text(&d["sourceId"]));
            let chosen_scene = find(&target["scenes"], text(&d["sceneId"]));
            let target_is_live = chosen_scene["program"] == true;
            body_col = body_col
                .child(notice::note(tr("cutout.source"), cx))
                .child(choose_draft(d, &inputs_with_size, "sourceId", &d["sourceId"], cx));
            if chosen_input["size"].is_object() {
                body_col = body_col.child(notice::note(
                    &trf(
                        "studio.size",
                        &[
                            ("name", text(&chosen_input["name"])),
                            ("width", &chosen_input["size"]["width"].to_string()),
                            ("height", &chosen_input["size"]["height"].to_string()),
                        ],
                    ),
                    cx,
                ));
            }
            body_col = body_col
                .child(notice::note(tr("cutout.target_canvas"), cx))
                .child(choose_draft(d, &st["canvases"], "canvasId", &d["canvasId"], cx))
                .child(notice::note(tr("cutout.target_scene"), cx))
                .child(choose_draft(d, &target["scenes"], "sceneId", &d["sceneId"], cx))
                .child(notice::info(tr("cutout.safe_note"), cx));
            if target_is_live {
                body_col = body_col.child(notice::warn("cutout-live-warn", tr("studio.on_program"), cx));
            }
            if !r.is_null() {
                let mut next = update_draft(d, tr("field.next"), json!({"step":2}));
                next["primary"] = true.into();
                right_actions = right_actions.child(button(next, false, cx));
            }
        } else {
            let back_btn = button(update_draft(d, tr("cutout.back"), json!({"step":step - 1})), false, cx);
            right_actions = right_actions.child(back_btn);
            let crop = step == 2;
            let (key, region, size) = if crop {
                ("cutout.region", &r["region"], &r["sourceSize"])
            } else {
                ("cutout.place", &r["placement"], &r["targetSize"])
            };
            let (w, h, k) = fitted(size, (self.fit - SPACE_LG * 4.).clamp(200., 520.), 200.);
            let n = |key: &str| region[key].as_f64().unwrap_or_default() as f32 * k;
            let rx = n("x");
            let ry = n("y");
            let rw = n("width");
            let rh = n("height");
            let shape_kind = text(&r["shape"]["kind"]);
            let radius = match shape_kind {
                "circle" | "ellipse" => rw.min(rh) / 2.,
                "rounded" => r["shape"]["radiusPx"].as_f64().unwrap_or_default() as f32 * k,
                _ => 0.,
            };
            let handle = |hx: f32, hy: f32| {
                div()
                    .absolute()
                    .left(px(hx - 3.))
                    .top(px(hy - 3.))
                    .size(px(6.))
                    .rounded(px(1.))
                    .bg(cx.theme().primary)
                    .border_1()
                    .border_color(cx.theme().background)
            };
            let grid_line_v = |x_pos: f32| {
                div()
                    .absolute()
                    .left(px(x_pos))
                    .top(px(0.))
                    .w(px(1.))
                    .h_full()
                    .bg(cx.theme().foreground.opacity(0.18))
            };
            let grid_line_h = |y_pos: f32| {
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(y_pos))
                    .w_full()
                    .h(px(1.))
                    .bg(cx.theme().foreground.opacity(0.18))
            };
            let guide = div()
                .relative()
                .overflow_hidden()
                .rounded(px(4.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .w(px(w))
                .h(px(h))
                .child(grid_line_v(w / 3.))
                .child(grid_line_v(w * 2. / 3.))
                .child(grid_line_h(h / 3.))
                .child(grid_line_h(h * 2. / 3.))
                .child(
                    div()
                        .absolute()
                        .left(px(rx))
                        .top(px(ry))
                        .w(px(rw))
                        .h(px(rh))
                        .rounded(px(radius))
                        .bg(cx.theme().primary.opacity(0.18))
                        .border_2()
                        .border_color(cx.theme().ring),
                )
                .child(handle(rx, ry))
                .child(handle(rx + rw / 2., ry))
                .child(handle(rx + rw, ry))
                .child(handle(rx, ry + rh / 2.))
                .child(handle(rx + rw, ry + rh / 2.))
                .child(handle(rx, ry + rh))
                .child(handle(rx + rw / 2., ry + rh))
                .child(handle(rx + rw, ry + rh));
            body_col = body_col.child(div().w_full().flex().justify_center().child(guide));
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
                body_col = body_col
                    .child(heading(tr("cutout.region"), cx))
                    .child(choose_draft(d, &d["regions"], "regionPreset", &r["regionPreset"], cx))
                    .child(heading(tr("cutout.shape"), cx))
                    .child(choose_draft(d, &d["shapes"], "shapeKind", &r["shape"]["kind"], cx))
                    .child(choose_draft(
                        d,
                        &json!([{"id":"auto","label":tr("cutout.auto")},{"id":"advanced","label":tr("cutout.advanced")},{"id":"builtin","label":tr("cutout.builtin")}]),
                        "backend",
                        &r["backend"],
                        cx,
                    ));
                if shape_kind == "rounded" {
                    fields.push(field("radiusPx", "cutout.radius", &r["shape"]["radiusPx"], 2));
                }
                fields.push(field("featherPx", "cutout.feather", &r["shape"]["featherPx"], 2));
                let mut next = update_draft(d, tr("field.next"), json!({"step":3}));
                next["primary"] = true.into();
                right_actions = right_actions.child(button(next, false, cx));
            } else {
                body_col = body_col.child(choose_draft(
                    d,
                    &d["placements"],
                    "placementPreset",
                    &r["placementPreset"],
                    cx,
                ));
                if d["plan"].is_object() {
                    for line in list(&d["plan"]["creates"]).iter().chain(list(&d["plan"]["warnings"])) {
                        body_col = body_col.child(notice::note(text(line), cx));
                    }
                    body_col = body_col.child(state(&d["status"], cx));
                    if d["status"]["reason"].is_object() {
                        body_col = body_col.child(notice::info(text(&d["status"]["reason"]), cx));
                    }
                    let mut apply = bind(
                        &d["actions"][0],
                        id,
                        json!({"revision":d["revision"],"planId":d["plan"]["id"]}),
                    );
                    apply["primary"] = true.into();
                    right_actions = right_actions.child(button(apply, false, cx));
                } else {
                    let mut plan = bind(&d["actions"][1], id, scope.clone());
                    plan["primary"] = true.into();
                    right_actions = right_actions.child(button(plan, false, cx));
                }
            }
            body_col = body_col.child(self.fields(key, fields, window, cx)).child(button(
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
            body_col = body_col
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
        let body_max_h = (f32::from(window.viewport_size().height) - 255.).clamp(240., 460.);
        let header_bar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(SPACE_SM))
            .px(px(SPACE_LG))
            .py(px(SPACE_SM))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                row().gap(px(SPACE_SM)).child(heading(tr("cutout.open"), cx)).child(
                    div()
                        .px(px(8.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .bg(theme::badge_bg(cx))
                        .text_size(px(FONT_CAPTION))
                        .text_color(theme::quiet(cx))
                        .child(trf("cutout.step_of", &[("step", &step.to_string())])),
                ),
            )
            .child(button(cancel_cmd.clone(), true, cx));
        let left_actions = row()
            .gap(px(SPACE_SM))
            .child(button(cancel_cmd, false, cx))
            .child(button(local("local.doctor", "doctor.title", "puzzle"), false, cx));
        let footer_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(SPACE_SM))
            .px(px(SPACE_LG))
            .py(px(SPACE_SM))
            .border_t_1()
            .border_color(cx.theme().border)
            .child(left_actions)
            .child(right_actions);
        div().w_full().flex().justify_center().py(px(SPACE_SM)).child(
            div()
                .id("cutout-wizard-dialog")
                .w_full()
                .max_w(px(760.))
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(header_bar)
                .child(
                    div()
                        .id("cutout-wizard-body")
                        .max_h(px(body_max_h))
                        .overflow_y_scroll()
                        .px(px(SPACE_LG))
                        .py(px(SPACE_MD))
                        .child(body_col),
                )
                .child(footer_bar),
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
            // What happened to each one, once it was asked to happen.
            let health = match text(&step["state"]) {
                "done" => "up",
                "failed" | "blocked" => "down",
                "unconfirmed" => "attention",
                _ if ew["phase"] == "running" => "busy",
                _ => "",
            };
            let mut line = row();
            if ew["operationId"].is_string() && !health.is_empty() {
                let (icon, tone) = health::appearance(health, cx);
                line = line.child(Icon::empty().path(format!("icons/{icon}.svg")).small().text_color(tone));
            }
            line = line.child(text(&step["label"]).to_owned());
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

    fn top_bar(&self, model: &Value, width: f32, window: &Window, cx: &Context<Self>) -> Div {
        let st = &model["studio"];
        let manager = self.studio.tab == "manager";
        let conn = find(&st["connections"], text(&st["connectionId"]));
        let (icon, tone) = health::appearance(if conn["connected"] == true { "up" } else { "off" }, cx);
        let mut bar = row().flex_nowrap().h(px(40.)).flex_shrink_0().gap(px(SPACE_XS)).child(
            row()
                .gap(px(SPACE_XS))
                .flex_nowrap()
                .text_color(tone)
                .rounded(px(12.))
                .bg(tone.opacity(0.1))
                .px(px(SPACE_SM))
                .h(px(24.))
                .child(Icon::empty().path(format!("icons/{icon}.svg")).small())
                .when(width >= 550., |d| d.child(tr("studio.obs"))),
        );
        if list(&st["connections"]).len() > 1 {
            let choices = list(&st["connections"])
                .iter()
                .map(|c| {
                    let mut b = command(
                        "studio.pick",
                        text(&c["name"]),
                        "radio",
                        "",
                        json!({"connectionId":c["id"]}),
                    );
                    b["enabled"] = c["connected"].clone();
                    b
                })
                .collect();
            bar = bar.child(menu_button(
                "studio-obs",
                "studio.instance",
                "chevrons-up-down",
                choices,
                cx,
            ));
        }
        bar = bar
            .child(options(
                &self.studio.tab,
                &[("studio", "studio.workspace"), ("manager", "studio.manager_tab")],
                300.,
                false,
                window,
                cx,
            ))
            .child(div().flex_1());
        if !manager && width >= NARROW_BAR {
            let c = find(&st["canvases"], &self.studio.canvas);
            bar = bar.child(self.canvas_picker(st, c, width, cx)).child(div().flex_1());
        }
        let mut commands = vec![];
        if !list(&st["destinations"]).is_empty() {
            commands.push(bind(&model["everywhere"]["button"], "", json!({})));
        }
        if !manager {
            let transport = &st["transport"];
            for a in list(&transport["actions"]) {
                let mut value = json!({"canvasId":"main"});
                match text(&a["id"]) {
                    "studio.record" => value["enabled"] = (transport["record"] == "stopped").into(),
                    "studio.pause" => value["enabled"] = (transport["record"] == "recording").into(),
                    "studio.replay" => value["enabled"] = (transport["replayActive"] != true).into(),
                    "studio.virtualCam" => value["enabled"] = (transport["virtualCamActive"] != true).into(),
                    "studio.mode" => value["enabled"] = (transport["studioMode"] != true).into(),
                    "studio.transition" if transport["studioMode"] != true => continue,
                    "studio.transition" => {
                        value["previewId"] = st["canvases"][0]["previewId"].clone();
                        value["transitionId"] = transport["transitionId"].clone();
                    }
                    _ => {}
                }
                let mut b = bind(a, "", value);
                b["primary"] = (b["value"]["enabled"] == false && b["enabled"] == true).into();
                commands.push(b);
            }
        }
        commands.push(command(
            "studio.ask_ai",
            tr("studio.ask"),
            "sparkles",
            &self.studio.selected,
            json!({"canvasId":self.studio.canvas}),
        ));
        // What is needed now and then has its words in a menu.
        let mut more = vec![];
        if !manager && st["transitions"].is_object() {
            more.push(local("local.transitions", "transitions.title", "film"));
        }
        if st["connectionId"].is_string() {
            more.push(local("local.performance", "studio.profile", "gauge"));
            more.push(local("local.lighter", "lighter.title", "feather"));
        }
        more.push(local("local.doctor", "doctor.title", "puzzle"));
        if width < 800. {
            commands.append(&mut more);
            bar = bar.child(menu_button("studio-tools", "studio.controls", "ellipsis", commands, cx));
        } else {
            for b in commands {
                let show = width > 1050. && text(&b["id"]) == "studio.ask_ai"
                    || (width > 1130.
                        || manager
                        || width > 1050.
                            && list(&st["connections"]).len() == 1
                            && st["transport"]["studioMode"] != true)
                        && text(&b["id"]) == "everywhere.review";
                bar = bar.child(button(b, !show, cx));
            }
            bar = bar.child(menu_button("studio-more", "studio.tools", "ellipsis", more, cx));
        }
        bar
    }

    fn canvas_picker(&self, st: &Value, c: &Value, width: f32, cx: &Context<Self>) -> Div {
        let mut tools = row().flex_nowrap().flex_shrink_0().gap(px(SPACE_XS));
        let vertical = find(&st["canvases"], text(&st["secondaryCanvasId"]));
        let pair = vertical["inspectedId"].is_string();
        if pair {
            for (canvas, key) in [
                (&st["canvases"][0], "studio.main_ratio"),
                (vertical, "studio.vertical_ratio"),
            ] {
                let label = if width < 575. {
                    if canvas["id"] == "main" {
                        tr("studio.wide_short")
                    } else {
                        tr("studio.tall_short")
                    }
                } else {
                    tr(key)
                };
                let mut b = command("local.canvas", label, "", text(&canvas["id"]), json!({}));
                b["primary"] = (self.studio.single_canvas && c["id"] == canvas["id"]).into();
                tools = tools.child(button(b, false, cx));
            }
            let mut both = local("local.dual", "studio.dual", "layout-template");
            both["primary"] = (!self.studio.single_canvas).into();
            tools = tools.child(button(both, width < 1150., cx));
        } else {
            tools = tools.child(
                div()
                    .truncate()
                    .max_w(px(width * 0.26))
                    .text_color(theme::quiet(cx))
                    .child(name_of(c)),
            );
        }
        tools
    }

    /// The bar under the stage, as OBS has it: the selected layer and what it can do on the left, the
    /// view (zoom, fit, snapping) on the right.
    fn context_bar(&self, st: &Value, c: &Value, width: f32, cx: &Context<Self>) -> Div {
        let mut bar = row()
            .flex_nowrap()
            .gap(px(SPACE_XS))
            .h(px(CONTROL_HEIGHT))
            .flex_shrink_0();
        let scene = scene_of(c);
        let scope = json!({"canvasId":c["id"],"sceneId":c["inspectedId"],"revision":st["revision"]});
        let short = width < 1380.;
        if let Some(item) = layer(list(&scene["items"]), &self.studio.selected) {
            bar = bar.child(
                row()
                    .flex_nowrap()
                    .gap(px(SPACE_XS))
                    .px(px(SPACE_XS))
                    .max_w(px((width * 0.22).max(90.)))
                    .text_color(theme::strong(cx))
                    .child(Icon::empty().path(format!("icons/{}.svg", text(&item["icon"]))).small())
                    .child(div().min_w_0().truncate().child(text(&item["name"]).to_owned())),
            );
            let commands = layer_commands(item, &scope);
            let mut more = vec![];
            let mut filters = vec![];
            for cmd in commands {
                match text(&cmd["id"]) {
                    "overlay_settings" | "overlay_controls" => bar = bar.child(button(cmd, short, cx)),
                    "local.properties" | "layer.edit" | "layer.refresh" | "layer.test_overlay" => {
                        bar = bar.child(button(cmd, short, cx))
                    }
                    "layer.media" | "cutout.begin" => bar = bar.child(button(cmd, true, cx)),
                    "local.filter" | "filter.enabled" | "filter.remove" => filters.push(cmd),
                    _ => more.push(cmd),
                }
            }
            if !filters.is_empty() {
                bar = bar.child(menu_with_label(
                    "layer-filters",
                    "studio.filters",
                    "filter",
                    filters,
                    width >= 710.,
                    cx,
                ));
            }
            if item["category"] == "overlay" {
                let quick: Vec<_> = list(&item["overlay"]["quick"])
                    .iter()
                    .map(|control| {
                        let mut v = scope.clone();
                        v["control"] = control["name"].clone();
                        v["value"] = control["checked"].as_bool().map(|b| !b).into();
                        let mut cmd = command("layer.control", text(&control["label"]), "zap", text(&item["id"]), v);
                        cmd["checked"] = control["checked"].clone();
                        cmd
                    })
                    .collect();
                if !quick.is_empty() {
                    bar = bar.child(menu_button(
                        "overlay-quick",
                        "studio.quick",
                        "sliders-horizontal",
                        quick,
                        cx,
                    ));
                }
                bar = bar.child(button(
                    json!({"id":"overlay_open","go":"Overlays","icon":"pencil","label":tr("studio.edit_overlay")}),
                    true,
                    cx,
                ));
            }
            if let Some(rate) = layer_rate(item, &st["preview"], &self.studio.sources) {
                more.push(json!({"separator": true}));
                more.push(rate);
            }
            bar = bar.child(menu_button("layer-more", "studio.more", "ellipsis", more, cx));
        } else {
            bar = bar.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::quiet(cx))
                    .child(tr("studio.pick_layer")),
            );
            bar = bar.child(button(
                command("cutout.begin", tr("cutout.open"), "scissors", "", scope.clone()),
                short,
                cx,
            ));
        }
        let mut snap = local("local.snap", "studio.snap", "magnet");
        snap["primary"] = (!self.studio.snap_off).into();
        let raw = st["preview"]["mode"] == "raw";
        let view = row()
            .flex_nowrap()
            .gap(px(SPACE_XS))
            .child(menu_button(
                "studio-preview",
                view_name(&st["preview"], raw),
                if raw { "video" } else { "layers" },
                preview_commands(&st["preview"]),
                cx,
            ))
            .child(button(local("local.zoom_out", "studio.zoom_out", "zoom-out"), true, cx))
            .child(button(local("local.fit", "studio.zoom_fit", "maximize"), true, cx))
            .child(button(local("local.zoom_in", "studio.zoom_in", "zoom-in"), true, cx))
            .child(button(snap, true, cx))
            .child(button(local("studio.refresh", "btn.refresh", "refresh-cw"), true, cx));
        if width < NARROW_BAR {
            // Narrow: the canvases and the view on one row, the layer's actions under them.
            return stack_col()
                .gap(px(SPACE_XS))
                .flex_shrink_0()
                .child(
                    row()
                        .flex_nowrap()
                        .h(px(CONTROL_HEIGHT))
                        .child(self.canvas_picker(st, c, width, cx).flex_nowrap())
                        .child(div().flex_1())
                        .child(view),
                )
                .child(bar);
        }
        bar.child(div().flex_1()).child(view)
    }

    /// What the page has to say about its picture: OBS falling behind, or its module. One line, over the stage.
    fn page_notice(&self, n: &Value, cx: &Context<Self>) -> Div {
        let message = text(&n["text"]).to_owned();
        let mut line = row()
            .flex_nowrap()
            .flex_shrink_0()
            .h(px(CONTROL_HEIGHT))
            .gap(px(SPACE_SM))
            .child(
                div()
                    .text_color(cx.theme().warning)
                    .child(Icon::empty().path("icons/triangle-alert.svg").small()),
            )
            .child(
                div()
                    .id("studio-notice")
                    .test_support()
                    .role(Role::Alert)
                    .aria_label(message.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .tooltip(crate::controls::tip::tip(message.clone(), true))
                    .child(message),
            );
        match text(&n["go"]) {
            "install" => {
                let mut b = local("doctor.install", "module.update", "download");
                if self.model["studio"]["module"]["update"] != true {
                    b["label"] = tr("module.install").into();
                }
                line = line.child(button(b, false, cx));
            }
            "performance" => {
                line = line.child(button(
                    local("local.performance", "studio.strain_look", "gauge"),
                    false,
                    cx,
                ));
            }
            "lighter" => {
                line = line.child(button(local("local.lighter", "lighter.open", "feather"), false, cx));
            }
            _ => {}
        }
        // What the user can live with is closed for good; OBS falling behind goes away by itself.
        if !text(&n["about"]).is_empty() {
            line = line.child(button(
                command(
                    "studio.preview",
                    tr("btn.hide"),
                    "x",
                    "",
                    json!({"moduleNote": n["about"]}),
                ),
                true,
                cx,
            ));
        }
        line
    }

    pub(super) fn render_studio(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.clear_places(cx);
        let model = self.model.clone();
        let st = &model["studio"];
        let width = self.fit.max(200.);
        let manager = self.studio.tab == "manager";
        let ew = &model["everywhere"];
        // With the window in the background nothing from OBS is asked or drawn: no meters, no pictures.
        if self.studio.activation.is_none() {
            self.studio.activation = Some(cx.observe_window_activation(window, |_, _, cx| cx.notify()));
        }
        let away = !window.is_window_active();
        let show_meters = !away
            && !manager
            && !st["cutout"].is_object()
            && !ew["reviewId"].is_string()
            && !list(&st["mixer"]).is_empty();
        let other = show_meters
            && self
                .levels_key()
                .is_some_and(|key| self.studio.levels_for.as_ref() != Some(&key));
        if other || show_meters != self.studio.meter_ticket.is_some() {
            self.request_meters(show_meters);
            if !show_meters {
                for fader in self.studio.faders.values() {
                    fader.meter.update(cx, |v, _| v.0 = [0; 4]);
                }
            }
        }
        let mut page = stack_col()
            .id("studio")
            .w_full()
            .text_size(px(FONT_BODY))
            .line_height(px(LINE_BODY));
        let staged = !manager && !st["cutout"].is_object() && !ew["reviewId"].is_string();
        if (!staged || away || list(&st["canvases"]).is_empty())
            && (!self.studio.pictures.is_empty() || !self.studio.layers_on_stage.is_empty())
        {
            self.drop_pictures(window, cx);
        }
        if st["cutout"].is_object() {
            return page.child(self.wizard(st, window, cx)).into_any_element();
        }
        page = page.child(self.top_bar(&model, width, window, cx));
        if ew["reviewId"].is_string() {
            return page.child(self.review(ew, cx)).into_any_element();
        }
        if manager {
            let overview = find(&model["sections"], "stream-overview");
            let mut tools = row().child(state(&st["summary"]["status"], cx));
            for b in list(&overview["rows"][0]["control"]["buttons"]) {
                tools = tools.child(button(b.clone(), false, cx));
            }
            return page
                .child(tools)
                .child(self.right_pane(&model, width, window, cx))
                .into_any_element();
        }
        if list(&st["canvases"]).is_empty() {
            let state = text(&st["state"]);
            let connect = !matches!(state, "loading" | "partial");
            let returning = state == "reconnecting";
            let message = match state {
                "loading" => tr("stream.checking").to_owned(),
                "partial" => tr("studio.failed").to_owned(),
                "reconnecting" => trf("stream.obs_returning", &[("name", text(&st["returning"]))]),
                _ => tr("stream.obs_disconnected_notice").to_owned(),
            };
            let mut choices = row().justify_center();
            if connect {
                let mut setup =
                    json!({"id":"stream_apps","go":"Stream Apps","icon":"plug","label":tr("studio.connect")});
                setup["primary"] = (!returning).into();
                choices = choices.child(button(setup, false, cx));
            } else {
                choices = choices.child(button(local("studio.refresh", "btn.refresh", "refresh-cw"), false, cx));
            }
            choices = choices.child(button(
                command("local.doctor", tr("doctor.title"), "puzzle", "setup", json!({})),
                false,
                cx,
            ));
            return page
                .child(notice::empty("video", "", &message, cx).child(choices))
                .into_any_element();
        }
        let active = find(&st["canvases"], &self.studio.canvas);
        let vertical = find(&st["canvases"], text(&st["secondaryCanvasId"]));
        let dual = !self.studio.single_canvas && vertical["inspectedId"].is_string();
        // Page chrome, the context bar under the stage and one complete mixer strip.
        // At narrow widths the lists sit above the mixer.
        let stacked = if dual && width < 824. {
            132.
        } else if width < 720. {
            theme::HEADER_ROW_HEIGHT + 4. * CONTROL_HEIGHT + SPACE_XS + SPACE_SM
        } else {
            0.
        };
        let footer = if width < NARROW_BAR {
            2. * CONTROL_HEIGHT + SPACE_XS + SPACE_SM
        } else {
            CONTROL_HEIGHT + SPACE_SM
        };
        let said = st["notice"].is_object();
        let footer = footer + if said { CONTROL_HEIGHT + SPACE_SM } else { 0. };
        let height =
            (f32::from(window.viewport_size().height) - 400. - stacked - footer).max(if dual && width < 824. {
                140.
            } else if width < 720. {
                204.
            } else {
                164.
            });
        let focus = self.studio.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        let mut mat = div()
            .flex()
            .relative()
            .w_full()
            .h(px(height + SPACE_LG))
            .p(px(SPACE_SM))
            .gap(px(SPACE_SM))
            .overflow_hidden()
            .children(
                self.studio
                    .layers
                    .as_ref()
                    .map(|l| l[0].read(cx).place(live::Show::Mat(cx.theme().sidebar))),
            )
            .track_focus(&focus)
            .on_key_down(cx.listener(|p, ev: &KeyDownEvent, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                if ev.keystroke.key == "escape" {
                    p.finish_drag(true, cx);
                    p.studio.selected.clear();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if p.studio.selected.is_empty() || p.studio.drag.is_some() {
                    return;
                }
                if matches!(ev.keystroke.key.as_str(), "delete" | "f2" | "enter" | "space")
                    && !ev.is_held
                    && ev.keystroke.modifiers == Default::default()
                {
                    let st = &p.model["studio"];
                    let c = find(&st["canvases"], &p.studio.canvas);
                    if let Some(item) = layer(list(&scene_of(c)["items"]), &p.studio.selected) {
                        let cmds = layer_commands(
                            item,
                            &json!({"canvasId":c["id"],"sceneId":c["inspectedId"],"revision":st["revision"]}),
                        );
                        let row = json!({"commands":cmds});
                        if let Some(i) = dock::shortcut(&row, &ev.keystroke.key) {
                            p.press(row["commands"][i].clone(), window, cx);
                            cx.stop_propagation();
                        }
                    }
                    return;
                }
                let n = if ev.keystroke.modifiers.shift { 10 } else { 1 };
                let (dx, dy) = match ev.keystroke.key.as_str() {
                    "left" => (-n, 0),
                    "right" => (n, 0),
                    "up" => (0, -n),
                    "down" => (0, n),
                    _ => return,
                };
                let c = find(&p.model["studio"]["canvases"], &p.studio.canvas);
                if layer(list(&scene_of(c)["items"]), &p.studio.selected).is_some_and(|i| i["locked"] != true) {
                    p.studio.nudge.0 += dx;
                    p.studio.nudge.1 += dy;
                    p.send_nudge();
                }
                cx.stop_propagation();
            }));
        let available = width - SPACE_LG;
        let shown = if dual {
            let left = split_width(&st["canvases"][0]["size"], &vertical["size"], available - SPACE_SM);
            vec![(&st["canvases"][0], left), (vertical, available - left - SPACE_SM)]
        } else {
            vec![(active, available)]
        };
        // Each canvas on screen asks for its live picture at the size it is drawn.
        let zoom = 1.25_f32.powi(self.studio.zoom.into());
        let density = window.scale_factor();
        let raw = st["preview"]["mode"] == "raw";
        // OBS can't spare the pictures.
        let paused = st["preview"]["pace"] == 0;
        let most = [640., 1280., 1920.][(st["preview"]["quality"].as_u64().unwrap_or(1) as usize).min(2)];
        self.studio.away = away;
        let mut on_stage = Vec::with_capacity(shown.len());
        let (mut files, mut layers) = (vec![], vec![]);
        for (c, w) in shown {
            mat = mat.child(self.surface(c, w, height, cx));
            let (sw, sh, _) = fitted(&c["size"], w * zoom, height * zoom);
            let edge = ((sw.max(sh) * density / 64.).ceil() * 64.).clamp(320., most) as u64;
            if raw && !away && !paused {
                on_stage.push((text(&c["id"]).to_owned(), edge));
            }
            if !raw {
                let (f, l) = self.stage_needs(c, w, height, density);
                files.extend(f);
                layers.extend(l);
            }
        }
        // The drawn view: picture files are decoded here (kept while the window is away), and the
        // layers it can't draw ask OBS for their own pictures (none while it's away).
        if away || paused {
            layers.clear();
        } else {
            self.studio.files.retain(|path, _| files.iter().any(|(f, _)| f == path));
            for (path, edge) in files {
                self.load_file(&path, edge, cx);
            }
        }
        self.studio
            .layer_pics
            .retain(|key, _| layers.iter().any(|(k, _)| k == key));
        // Only the layers that left the stage close; the others keep their pages and pictures.
        let gone: Vec<String> = self
            .studio
            .layers_on_stage
            .iter()
            .filter(|(k, _)| !layers.iter().any(|(n, _)| n == k))
            .map(|(k, _)| k.clone())
            .collect();
        self.studio.layers_on_stage.clone_from(&layers);
        if !gone.is_empty() && !away {
            self.forget_layers(&gone);
            self.keep_layers();
        }
        for (key, edge) in layers {
            self.request_layer(&key, edge);
        }
        if away || paused {
            mat = mat.child(
                div()
                    .absolute()
                    .left(px(SPACE_MD))
                    .bottom(px(SPACE_MD))
                    .px(px(SPACE_SM))
                    .rounded(px(4.))
                    .bg(cx.theme().background.opacity(0.85))
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .text_color(theme::quiet(cx))
                    .child(tr(if away { "studio.paused" } else { "studio.strain_stage" })),
            );
        }
        // Paused, the last picture stays.
        self.studio
            .pictures
            .retain(|cid, _| paused || on_stage.iter().any(|(c, _)| c == cid));
        self.studio
            .feeds
            .retain(|cid, _| on_stage.iter().any(|(c, _)| c == cid));
        self.studio.on_stage.clone_from(&on_stage);
        for (cid, edge) in on_stage {
            self.request_frame(&cid, edge);
        }
        page.when(said, |page| page.child(self.page_notice(&st["notice"], cx)))
            .child(mat)
            .child(self.context_bar(st, active, width, cx))
            .on_mouse_move(cx.listener(|p, e: &MouseMoveEvent, _, cx| p.drag_move(e, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|p, _, _, cx| p.finish_drag(false, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|p, _, _, cx| p.finish_drag(false, cx)))
            .child(self.dock(st, active, width, window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        drawn_kind, fitted, hit, layer_commands, place_schematic_labels, placement, preview_change, split_width,
        Gesture, Studio, HANDLES,
    };
    use gpui_kit::{point, px, Point};
    use serde_json::{json, Value};

    fn layer(category: &str, rotation: f64) -> serde_json::Value {
        json!({"sourceId": "i1", "name": "L", "category": category, "sourceSize": {"width": 200, "height": 100},
            "geometry": {"frame": {"x": 0, "y": 0, "width": 100, "height": 100, "rotation": rotation},
                "content": {"x": 0, "y": 25, "width": 100, "height": 50},
                "crop": {"left": 20, "top": 0, "right": 80, "bottom": 50}}})
    }

    #[test]
    fn both_canvases_start_together_at_matching_heights() {
        assert!(!Studio::default().single_canvas);
        let wide = json!({"width":1920,"height":1080});
        let tall = json!({"width":1080,"height":1920});
        assert_eq!(split_width(&wide, &tall, 337.), 256.);
        assert_eq!(split_width(&wide, &Value::Null, 400.), 300.);
    }

    #[test]
    fn filters_follow_the_selected_canvas_even_before_one_is_added() {
        let scope = json!({"canvasId":"vertical","sceneId":"scene","revision":4});
        let mut item = json!({"id":"cam","category":"camera","sourceId":"src"});
        assert!(layer_commands(&item, &scope)
            .iter()
            .any(|b| b["id"] == "local.filter" && b["value"] == scope));
        item["filters"] = json!([{"id":"f","enabled":true,"actions":[{"id":"filter.enabled"}]}]);
        let cmds = layer_commands(&item, &scope);
        let toggle = cmds.iter().find(|b| b["id"] == "filter.enabled").unwrap();
        assert_eq!(toggle["value"]["canvasId"], "vertical");
        assert_eq!(toggle["value"]["enabled"], false);
    }

    #[test]
    fn the_drawn_view_draws_what_it_can_read_and_asks_obs_for_the_rest() {
        let sources = json!({"i1": {"kind": "file", "path": "/a.gif"}});
        assert_eq!(drawn_kind(&layer("image", 0.), &sources), ("file", "/a.gif"));
        // Not read yet: its card, never a picture from OBS that the file would replace.
        assert_eq!(drawn_kind(&layer("image", 0.), &json!({})).0, "card");
        assert_eq!(
            drawn_kind(&layer("media", 0.), &json!({"i1": {"kind": "live"}})).0,
            "live"
        );
        assert_eq!(
            drawn_kind(&layer("text", 0.), &json!({"i1": {"kind": "text", "text": "Hi"}})).0,
            "text"
        );
        assert_eq!(
            drawn_kind(&layer("text", 0.), &json!({"i1": {"kind": "text", "text": null}})).0,
            "live"
        );
        for category in ["camera", "game", "overlay", "browser", "scene"] {
            assert_eq!(drawn_kind(&layer(category, 0.), &json!({})).0, "live", "{category}");
        }
        let was = json!({"mode":"drawn","fps":10,"layerFps":"still","layers":{"Cam":2},"placeholders":["Game"]});
        let mut new = was.clone();
        new["layers"] = json!({"Cam":5});
        new["placeholders"] = json!([]);
        assert_eq!(preview_change(&new, &was), Some(vec!["Cam".into(), "Game".into()]));
        assert_eq!(preview_change(&was, &was), Some(vec![]));
        new["layerFps"] = json!(2);
        assert_eq!(preview_change(&new, &was), None);
        let mut screen = layer("screen", 0.);
        screen["placeholder"] = true.into();
        assert_eq!(drawn_kind(&screen, &json!({})).0, "card");
        assert_eq!(
            drawn_kind(&screen, &json!({"i1":{"kind":"placeholder","path":"/test.gif"}})),
            ("file", "/test.gif")
        );
        assert_eq!(drawn_kind(&layer("color", 0.), &json!({})).0, "card");
        assert_eq!(drawn_kind(&layer("camera", 90.), &json!({})).0, "card");
    }

    #[test]
    fn a_cropped_source_fills_its_content_box_and_the_rest_is_cut() {
        // 200 x 100 source, crop keeps 100 x 50 from x 20: drawn twice as big into a 200 x 100 box.
        let (content, full, k) = placement(&layer("image", 0.), (10., 10., 200., 200.)).unwrap();
        assert_eq!(content, (0., 50., 200., 100.));
        assert_eq!(k, 2.);
        assert_eq!(full, (-40., -0., 400., 200.));
    }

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

    #[test]
    fn schematic_labels_never_overlap_when_boxes_share_origin() {
        // Back-to-front: full-canvas Game Capture, then upper-left Overlay Clock.
        let boxes = [
            (0., 0., 360., 202.5, "Game Capture"),
            (0., 0., 80., 28., "Overlay Clock"),
        ];
        let placed = place_schematic_labels(&boxes, 360., 202.5);
        assert_eq!(placed.len(), 2);
        let (gx, gy, _) = placed[0];
        let (ox, oy, _) = placed[1];
        // Overlay Clock keeps the upper-left corner; Game Capture shifts cleanly below it.
        assert!(oy <= 4., "expected foreground overlay near top-left, got y={oy}");
        assert!(
            gy >= oy + 16.,
            "background label ({gx},{gy}) overlaps foreground label ({ox},{oy})"
        );
    }

    #[test]
    fn background_label_clears_foreground_box_when_room_below() {
        let boxes = [
            (0., 0., 760., 428., "Game Capture (1920 x 1080)"),
            (16., 16., 185., 72., "Overlay Clock (460 x 180)"),
        ];
        let placed = place_schematic_labels(&boxes, 760., 428.);
        let (_, gy, _) = placed[0];
        let (_, oy, _) = placed[1];
        assert!(oy <= 20.5);
        assert!(
            gy >= 88.,
            "background label at y={gy} should clear foreground box bottom (88)"
        );
    }

    #[test]
    fn short_and_labeled_studio_buttons_use_distinct_ids() {
        let cmd = json!({"id": "cutout.cancel", "itemId": "draft-1", "label": "Cancel"});
        assert_ne!(
            super::button_id(&cmd, "Cancel", true),
            super::button_id(&cmd, "Cancel", false)
        );
    }

    #[test]
    fn crowded_labels_drop_overflow_and_never_intersect() {
        let boxes = [(0., 0., 130., 60., "Shared origin"); 12];
        let slots = place_schematic_labels(&boxes, 130., 60.);
        let visible: Vec<_> = slots.iter().filter(|s| s.2 > 0.).collect();
        assert_eq!(visible.len(), 2);
        assert!(visible[0].1 >= visible[1].1 + 20.);
    }

    #[test]
    fn drag_snaps_in_screen_pixels_and_crop_preserves_the_opposite_edge() {
        let rect = (10., 20., 100., 50.);
        let mut drag = Gesture {
            start: Point::default(),
            scale: 0.5,
            layer: "a".into(),
            canvas: "main".into(),
            scene: "s".into(),
            handle: (0, 0),
            crop: false,
            initial: rect,
            current: rect,
            transform: json!({"positionX":10,"positionY":20,"scaleX":0.5,"scaleY":1}),
            frame: json!({"originX":0,"originY":0}),
            bounded: false,
            targets: [vec![0., 200.], vec![0.]],
            guides: [None, None],
            last: None,
        };
        drag.update(point(px(44.), px(0.)), true);
        assert_eq!(drag.guides, [Some(200.), None]);
        assert_eq!(drag.current.0, 100.);
        drag.update(point(px(44.), px(0.)), false);
        assert_eq!(drag.current.0, 98.);
        for handle in HANDLES {
            drag.handle = handle;
            drag.update(point(px(5.), px(5.)), false);
            assert_eq!(drag.current.2, 100. + 10. * f32::from(handle.0));
            assert_eq!(drag.current.3, 50. + 10. * f32::from(handle.1));
        }
        drag.handle = (-1, 0);
        drag.crop = true;
        drag.update(point(px(5.), px(0.)), false);
        assert_eq!(drag.patch()["patch"]["cropLeft"], 20);
        assert_eq!(drag.current.0 + drag.current.2, 110.);
        drag.transform["scaleX"] = (-0.5).into();
        assert_eq!(drag.patch()["patch"]["cropRight"], 20);
    }

    #[test]
    fn selection_cycles_top_to_bottom_skipping_hidden_items() {
        let items: Vec<_> = ["hidden", "top", "bottom"]
            .into_iter()
            .map(|id| json!({"id":id,"visible":id!="hidden","geometry":{"corners":[[0,0],[40,0],[40,40],[0,40]]}}))
            .collect();
        let c = json!({"inspectedId":"s","scenes":[{"id":"s","items":items}]});
        assert_eq!(hit(&c, (4., 4.), "").as_deref(), Some("top"));
        assert_eq!(hit(&c, (4., 4.), "top").as_deref(), Some("bottom"));
        assert_eq!(hit(&c, (4., 4.), "bottom").as_deref(), Some("top"));
        assert_eq!(hit(&c, (50., 10.), ""), None);
    }
}
