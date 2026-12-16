//! Three-step local overlay generator opened inside the Overlays page:
//! Step 1 (Colors and style), Step 2 (Choose an overlay), Step 3 (Customize and create).
//! Reads and mutates core draft state through `domain: "overlay_generator"`.

use crate::i18n::{tr, trf};
use crate::send;
use crate::theme::{
    self, CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, FONT_MICRO, FONT_SECTION_TITLE, LINE_CAPTION, LINE_SECTION_TITLE,
    SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement,
    switch::Switch,
    ActiveTheme, Disableable, Icon, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};
use std::sync::Arc;
use streamerz_common::color::parse_hex;

/// Events emitted from the generator page to the host window.
pub enum OverlayGeneratorEvent {
    /// Return to the Overlays list.
    Back,
    /// Open a newly created overlay by its encoded `<group>:<file>` row ID.
    OpenOverlay(String),
    /// Hand off the prepared draft brief and starter prompt to the workspace assistant hook.
    CustomizeWithAi { id: String, brief: Value, prompt: String },
}

const CARD_BREAKPOINT: f32 = 752.;
const STAGE_BREAKPOINT: f32 = 960.;
const ROLES: [(&str, &str); 5] = [
    ("primary", "overlays.generate.role.primary"),
    ("accent", "overlays.generate.role.accent"),
    ("background", "overlays.generate.role.background"),
    ("surface", "overlays.generate.role.surface"),
    ("text", "overlays.generate.role.text"),
];

pub struct OverlayGeneratorPage {
    model: Value,
    route: String,
    fit_width: f32,
    focus: FocusHandle,
    role_inputs: [Entity<InputState>; 5],
    name_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
    thumb: Option<Arc<RenderImage>>,
    thumb_ref: String,
    busy: bool,
    syncing: bool,
    pending_create: bool,
}

impl EventEmitter<OverlayGeneratorEvent> for OverlayGeneratorPage {}

fn hex_to_hsla(hex: &str, fallback: Hsla) -> Hsla {
    let Some(c) = parse_hex(hex) else {
        return fallback;
    };
    Rgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: 1.0,
    }
    .into()
}

fn decode_base64(text: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0u32);
    for v in text.bytes().filter_map(val) {
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    out
}

impl OverlayGeneratorPage {
    pub fn new(model: Value, route: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::new();
        let make_role = |key: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            let initial = model["colors"][key].as_str().unwrap_or("#18181b").to_owned();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(initial)
                    .placeholder("#rrggbb")
            })
        };
        let role_inputs = [
            make_role("primary", window, cx),
            make_role("accent", window, cx),
            make_role("background", window, cx),
            make_role("surface", window, cx),
            make_role("text", window, cx),
        ];
        for (idx, (role_key, _)) in ROLES.iter().enumerate() {
            let role_name = (*role_key).to_owned();
            subscriptions.push(cx.subscribe_in(
                &role_inputs[idx],
                window,
                move |page, input, event: &InputEvent, _, cx| {
                    if page.syncing {
                        return;
                    }
                    if matches!(
                        event,
                        InputEvent::Blur | InputEvent::PressEnter { .. } | InputEvent::Change
                    ) {
                        let raw = input.read(cx).value().trim().to_owned();
                        if parse_hex(&raw).is_some() && page.model["colors"][&role_name].as_str() != Some(raw.as_str())
                        {
                            let mut colors = serde_json::Map::new();
                            colors.insert(role_name.clone(), json!(raw));
                            page.send_action("patch", json!({"changes": {"colors": colors}}), "patch");
                        }
                    }
                },
            ));
        }

        let initial_name = model["name"].as_str().unwrap_or_default().to_owned();
        let name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_name)
                .placeholder(tr("dialogs.name"))
        });
        subscriptions.push(
            cx.subscribe_in(&name_input, window, |page, input, event: &InputEvent, _, cx| {
                if page.syncing {
                    return;
                }
                if matches!(
                    event,
                    InputEvent::Blur | InputEvent::PressEnter { .. } | InputEvent::Change
                ) {
                    let name = input.read(cx).value().to_string();
                    if page.model["name"].as_str() != Some(name.as_str()) {
                        page.send_action("patch", json!({"changes": {"name": name}}), "patch");
                    }
                }
            }),
        );

        let mut page = Self {
            model: Value::Null,
            route,
            fit_width: 0.,
            focus: cx.focus_handle(),
            role_inputs,
            name_input,
            _subscriptions: subscriptions,
            thumb: None,
            thumb_ref: String::new(),
            busy: false,
            syncing: false,
            pending_create: false,
        };
        page.update_model(model, window, cx);
        page
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    pub fn set_fit(&mut self, width: f32, cx: &mut Context<Self>) {
        if width != self.fit_width {
            self.fit_width = width;
            cx.notify();
        }
    }

    fn draft_id(&self) -> String {
        self.model["draftId"].as_str().unwrap_or_default().to_owned()
    }

    fn send_action(&self, action: &str, value: Value, op: &str) {
        send(json!({
            "request": "StreamerzCoreAction",
            "domain": "overlay_generator",
            "action": action,
            "itemId": self.draft_id(),
            "value": value,
            "id": format!("{}:{op}", self.route),
        }));
    }

    pub fn update_model(&mut self, model: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.syncing = true;
        for (idx, (role_key, _)) in ROLES.iter().enumerate() {
            if let Some(hex) = model["colors"][*role_key].as_str() {
                if self.role_inputs[idx].read(cx).value().as_str() != hex {
                    let hex_owned = hex.to_owned();
                    self.role_inputs[idx].update(cx, |input, cx| input.set_value(hex_owned, window, cx));
                }
            }
        }
        if let Some(name) = model["name"].as_str() {
            if self.name_input.read(cx).value().as_str() != name {
                let name_owned = name.to_owned();
                self.name_input
                    .update(cx, |input, cx| input.set_value(name_owned, window, cx));
            }
        }
        let next_thumb = model["thumbnailRef"].as_str().unwrap_or_default().to_owned();
        if next_thumb != self.thumb_ref {
            if let Some(old) = self.thumb.take() {
                let _ = window.drop_image(old);
            }
            self.thumb_ref = next_thumb;
            if let Some(b64) = model["thumbnailPng"].as_str().filter(|s| !s.is_empty()) {
                let image = Image::from_bytes(ImageFormat::Png, decode_base64(b64));
                if let Ok(render) = image.to_image_data(cx.svg_renderer()) {
                    self.thumb = Some(render);
                }
            }
        }
        self.model = model;
        self.syncing = false;
        self.busy = false;
        cx.notify();
    }

    /// Handles replies routed to `overlay_generator:<gen>:<op>`. Returns true when the page should
    /// re-read its model.
    pub fn apply(&mut self, operation: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.busy = false;
        if let Some(err) = crate::error::StreamerzError::from_response(&value) {
            self.pending_create = false;
            window.push_notification(err.summary_line(), cx);
            cx.notify();
            return false;
        }
        match operation {
            "create" => {
                self.pending_create = false;
                if let Some(message) = value["message"].as_str() {
                    window.push_notification(message.to_owned(), cx);
                }
                if let Some(saved) = value["saved"].as_str().filter(|s| !s.is_empty()) {
                    cx.emit(OverlayGeneratorEvent::OpenOverlay(saved.to_owned()));
                    return false;
                }
                true
            }
            "export" => {
                if let Some(message) = value["message"].as_str() {
                    window.push_notification(message.to_owned(), cx);
                }
                false
            }
            "prepare_ai" => {
                let id = value["entityId"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.draft_id());
                let brief = value["brief"].clone();
                let prompt = value["prompt"].as_str().unwrap_or_default().to_owned();
                cx.emit(OverlayGeneratorEvent::CustomizeWithAi { id, brief, prompt });
                false
            }
            "discard" => {
                cx.emit(OverlayGeneratorEvent::Back);
                false
            }
            _ => true,
        }
    }

    /// Back button or Esc: steps back through the wizard, or returns to Overlays list (confirming
    /// discard if there are unsaved changes).
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.model["step"].as_str().unwrap_or("colors") {
            "customize" => {
                self.send_action("step", json!({"step": "type"}), "step");
            }
            "type" => {
                self.send_action("step", json!({"step": "colors"}), "step");
            }
            _ => self.confirm_cancel(window, cx),
        }
    }

    fn confirm_cancel(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model["dirty"] != true {
            self.send_action("discard", json!({}), "discard");
            return;
        }
        let owner = cx.entity().downgrade();
        super::dialog::confirm(
            window,
            cx,
            tr("overlays.generate.discard_title").into(),
            tr("overlays.generate.discard_confirm").into(),
            false,
            move |_, cx| {
                let _ = owner.update(cx, |page, _| page.send_action("discard", json!({}), "discard"));
            },
        );
    }

    fn browse_image(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                if let Some(path) = paths.into_iter().next() {
                    let path_str = path.display().to_string();
                    let _ = this.update(cx, |page, cx| {
                        page.busy = true;
                        page.send_action("source", json!({"source": "image", "sourceRef": path_str}), "source");
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn step_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.model["step"].as_str().unwrap_or("colors");
        let has_type = self.model["type"].is_string();
        let steps = [
            ("colors", format!("1. {}", tr("overlays.generate.colors")), true),
            ("type", format!("2. {}", tr("overlays.generate.type")), true),
            (
                "customize",
                format!("3. {}", tr("overlays.generate.customize")),
                has_type,
            ),
        ];
        let mut row = div().flex().flex_wrap().items_center().gap(px(SPACE_SM));
        let _ = window;
        for (id, label, enabled) in steps {
            let active = current == id;
            let step_id = id.to_owned();
            let mut btn = Button::new(SharedString::from(format!("gen-step-{id}")))
                .small()
                .h(px(CONTROL_HEIGHT))
                .label(label)
                .disabled(!enabled)
                .on_click(cx.listener(move |page, _, _, _| {
                    page.send_action("step", json!({"step": step_id}), "step");
                }));
            if active {
                btn = btn.primary();
            } else {
                btn = btn.ghost();
            }
            row = row.child(btn);
        }
        row
    }

    /// Mini visual preview card rendered strictly from the draft's 5 colors + selected preset + type.
    fn sample_preview(&self, cx: &App) -> Div {
        let colors = &self.model["colors"];
        let primary = hex_to_hsla(colors["primary"].as_str().unwrap_or("#3b82f6"), cx.theme().primary);
        let accent = hex_to_hsla(colors["accent"].as_str().unwrap_or("#93c5fd"), cx.theme().primary);
        let bg = hex_to_hsla(
            colors["background"].as_str().unwrap_or("#18181b"),
            cx.theme().background,
        );
        let surface = hex_to_hsla(colors["surface"].as_str().unwrap_or("#27272a"), cx.theme().muted);
        let text = hex_to_hsla(colors["text"].as_str().unwrap_or("#f4f4f5"), cx.theme().foreground);
        let preset = self.model["preset"].as_str().unwrap_or("glass");
        let kind = self.model["type"].as_str().unwrap_or("alerts");
        let solid = self.model["solidBackground"] == true;
        let opacity = (self.model["surfaceOpacity"].as_f64().unwrap_or(78.0) / 100.0).clamp(0.15, 1.0) as f32;
        let sample_id = self.model["preview"]["sampleId"].as_str().unwrap_or("default");

        let card_bg = surface.opacity(opacity);
        if kind == "page" {
            return self.page_preview(card_bg, primary, accent, if solid { Some(bg) } else { None }, cx);
        }
        let radius = match preset {
            "broadcast" => 6.,
            "cozy" => 20.,
            "minimal" => 8.,
            _ => 12.,
        };
        let border_col = match preset {
            "neon" => accent,
            "game" => primary,
            _ => text.opacity(0.22),
        };
        let kicker = match kind {
            "chat" => "MULTI-PLATFORM CHAT",
            "camera" => "LIVE CAM",
            "goal" => "FOLLOWER GOAL",
            "music" => "NOW PLAYING",
            "poll" => "CHAT POLL",
            "starting" => "STARTING SOON",
            _ => "NEW FOLLOW",
        };
        let headline = match (kind, sample_id) {
            (_, "long_name") => "Alexandria_VeryLongStreamerHandle_2026",
            ("chat", _) => "ana_plays: Audio and overlay look crisp!",
            ("camera", _) => "1080 x 1920 Portrait Frame",
            ("goal", _) => "42 / 100 Followers (42%)",
            ("music", _) => "Midnight Broadcast",
            ("poll", _) => "What should we play next?",
            ("starting", _) => "05:00",
            (_, "burst") => "x5 Gifted Subs from Leo Martins",
            _ => "ana_plays followed the channel",
        };
        let subline = match kind {
            "music" => "Streamerz FM",
            "poll" => "1. Ranked match (52%)  2. Viewer games (48%)",
            "starting" => "Grab a drink, we are going live shortly.",
            _ => "Preview only",
        };

        div()
            .w_full()
            .min_h(px(156.))
            .p(px(SPACE_LG))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::row_border(cx))
            .bg(if solid { bg } else { theme::row_surface(cx) })
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(460.))
                    .rounded(px(radius))
                    .border_1()
                    .border_color(border_col)
                    .bg(card_bg)
                    .overflow_hidden()
                    .flex()
                    .child(div().w(px(if preset == "broadcast" { 8. } else { 4. })).bg(primary))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .p(px(SPACE_MD))
                            .flex()
                            .flex_col()
                            .gap(px(SPACE_XS))
                            .child(
                                div()
                                    .text_size(px(FONT_MICRO))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(accent)
                                    .child(kicker),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(FONT_SECTION_TITLE))
                                    .line_height(px(LINE_SECTION_TITLE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(text)
                                    .child(headline),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(FONT_CAPTION))
                                    .line_height(px(LINE_CAPTION))
                                    .text_color(text.opacity(0.85))
                                    .child(subline),
                            ),
                    ),
            )
    }

    /// A full page drawn small: the canvas with each widget that is on in its own box.
    fn page_preview(&self, card: Hsla, primary: Hsla, accent: Hsla, solid: Option<Hsla>, cx: &App) -> Div {
        let layout = &self.model["layout"];
        let width = layout["width"].as_f64().unwrap_or(1920.).max(1.);
        let height = layout["height"].as_f64().unwrap_or(1080.).max(1.);
        let tall = if height > width { 360. } else { 240. };
        let k = (tall / height) as f32;
        let mut canvas = div()
            .relative()
            .w(px(width as f32 * k))
            .h(px(tall as f32))
            .rounded(px(4.))
            .border_1()
            .border_color(theme::row_border(cx))
            .overflow_hidden()
            .bg(solid.unwrap_or(theme::row_surface(cx)));
        for widget in self.model["widgets"].as_array().into_iter().flatten() {
            if widget["on"] != true {
                continue;
            }
            let at = |i: usize| widget["box"][i].as_f64().unwrap_or(0.) as f32 * k;
            canvas = canvas.child(
                div()
                    .absolute()
                    .left(px(at(0)))
                    .top(px(at(1)))
                    .w(px(at(2)))
                    .h(px(at(3)))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(primary)
                    .bg(card)
                    .overflow_hidden()
                    .p(px(SPACE_XS))
                    .text_size(px(FONT_MICRO))
                    .font_weight(FontWeight::BOLD)
                    .text_color(accent)
                    .child(
                        div()
                            .truncate()
                            .child(widget["label"].as_str().unwrap_or_default().to_owned()),
                    ),
            );
        }
        div()
            .w_full()
            .p(px(SPACE_LG))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::row_border(cx))
            .bg(theme::row_surface(cx))
            .flex()
            .justify_center()
            .child(canvas)
    }

    /// The switches that pick a full page's widgets (the last one stays on).
    fn widget_switches(&self, cx: &mut Context<Self>) -> Div {
        let widgets = self.model["widgets"].as_array().cloned().unwrap_or_default();
        let on: Vec<String> = widgets
            .iter()
            .filter(|w| w["on"] == true)
            .filter_map(|w| w["id"].as_str().map(str::to_owned))
            .collect();
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .pb(px(SPACE_SM))
            .border_b_1()
            .border_color(theme::row_border(cx))
            .child(
                div()
                    .text_size(px(FONT_CAPTION))
                    .text_color(theme::quiet(cx))
                    .child(tr("overlays.generate.widgets")),
            );
        for (i, widget) in widgets.iter().enumerate() {
            let id = widget["id"].as_str().unwrap_or_default().to_owned();
            let checked = widget["on"] == true;
            let all: Vec<String> = widgets
                .iter()
                .filter_map(|w| w["id"].as_str().map(str::to_owned))
                .collect();
            let current = on.clone();
            list = list.child(
                Switch::new(("gen-widget", i))
                    .checked(checked)
                    .disabled(checked && on.len() == 1)
                    .label(widget["label"].as_str().unwrap_or_default().to_owned())
                    .on_click(cx.listener(move |page, turned: &bool, _, _| {
                        // Keep the offered order whatever order they were turned on in.
                        let next: Vec<&String> = all
                            .iter()
                            .filter(|w| if **w == id { *turned } else { current.contains(w) })
                            .collect();
                        page.send_action("patch", json!({"changes": {"extras": {"widgets": next}}}), "patch");
                    })),
            );
        }
        list.child(super::page::guide(tr("overlays.generate.widgets_hint"), cx))
    }

    fn render_step_colors(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let source = self.model["source"].as_str().unwrap_or("theme");
        let source_tabs = json!({
            "selected": source,
            "options": [
                {"id": "theme", "label": tr("overlays.generate.source.theme")},
                {"id": "overlay", "label": tr("overlays.generate.source.overlay")},
                {"id": "image", "label": tr("overlays.generate.source.image")},
            ]
        });
        let owner = cx.entity().downgrade();
        let source_bar = super::tabs::bar(&source_tabs, window, cx, move |picked, _, cx| {
            let _ = owner.update(cx, |page, cx| {
                if picked == "theme" {
                    page.send_action("source", json!({"source": "theme"}), "source");
                } else if picked == "overlay" {
                    if let Some(first) = page.model["sourceOverlays"]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(Value::as_str)
                    {
                        page.send_action("source", json!({"source": "overlay", "sourceRef": first}), "source");
                    }
                } else {
                    page.browse_image(cx);
                }
            });
        });

        let mut source_extra = div().flex().flex_wrap().items_center().gap(px(SPACE_SM));
        if source == "theme" {
            source_extra = source_extra.child(
                Button::new("gen-reset-theme")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .icon(Icon::empty().path("icons/rotate-ccw.svg").size(px(13.)))
                    .label(tr("overlays.generate.reset_theme"))
                    .on_click(cx.listener(|page, _, _, _| {
                        page.send_action("source", json!({"source": "theme"}), "source");
                    })),
            );
        }
        if let Some(overlays) = self.model["sourceOverlays"].as_array().filter(|a| !a.is_empty()) {
            if source == "overlay" {
                for (i, ov) in overlays.iter().take(6).enumerate() {
                    if let Some(name) = ov.as_str() {
                        let group_name = name.to_owned();
                        let active = self.model["sourceRef"].as_str() == Some(name);
                        let mut b = Button::new(("gen-src-ov", i))
                            .small()
                            .h(px(CONTROL_HEIGHT))
                            .label(group_name.clone())
                            .on_click(cx.listener(move |page, _, _, _| {
                                page.send_action(
                                    "source",
                                    json!({"source": "overlay", "sourceRef": group_name}),
                                    "source",
                                );
                            }));
                        if active {
                            b = b.primary();
                        }
                        source_extra = source_extra.child(b);
                    }
                }
            }
        }
        source_extra = source_extra.child(
            Button::new("gen-browse-image")
                .small()
                .h(px(CONTROL_HEIGHT))
                .icon(Icon::empty().path("icons/image.svg").size(px(13.)))
                .label(tr("overlays.generate.browse_image"))
                .disabled(self.busy)
                .on_click(cx.listener(|page, _, _, cx| page.browse_image(cx))),
        );
        if let Some(avatars) = self.model["avatars"].as_array() {
            for (i, av) in avatars.iter().take(4).enumerate() {
                let av_ref = av["ref"].as_str().unwrap_or_default().to_owned();
                let ch = av["channel"].as_str().unwrap_or_default().to_owned();
                if !av_ref.is_empty() {
                    source_extra = source_extra.child(
                        Button::new(("gen-avatar", i))
                            .small()
                            .h(px(CONTROL_HEIGHT))
                            .ghost()
                            .icon(Icon::empty().path("icons/circle-user-round.svg").size(px(13.)))
                            .label(trf("overlays.generate.use_avatar", &[("channel", &ch)]))
                            .on_click(cx.listener(move |page, _, _, _| {
                                page.send_action("source", json!({"source": "image", "sourceRef": av_ref}), "source");
                            })),
                    );
                }
            }
        }

        // Five color role rows
        let mut roles_col = div().flex().flex_col().gap(px(SPACE_SM));
        for (idx, (role_key, label_key)) in ROLES.iter().enumerate() {
            let hex = self.model["colors"][*role_key].as_str().unwrap_or("#18181b");
            let swatch_color = hex_to_hsla(hex, cx.theme().muted);
            let reset_key = (*role_key).to_owned();
            roles_col = roles_col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(
                        div()
                            .w(px(96.))
                            .text_size(px(FONT_BODY))
                            .text_color(theme::strong(cx))
                            .child(tr(label_key)),
                    )
                    .child(
                        div()
                            .size(px(24.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(theme::row_border(cx))
                            .bg(swatch_color)
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(96.))
                            .child(Input::new(&self.role_inputs[idx]).small()),
                    )
                    .child(
                        Button::new(("gen-reset-role", idx))
                            .small()
                            .ghost()
                            .icon(Icon::empty().path("icons/rotate-ccw.svg").size(px(13.)))
                            .tooltip(tr("overlays.generate.reset_role"))
                            .accessibility_label(tr("overlays.generate.reset_role"))
                            .on_click(cx.listener(move |page, _, _, _| {
                                page.send_action("reset_role", json!({"role": reset_key}), "reset");
                            })),
                    ),
            );
        }

        // Contrast badges + Fix contrast / Add solid background / Undo
        let mut contrast_list = div().flex().flex_col().gap(px(SPACE_XS));
        let mut has_fail = false;
        let mut has_unknown = false;
        for item in self.model["contrast"].as_array().into_iter().flatten() {
            let state = item["state"].as_str().unwrap_or("unknown");
            if state == "fail" {
                has_fail = true;
            } else if state == "unknown" {
                has_unknown = true;
            }
            let health_key = match state {
                "pass" => "up",
                "fail" => "down",
                _ => "attention",
            };
            let (icon, color) = super::health::appearance(health_key, cx);
            let label = item["label"].as_str().unwrap_or_default().to_owned();
            contrast_list = contrast_list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .child(
                        Icon::empty()
                            .path(format!("icons/{icon}.svg"))
                            .size(px(13.))
                            .text_color(color),
                    )
                    .child(
                        div()
                            .text_color(if state == "pass" { theme::quiet(cx) } else { color })
                            .child(label),
                    ),
            );
        }

        let mut contrast_actions = div().flex().flex_wrap().gap(px(SPACE_SM));
        if has_fail {
            contrast_actions = contrast_actions.child(
                Button::new("gen-fix-contrast")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .primary()
                    .icon(Icon::empty().path("icons/sparkles.svg").size(px(13.)))
                    .label(tr("overlays.generate.fix"))
                    .on_click(cx.listener(|page, _, _, _| {
                        page.send_action("fix_contrast", json!({}), "fix");
                    })),
            );
        }
        if has_unknown && self.model["solidBackground"] != true {
            contrast_actions = contrast_actions.child(
                Button::new("gen-add-solid")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .icon(Icon::empty().path("icons/layers.svg").size(px(13.)))
                    .label(tr("overlays.generate.add_solid_bg"))
                    .on_click(cx.listener(|page, _, _, _| {
                        page.send_action("add_solid_bg", json!({}), "solid");
                    })),
            );
        }
        if self.model["canUndo"] == true {
            contrast_actions = contrast_actions.child(
                Button::new("gen-undo-palette")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .ghost()
                    .icon(Icon::empty().path("icons/rotate-ccw.svg").size(px(13.)))
                    .label(tr("btn.undo"))
                    .on_click(cx.listener(|page, _, _, _| {
                        page.send_action("undo_palette", json!({}), "undo");
                    })),
            );
        }

        let mut left = div()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .min_w_0()
            .child(source_bar)
            .child(source_extra)
            .when_some(self.thumb.clone(), |col, thumb| {
                col.child(
                    img(thumb)
                        .size(px(64.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(theme::row_border(cx))
                        .object_fit(ObjectFit::Contain),
                )
            })
            .child(roles_col)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_SM))
                    .p(px(SPACE_MD))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(theme::row_border(cx))
                    .bg(theme::row_surface(cx))
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::strong(cx))
                            .child(tr("overlays.generate.contrast_heading")),
                    )
                    .child(contrast_list)
                    .child(contrast_actions),
            );

        if self.fit_width >= CARD_BREAKPOINT {
            left = left.w(px(400.)).flex_shrink_0();
        }

        // Right: Sample preview + 6-tile Style Preset Gallery
        let selected_preset = self.model["preset"].as_str().unwrap_or("glass");
        let mut preset_grid = div().flex().flex_wrap().gap(px(SPACE_SM));
        for (idx, preset) in self.model["presets"].as_array().into_iter().flatten().enumerate() {
            let pid = preset["id"].as_str().unwrap_or_default().to_owned();
            let label = preset["label"].as_str().unwrap_or_default().to_owned();
            let active = pid == selected_preset;
            let pick_id = pid.clone();
            let pcolors = &preset["colors"];
            let c_bg = hex_to_hsla(pcolors["background"].as_str().unwrap_or("#18181b"), cx.theme().muted);
            let c_surf = hex_to_hsla(pcolors["surface"].as_str().unwrap_or("#27272a"), cx.theme().muted);
            let c_pri = hex_to_hsla(pcolors["primary"].as_str().unwrap_or("#6366f1"), cx.theme().primary);
            let c_acc = hex_to_hsla(pcolors["accent"].as_str().unwrap_or("#22d3ee"), cx.theme().primary);
            let c_txt = hex_to_hsla(pcolors["text"].as_str().unwrap_or("#fafafa"), cx.theme().foreground);
            let thumb = div()
                .w_full()
                .h(px(28.))
                .rounded(px(4.))
                .bg(c_bg)
                .border_1()
                .border_color(theme::row_border(cx))
                .p(px(4.))
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().w(px(3.)).h_full().rounded(px(2.)).bg(c_pri))
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .rounded(px(3.))
                        .bg(c_surf)
                        .px(px(5.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().w(px(38.)).h(px(4.)).rounded(px(2.)).bg(c_txt))
                        .child(div().size(px(8.)).rounded_full().bg(c_acc)),
                );
            preset_grid = preset_grid.child(
                div()
                    .id(("gen-preset-tile", idx))
                    .w(px(164.))
                    .p(px(SPACE_SM))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if active {
                        cx.theme().primary
                    } else {
                        theme::row_border(cx)
                    })
                    .bg(if active {
                        theme::badge_bg(cx)
                    } else {
                        theme::row_surface(cx)
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, _| {
                        page.send_action("patch", json!({"changes": {"preset": pick_id}}), "patch");
                    }))
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_XS))
                    .child(thumb)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(SPACE_XS))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(FONT_BODY))
                                    .font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL })
                                    .text_color(theme::strong(cx))
                                    .child(label),
                            )
                            .when(active, |tile| {
                                tile.child(
                                    Icon::empty()
                                        .path("icons/check.svg")
                                        .size(px(13.))
                                        .text_color(cx.theme().primary),
                                )
                            }),
                    ),
            );
        }

        let apply_preset_colors = Button::new("gen-apply-preset-palette")
            .small()
            .h(px(CONTROL_HEIGHT))
            .ghost()
            .icon(Icon::empty().path("icons/palette.svg").size(px(13.)))
            .label(tr("overlays.generate.apply_preset_colors"))
            .on_click(cx.listener(|page, _, _, _| {
                page.send_action("apply_preset_palette", json!({}), "preset_palette");
            }));

        let right = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .child(self.sample_preview(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(SPACE_SM))
                    .child(
                        div()
                            .text_size(px(FONT_SECTION_TITLE))
                            .line_height(px(LINE_SECTION_TITLE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::strong(cx))
                            .child(tr("overlays.generate.presets_heading")),
                    )
                    .child(apply_preset_colors),
            )
            .child(preset_grid);

        if self.fit_width >= CARD_BREAKPOINT {
            div()
                .flex()
                .items_start()
                .gap(px(SPACE_LG))
                .child(left)
                .child(right)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_LG))
                .child(left)
                .child(right)
                .into_any_element()
        }
    }

    fn render_suggestion_card(&self, idx: usize, item: &Value, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = item["type"].as_str().unwrap_or_default().to_owned();
        let title = item["title"].as_str().unwrap_or_default().to_owned();
        let reason = item["reason"].as_str().unwrap_or_default().to_owned();
        let sample = item["sample"].as_str().unwrap_or_default().to_owned();
        let installed = item["installed"].as_str() == Some("yes");
        let selected = self.model["type"].as_str() == Some(kind.as_str());
        let pick_kind = kind.clone();

        let mut req_row = div().flex().flex_wrap().gap(px(SPACE_SM));
        for req in item["requirements"].as_array().into_iter().flatten() {
            let state = req["state"].as_str().unwrap_or("unset");
            let text = req["text"].as_str().unwrap_or_default().to_owned();
            let (icon, color) = super::health::appearance(state, cx);
            req_row = req_row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .text_size(px(FONT_CAPTION))
                    .text_color(theme::quiet(cx))
                    .child(
                        Icon::empty()
                            .path(format!("icons/{icon}.svg"))
                            .size(px(12.))
                            .text_color(color),
                    )
                    .child(text),
            );
        }

        div()
            .id(("gen-type-card", idx))
            .flex_1()
            .min_w(px(260.))
            .p(px(SPACE_LG))
            .rounded(px(8.))
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                theme::row_border(cx)
            })
            .bg(if selected {
                theme::badge_bg(cx)
            } else {
                theme::row_surface(cx)
            })
            .cursor_pointer()
            .on_click(cx.listener(move |page, _, _, _| {
                page.send_action("patch", json!({"changes": {"type": pick_kind}}), "patch");
            }))
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(SPACE_SM))
                    .child(
                        div()
                            .text_size(px(FONT_SECTION_TITLE))
                            .line_height(px(LINE_SECTION_TITLE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::strong(cx))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_XS))
                            .when(installed, |row| {
                                row.child(
                                    div()
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .bg(theme::badge_bg(cx))
                                        .text_size(px(FONT_MICRO))
                                        .text_color(theme::quiet(cx))
                                        .child(tr("overlays.generate.another_copy")),
                                )
                            })
                            .when(selected, |row| {
                                row.child(
                                    Icon::empty()
                                        .path("icons/check.svg")
                                        .size(px(14.))
                                        .text_color(cx.theme().primary),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .text_size(px(FONT_BODY))
                    .text_color(theme::quiet(cx))
                    .child(reason),
            )
            .child(
                div()
                    .text_size(px(FONT_CAPTION))
                    .text_color(theme::quiet(cx))
                    .child(sample),
            )
            .child(req_row)
    }

    fn render_step_type(&self, cx: &mut Context<Self>) -> AnyElement {
        let all = self.model["suggestions"].as_array().cloned().unwrap_or_default();
        let recommended: Vec<(usize, Value)> = all
            .iter()
            .enumerate()
            .filter(|(_, item)| item["recommended"] == true)
            .map(|(i, v)| (i, v.clone()))
            .collect();
        let rest: Vec<(usize, Value)> = all
            .iter()
            .enumerate()
            .filter(|(_, item)| item["recommended"] != true)
            .map(|(i, v)| (i, v.clone()))
            .collect();

        let layout = &self.model["layout"];
        let width = layout["width"].as_u64().unwrap_or(1920);
        let height = layout["height"].as_u64().unwrap_or(1080);
        let is_vertical = height > width;

        let aspect_bar = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .child(
                div()
                    .text_size(px(FONT_CAPTION))
                    .text_color(theme::quiet(cx))
                    .child(tr("overlays.generate.aspect")),
            )
            .child({
                let mut b = Button::new("gen-aspect-16-9")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .label("16:9")
                    .on_click(cx.listener(|page, _, _, _| {
                        page.send_action("aspect", json!({"aspect": "16:9"}), "aspect");
                    }));
                if !is_vertical {
                    b = b.primary();
                }
                b
            })
            .child({
                let mut b = Button::new("gen-aspect-9-16")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .label("9:16")
                    .on_click(cx.listener(|page, _, _, _| {
                        page.send_action("aspect", json!({"aspect": "9:16"}), "aspect");
                    }));
                if is_vertical {
                    b = b.primary();
                }
                b
            });

        let mut col = div().flex().flex_col().gap(px(SPACE_LG)).child(aspect_bar);

        let build_grid = |items: Vec<(usize, Value)>, cx: &mut Context<Self>| -> Div {
            let two_col = self.fit_width >= CARD_BREAKPOINT;
            if two_col {
                let mut rows = div().flex().flex_col().gap(px(SPACE_MD));
                for pair in items.chunks(2) {
                    let mut row = div().flex().gap(px(SPACE_MD));
                    for (idx, item) in pair {
                        row = row.child(self.render_suggestion_card(*idx, item, cx));
                    }
                    if pair.len() == 1 {
                        row = row.child(div().flex_1().min_w(px(260.)));
                    }
                    rows = rows.child(row);
                }
                rows
            } else {
                let mut stack = div().flex().flex_col().gap(px(SPACE_MD));
                for (idx, item) in items {
                    stack = stack.child(self.render_suggestion_card(idx, &item, cx));
                }
                stack
            }
        };

        if !recommended.is_empty() {
            col = col
                .child(
                    div()
                        .text_size(px(FONT_SECTION_TITLE))
                        .line_height(px(LINE_SECTION_TITLE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::strong(cx))
                        .child(tr("overlays.generate.recommended")),
                )
                .child(build_grid(recommended, cx));
        }
        if !rest.is_empty() {
            col = col
                .child(
                    div()
                        .text_size(px(FONT_SECTION_TITLE))
                        .line_height(px(LINE_SECTION_TITLE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::strong(cx))
                        .child(tr("overlays.generate.all_types")),
                )
                .child(build_grid(rest, cx));
        }
        col.into_any_element()
    }

    fn render_step_customize(&self, cx: &mut Context<Self>) -> AnyElement {
        let layout = &self.model["layout"];
        let width = layout["width"].as_u64().unwrap_or(1920);
        let height = layout["height"].as_u64().unwrap_or(1080);
        let is_vertical = height > width;
        let align = layout["align"].as_str().unwrap_or("left");
        let solid = self.model["solidBackground"] == true;
        let opacity = self.model["surfaceOpacity"].as_f64().unwrap_or(78.0) as u64;

        let mut sample_bar = div().flex().flex_wrap().gap(px(SPACE_SM));
        for (i, sample) in self.model["preview"]["samples"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let sid = sample["id"].as_str().unwrap_or("default").to_owned();
            let label = sample["label"].as_str().unwrap_or_default().to_owned();
            let active = self.model["preview"]["sampleId"].as_str() == Some(sid.as_str());
            let mut b = Button::new(("gen-sample", i))
                .small()
                .h(px(CONTROL_HEIGHT))
                .label(label)
                .on_click(cx.listener(move |page, _, _, _| {
                    page.send_action("test", json!({"sampleId": sid}), "test");
                }));
            if active {
                b = b.primary();
            }
            sample_bar = sample_bar.child(b);
        }
        sample_bar = sample_bar.child(
            Button::new("gen-sample-reset")
                .small()
                .h(px(CONTROL_HEIGHT))
                .ghost()
                .icon(Icon::empty().path("icons/rotate-ccw.svg").size(px(13.)))
                .label(tr("overlays.generate.reset_sample"))
                .on_click(cx.listener(|page, _, _, _| {
                    page.send_action("reset_sample", json!({}), "test");
                })),
        );

        // A page shows where its widgets sit; the made-up alert and chat samples are for one widget.
        let page = self.model["type"] == "page";
        let stage = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .child(self.sample_preview(cx))
            .when(!page, |stage| stage.child(sample_bar))
            .child(super::page::guide(tr("overlays.generate.preview_note"), cx));

        let mut inspector = div()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .p(px(SPACE_LG))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::row_border(cx))
            .bg(theme::row_surface(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_XS))
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .text_color(theme::quiet(cx))
                            .child(tr("dialogs.name")),
                    )
                    .child(Input::new(&self.name_input).small()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(SPACE_SM))
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .text_color(theme::quiet(cx))
                            .child(format!("{width} x {height}")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(SPACE_XS))
                            .child({
                                let mut b = Button::new("gen-cust-16-9")
                                    .small()
                                    .h(px(CONTROL_HEIGHT))
                                    .label("16:9")
                                    .on_click(cx.listener(|page, _, _, _| {
                                        page.send_action("aspect", json!({"aspect": "16:9"}), "aspect");
                                    }));
                                if !is_vertical {
                                    b = b.primary();
                                }
                                b
                            })
                            .child({
                                let mut b = Button::new("gen-cust-9-16")
                                    .small()
                                    .h(px(CONTROL_HEIGHT))
                                    .label("9:16")
                                    .on_click(cx.listener(|page, _, _, _| {
                                        page.send_action("aspect", json!({"aspect": "9:16"}), "aspect");
                                    }));
                                if is_vertical {
                                    b = b.primary();
                                }
                                b
                            }),
                    ),
            )
            .when(self.model["type"] == "page", |inspector| {
                inspector.child(self.widget_switches(cx))
            })
            .child(
                Switch::new("gen-solid-bg")
                    .checked(solid)
                    .label(tr("overlays.generate.solid_bg"))
                    .on_click(cx.listener(|page, on: &bool, _, _| {
                        page.send_action("patch", json!({"changes": {"solidBackground": *on}}), "patch");
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(SPACE_SM))
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .text_color(theme::quiet(cx))
                            .child(format!("{}: {opacity}%", tr("overlays.generate.opacity"))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(SPACE_XS))
                            .children([60u64, 80, 100].into_iter().map(|pct| {
                                let mut b = Button::new(("gen-op", pct as usize))
                                    .small()
                                    .h(px(CONTROL_HEIGHT))
                                    .label(format!("{pct}%"))
                                    .on_click(cx.listener(move |page, _, _, _| {
                                        page.send_action("patch", json!({"changes": {"surfaceOpacity": pct}}), "patch");
                                    }));
                                if opacity.abs_diff(pct) <= 4 {
                                    b = b.primary();
                                }
                                b
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(SPACE_SM))
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .text_color(theme::quiet(cx))
                            .child(tr("overlays.generate.align")),
                    )
                    .child(div().flex().gap(px(SPACE_XS)).children(
                        ["left", "center", "right"].into_iter().enumerate().map(|(i, a)| {
                            let target = a.to_owned();
                            let mut b = Button::new(("gen-align", i))
                                .small()
                                .h(px(CONTROL_HEIGHT))
                                .label(a)
                                .on_click(cx.listener(move |page, _, _, _| {
                                    page.send_action(
                                        "patch",
                                        json!({"changes": {"layout": {"align": target}}}),
                                        "patch",
                                    );
                                }));
                            if align == a {
                                b = b.primary();
                            }
                            b
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(SPACE_SM))
                    .pt(px(SPACE_SM))
                    .border_t_1()
                    .border_color(theme::row_border(cx))
                    .child(
                        Button::new("gen-export")
                            .small()
                            .h(px(CONTROL_HEIGHT))
                            .icon(Icon::empty().path("icons/upload.svg").size(px(13.)))
                            .label(tr("btn.export"))
                            .on_click(cx.listener(|page, _, _, _| {
                                page.send_action("export", json!({}), "export");
                            })),
                    )
                    .when(
                        self.model["actions"]
                            .as_array()
                            .is_some_and(|actions| actions.iter().any(|a| a["id"] == "prepare_ai")),
                        |row| {
                            row.child(
                                Button::new("gen-customize-ai")
                                    .small()
                                    .h(px(CONTROL_HEIGHT))
                                    .icon(Icon::empty().path("icons/sparkles.svg").size(px(13.)))
                                    .label(tr("overlays.generate.ai"))
                                    .on_click(cx.listener(|page, _, _, _| {
                                        page.send_action("prepare_ai", json!({}), "prepare_ai");
                                    })),
                            )
                        },
                    ),
            );

        if self.fit_width >= STAGE_BREAKPOINT {
            inspector = inspector.w(px(360.)).flex_shrink_0();
            div()
                .flex()
                .items_start()
                .gap(px(SPACE_LG))
                .child(stage)
                .child(inspector)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_LG))
                .child(stage)
                .child(inspector)
                .into_any_element()
        }
    }
}

impl Render for OverlayGeneratorPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let step = self.model["step"].as_str().unwrap_or("colors");
        let has_type = self.model["type"].is_string();
        let back = Button::new("gen-back-top")
            .small()
            .ghost()
            .icon(Icon::empty().path("icons/arrow-left.svg").size(px(13.)))
            .label(tr("overlays.back"))
            .on_click(cx.listener(|page, _, window, cx| page.confirm_cancel(window, cx)));

        let header = super::page::header(Some("sparkles"), tr("overlays.generate").to_owned(), None, cx);

        let body = match step {
            "type" => self.render_step_type(cx),
            "customize" => self.render_step_customize(cx),
            _ => self.render_step_colors(window, cx),
        };

        let mut footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(SPACE_SM))
            .pt(px(SPACE_SM))
            .pr(px(56.))
            .border_t_1()
            .border_color(theme::row_border(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(
                        Button::new("gen-cancel")
                            .h(px(CONTROL_HEIGHT))
                            .label(tr("dialogs.cancel"))
                            .on_click(cx.listener(|page, _, window, cx| page.confirm_cancel(window, cx))),
                    )
                    .when(step != "colors", |row| {
                        row.child(
                            Button::new("gen-prev")
                                .h(px(CONTROL_HEIGHT))
                                .icon(Icon::empty().path("icons/arrow-left.svg").size(px(13.)))
                                .label(tr("overlays.generate.prev"))
                                .on_click(cx.listener(|page, _, window, cx| page.leave(window, cx))),
                        )
                    }),
            );

        footer = match step {
            "colors" => footer.child(
                Button::new("gen-next-type")
                    .h(px(CONTROL_HEIGHT))
                    .primary()
                    .icon(Icon::empty().path("icons/arrow-right.svg").size(px(13.)))
                    .label(tr("overlays.generate.next"))
                    .on_click(cx.listener(|page, _, _, _| {
                        page.send_action("step", json!({"step": "type"}), "step");
                    })),
            ),
            "type" => footer.child(
                Button::new("gen-next-customize")
                    .h(px(CONTROL_HEIGHT))
                    .primary()
                    .disabled(!has_type)
                    .icon(Icon::empty().path("icons/arrow-right.svg").size(px(13.)))
                    .label(tr("overlays.generate.next"))
                    .on_click(cx.listener(|page, _, _, _| {
                        page.send_action("step", json!({"step": "customize"}), "step");
                    })),
            ),
            _ => footer.child(
                Button::new("gen-create")
                    .h(px(CONTROL_HEIGHT))
                    .primary()
                    .disabled(!has_type || self.pending_create)
                    .icon(Icon::empty().path("icons/check.svg").size(px(13.)))
                    .label(tr("overlays.generate.create"))
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.pending_create = true;
                        let req_id = format!("gen-create-{}", page.model["rev"]);
                        page.send_action("create", json!({"requestId": req_id}), "create");
                        cx.notify();
                    })),
            ),
        };

        div()
            .id("overlay-generator-page")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !window.has_active_dialog(cx) {
                    cx.stop_propagation();
                    page.leave(window, cx);
                }
            }))
            .child(div().flex().child(back))
            .child(header)
            .child(self.step_bar(window, cx))
            .child(
                div()
                    .id("overlay-generator-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(body),
            )
            .child(footer)
    }
}
