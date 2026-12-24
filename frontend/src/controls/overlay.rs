//! An overlay's own page, opened from the Overlays list: Back to the list, its toolbar, the preview and
//! its tabs (Settings, Test, Media, Live, Alerts for an alert box, Code). The core gives the model (the
//! `overlay` of the Overlays read); every change is a core request, as everywhere else.
use super::form::Form;
use super::moving;
use super::page::{foldable, label_width, title_room};
use crate::i18n::tr;
use crate::send;
use crate::theme::{self, CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS};
use gpui_kit::base::ElementExt;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{InputEvent, Textarea, TextareaState},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    scroll::ScrollableElement,
    switch::Switch,
    ActiveTheme, Disableable, Icon, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// What the page asks of the window around it.
pub enum OverlayEvent {
    /// Back to the list.
    Back,
    /// Another tab: the next read brings its body.
    Tab(String),
    /// Another file selected inside the Code tab.
    CodeFile(String),
    /// Open another overlay row (for example after duplicating).
    Open(String),
}

/// From this width of content on, the preview sits beside the tabs; under it, above them.
const WIDE: f32 = 960.;

pub struct OverlayPage {
    model: Value,
    route: String,
    /// The tab's form (Settings, Code), kept while the tab and its kind stay the same.
    form: Option<Entity<Form>>,
    form_kind: String,
    /// Each change of the settings form goes to the preview as a draft.
    _form_edits: Option<Subscription>,
    _other_edits: Option<Subscription>,
    /// The page's width inside the window's frame, as the window gives it: the toolbar folds to fit.
    fit_width: f32,
    /// A form asked by a toolbar button (Add to OBS, Export), shown as a dialog.
    dialog: Option<Entity<Form>>,
    focus: FocusHandle,
    /// The live preview: the overlay it was started for, what is behind it, and the newest picture.
    preview_key: String,
    background: &'static str,
    frame: moving::Newest,
    frame_size: (f32, f32),
    frame_seq: u64,
    frame_pending: bool,
    frame_again: bool,
    /// Pixels to a point, and whether another program is in front, as of the last picture.
    density: f32,
    away: bool,
    /// OBS is falling behind, so the pictures come slower.
    strained: bool,
    preview_note: String,
    /// Where the picture is drawn, for turning a click into the page's own coordinates.
    preview_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Drawn at its own size (scrolling) instead of fitted.
    actual_size: bool,
    /// How far the picture at its own size is scrolled.
    preview_scroll: ScrollHandle,
    /// Your scene: a picture of OBS's program scene behind a see-through page.
    scene: Option<Arc<RenderImage>>,
    scene_seq: u64,
    dim: bool,
    connection: String,
    ready: bool,
    reloading: bool,
    testing: bool,
    enable_after_save: bool,
    description_dirty: bool,
    settings: Option<Entity<Form>>,
    draft_pending: usize,
    draft_invalid: bool,
    /// The whole draft is being saved (Save of the draft bar off the Settings tab): its answer is awaited.
    saving: bool,
    /// Back once the save asked for by Leave, Save has worked; on an error the page stays.
    leaving: bool,
    /// Inline code editor for the Code tab (HTML / CSS / JS).
    code_input: Option<Entity<TextareaState>>,
    code_file: String,
    code_syncing: bool,
    _code_edits: Option<Subscription>,
    code_saving: bool,
}

/// What can be behind the preview: see-through (a checkerboard), dark, light, or the OBS scene.
const BACKGROUNDS: [(&str, &str); 4] = [
    ("transparent", "overlays.preview.see_through"),
    ("#1f1f23", "overlays.preview.dark"),
    ("#f4f4f5", "overlays.preview.light"),
    ("scene", "overlays.preview.scene"),
];

/// The settings form's changes as a draft: a field put back as it was is sent too, with the form's
/// first value, so the draft drops it. `sent` holds the fields the draft was last given.
fn draft_changes(mut changes: Vec<Value>, fields: &Value, sent: &mut std::collections::BTreeSet<u64>) -> Vec<Value> {
    let now: std::collections::BTreeSet<u64> = changes.iter().filter_map(|c| c["field"].as_u64()).collect();
    for at in sent.difference(&now) {
        changes.push(json!({"field": at, "value": fields[*at as usize]["value"]}));
    }
    *sent = now;
    changes
}

/// A model value as text: a string as it is, anything else as JSON (nothing for null).
fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The checkerboard's squares, the light ones over the dark stage.
const CHECKER: f32 = 16.;

/// Set while the window takes a picture of itself (the dev `ui shot`): OBS's still of the scene is left
/// out of the preview, so a picture of the window never holds what OBS shows.
pub static WINDOW_SHOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the preview draws OBS's still behind the page.
fn shows_scene(background: &str) -> bool {
    background == "scene" && !WINDOW_SHOT.load(std::sync::atomic::Ordering::Relaxed)
}

/// The light squares of a checkerboard over `bounds`, the first one dark, to the very edges (the
/// stage clips the last row and column).
pub(super) fn light_squares(bounds: Bounds<Pixels>, cell: f32) -> Vec<Bounds<Pixels>> {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    if cell <= 0. || width <= 0. || height <= 0. {
        return Vec::new();
    }
    let (columns, rows) = ((width / cell).ceil() as usize, (height / cell).ceil() as usize);
    let mut squares = Vec::with_capacity(columns * rows / 2 + 1);
    for row in 0..rows {
        let y = row as f32 * cell;
        let h = (height - y).min(cell);
        for column in (0..columns).filter(|column| (row + column) % 2 == 1) {
            let x = column as f32 * cell;
            let w = (width - x).min(cell);
            squares.push(Bounds::new(
                point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                size(px(w), px(h)),
            ));
        }
    }
    squares
}

/// Where a point of the window falls on the overlay page, in the page's own pixels: the picture
/// (`page` wide and high) is fitted in the middle of `stage`, or drawn at its own size from the
/// stage's corner and scrolled by `scroll` (0 or less, as the toolkit counts it). Nothing when the
/// point is off the picture or a size is not known yet.
fn page_point(
    at: Point<Pixels>,
    stage: Bounds<Pixels>,
    page: (f32, f32),
    actual: bool,
    scroll: Point<Pixels>,
) -> Option<(f32, f32)> {
    let (bw, bh) = (f32::from(stage.size.width), f32::from(stage.size.height));
    let (pw, ph) = page;
    if bw <= 0. || bh <= 0. || pw <= 0. || ph <= 0. {
        return None;
    }
    let (scale, ox, oy) = if actual {
        (1., f32::from(scroll.x), f32::from(scroll.y))
    } else {
        let scale = (bw / pw).min(bh / ph);
        (scale, (bw - pw * scale) / 2., (bh - ph * scale) / 2.)
    };
    let x = (f32::from(at.x) - f32::from(stage.origin.x) - ox) / scale;
    let y = (f32::from(at.y) - f32::from(stage.origin.y) - oy) / scale;
    (x >= 0. && y >= 0. && x <= pw && y <= ph).then_some((x, y))
}

/// Bytes from base64 (the picture comes in JSON).
pub(super) fn base64(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for v in text.bytes().filter_map(value) {
        buffer = (buffer << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

impl Drop for OverlayPage {
    fn drop(&mut self) {
        // Leaving the page closes the preview's browser.
        if !self.preview_key.is_empty() {
            send(json!({"request": "StreamerzPreview", "op": "stop", "id": "preview-stop"}));
        }
    }
}

impl EventEmitter<OverlayEvent> for OverlayPage {}

impl OverlayPage {
    pub fn new(model: Value, route: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_release(|page, cx| page.frame.let_go(cx)).detach();
        let mut page = Self {
            model: Value::Null,
            route,
            form: None,
            form_kind: String::new(),
            _form_edits: None,
            _other_edits: None,
            fit_width: 0.,
            dialog: None,
            focus: cx.focus_handle(),
            preview_key: String::new(),
            background: "transparent",
            frame: Default::default(),
            frame_size: (0., 0.),
            frame_seq: 0,
            frame_pending: false,
            frame_again: false,
            density: 1.,
            away: false,
            strained: false,
            preview_note: tr("overlays.preview.starting").to_owned(),
            preview_bounds: Rc::new(Cell::new(Bounds::default())),
            actual_size: false,
            preview_scroll: ScrollHandle::new(),
            scene: None,
            scene_seq: 0,
            dim: false,
            connection: String::new(),
            ready: false,
            reloading: false,
            testing: false,
            enable_after_save: false,
            description_dirty: false,
            settings: None,
            draft_pending: 0,
            draft_invalid: false,
            saving: false,
            leaving: false,
            code_input: None,
            code_file: String::new(),
            code_syncing: false,
            _code_edits: None,
            code_saving: false,
        };
        page.update_model(model, window, cx);
        page
    }

    /// The overlay's id (`<group>:<file>`).
    pub fn id(&self) -> &str {
        self.model["id"].as_str().unwrap_or_default()
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    /// The window gives the page's width on every frame: the same width again does nothing.
    pub fn set_fit(&mut self, width: f32, cx: &mut Context<Self>) {
        if width != self.fit_width {
            self.fit_width = width;
            cx.notify();
        }
    }

    pub fn update_model(&mut self, model: Value, window: &mut Window, cx: &mut Context<Self>) {
        let form = model["sections"]
            .as_array()
            .and_then(|sections| sections.iter().find(|s| s["form"].is_object()))
            .map_or(&Value::Null, |s| &s["form"]);
        let kind = form["kind"].as_str().unwrap_or_default().to_owned();
        // A form being typed in stays as it is; another tab or overlay brings its own.
        if model["tab"] == "settings" && self.settings.is_some() {
            self.form = self.settings.clone();
            self.form_kind = kind.clone();
        }
        if kind.is_empty() {
            self.form = None;
            self.form_kind.clear();
        } else if kind != self.form_kind
            || self.form.is_none()
            // The live controls follow a change made elsewhere (a dock, an action).
            || (model["tab"] == "live"
                && self.form.as_ref().is_some_and(|f| f.read(cx).differs_from(&form["fields"], cx)))
        {
            let route = format!("{}:save", self.route);
            let mut value = form.clone();
            value["tall"] = true.into();
            let new = cx.new(|cx| Form::new(value, route, window, cx));
            // The settings are drafts as they are changed: the preview shows them before Save.
            let (route, id) = (self.route.clone(), model["id"].clone());
            let edits = match model["tab"].as_str() {
                Some("settings") => {
                    let mut sent = std::collections::BTreeSet::new();
                    self.settings = Some(new.clone());
                    Some(cx.subscribe(&new, move |page, form, _: &super::form::Edited, cx| {
                        let form = form.read(cx);
                        let edits = form.changes(cx);
                        page.description_dirty = edits.iter().any(|c| c["field"] == 0);
                        page.draft_pending += 1;
                        let changes = draft_changes(edits, &form.model["fields"], &mut sent);
                        cx.notify();
                        send(
                            json!({"request": "StreamerzPreview", "op": "draft", "itemId": id, "changes": changes,
                        "id": format!("{route}:draft")}),
                        );
                    }))
                }
                // The live controls: each change is set at once, only the ones that changed since.
                Some("live") => {
                    let mut sent: std::collections::HashMap<u64, Value> = Default::default();
                    Some(cx.subscribe(&new, move |_, form, _: &super::form::Edited, cx| {
                        let changes: Vec<Value> = form
                            .read(cx)
                            .changes(cx)
                            .into_iter()
                            .filter(|c| {
                                let at = c["field"].as_u64().unwrap_or(u64::MAX);
                                sent.get(&at) != Some(&c["value"])
                            })
                            .collect();
                        for c in &changes {
                            sent.insert(c["field"].as_u64().unwrap_or(u64::MAX), c["value"].clone());
                        }
                        if !changes.is_empty() {
                            send(json!({"request": "StreamerzPreview", "op": "controls", "itemId": id,
                                "changes": changes, "id": format!("{route}:controls")}));
                        }
                    }))
                }
                _ => None,
            };
            if model["tab"] == "settings" {
                self._form_edits = edits;
            } else {
                self._other_edits = edits;
            }
            self.form = Some(new);
            self.form_kind = kind;
        }
        if self.background == "scene"
            && (model["snapshot"]["available"] == false
                || !self.connection.is_empty()
                    && !model["snapshot"]["connections"]
                        .as_array()
                        .is_some_and(|connections| connections.iter().any(|c| c["id"] == self.connection)))
        {
            self.connection.clear();
            self.clear_scene(window);
        }
        if model["tab"] == "code" && model["code"].is_object() {
            let selected_file = model["code"]["selectedFile"].as_str().unwrap_or_default().to_owned();
            let text = model["code"]["text"].as_str().unwrap_or_default().to_owned();
            let file_changed = selected_file != self.code_file;
            if self.code_input.is_none() || file_changed {
                let area = cx.new(|cx| TextareaState::new(window, cx).default_value(text.clone()));
                let route = self.route.clone();
                let sub = cx.subscribe_in(&area, window, move |page, area, event: &InputEvent, _, cx| {
                    if page.code_syncing || !matches!(event, InputEvent::Change) {
                        return;
                    }
                    let file_id = page.code_file.clone();
                    if file_id.is_empty() {
                        return;
                    }
                    let next_text = area.read(cx).value().to_string();
                    let base_rev = page.model["code"]["baseRev"].as_str().unwrap_or_default().to_owned();
                    send(json!({
                        "request": "StreamerzCoreAction",
                        "domain": "overlays",
                        "action": "code_draft",
                        "itemId": page.id(),
                        "value": {"fileId": file_id, "text": next_text, "baseRev": base_rev},
                        "id": format!("{route}:code-draft"),
                    }));
                });
                self.code_input = Some(area);
                self._code_edits = Some(sub);
                self.code_file = selected_file;
            } else if let Some(area) = &self.code_input {
                // Keep synced when a restore, revert or undo replaces the buffer from core.
                if area.read(cx).value().as_str() != text && self.model["code"]["text"].as_str() != Some(text.as_str())
                {
                    self.code_syncing = true;
                    area.update(cx, |area, cx| area.set_value(text, window, cx));
                    self.code_syncing = false;
                }
            }
        }
        self.model = model;
        self.start_preview(false);
        cx.notify();
    }

    /// Starts the preview for this overlay (its size and background), unless it already shows it.
    fn start_preview(&mut self, again: bool) {
        let key = format!(
            "{}|{}x{}|{}",
            self.id(),
            self.model["width"],
            self.model["height"],
            self.background
        );
        if key == self.preview_key && !again {
            return;
        }
        self.preview_key = key;
        self.ready = false;
        self.reloading = again;
        // Started again (the server was turned on since): the old reason goes until a new one comes.
        self.preview_note = tr("overlays.preview.starting").to_owned();
        let behind = if self.background == "scene" {
            "transparent"
        } else {
            self.background
        };
        send(
            json!({"request": "StreamerzPreview", "op": if again{"reload"}else{"start"}, "itemId": self.id(),
            "background": behind, "id": format!("{}:preview", self.route)}),
        );
    }

    /// The core has a new picture: ask for it, one request at a time.
    pub fn want_frame(&mut self) {
        if self.frame_pending {
            self.frame_again = true;
            return;
        }
        self.frame_pending = true;
        // No larger than it is drawn here: every pixel is packed by the browser and unpacked again.
        let (width, height) = self.frame_size;
        let room = self.preview_bounds.get().size;
        let scale = if self.actual_size {
            1.
        } else {
            (f32::from(room.width) / width.max(1.)).min(f32::from(room.height) / height.max(1.)) * self.density
        };
        let edge = (width.max(height) * scale).ceil() as u32;
        send(
            json!({"request": "StreamerzPreview", "op": "frame", "have": self.frame_seq, "edge": edge, "away": self.away || self.frame.hidden(),
            "haveScene": self.scene_seq, "id": format!("{}:frame", self.route)}),
        );
    }

    fn take_frame(&mut self, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        self.frame_pending = false;
        let words = |page: &Self| {
            (
                page.strained,
                page.ready,
                page.reloading,
                page.preview_note.clone(),
                page.frame_size,
            )
        };
        let before = (words(self), self.model["snapshot"]["pending"].clone());
        let mut news = false;
        self.density = window.scale_factor();
        self.away = !window.is_window_active();
        self.strained = value["strain"].as_u64().unwrap_or(0) > 0;
        self.ready = value["ready"] == true;
        self.reloading = value["reloading"] == true;
        self.model["snapshot"]["pending"] = value["scenePending"].clone();
        if let Some(error) = value["sceneError"].as_str().filter(|_| self.background == "scene") {
            if let Some(old) = self.scene.take() {
                let _ = window.drop_image(old);
                news = true;
            }
            if self.preview_note != error {
                window.push_notification(error.to_owned(), cx);
            }
            self.preview_note = error.to_owned();
        }
        if let Some(error) = value["error"].as_str().filter(|e| !e.is_empty()) {
            self.preview_note = error.to_owned();
        }
        if let Some(data) = value["data"].as_str() {
            let format = if value["format"] == "png" {
                ImageFormat::Png
            } else {
                ImageFormat::Jpeg
            };
            let image = Image::from_bytes(format, base64(data));
            if let Ok(render) = image.to_image_data(cx.svg_renderer()) {
                // A new picture alone doesn't draw the page again.
                news |= self.frame.show(render, cx);
                self.frame_size = (
                    value["width"].as_f64().unwrap_or(1920.) as f32,
                    value["height"].as_f64().unwrap_or(1080.) as f32,
                );
            }
            self.frame_seq = value["seq"].as_u64().unwrap_or(self.frame_seq);
        }
        if let Some(data) = value["scene"].as_str().filter(|_| self.background == "scene") {
            let image = Image::from_bytes(ImageFormat::Jpeg, base64(data));
            if let Ok(render) = image.to_image_data(cx.svg_renderer()) {
                if let Some(old) = self.scene.replace(render) {
                    let _ = window.drop_image(old);
                }
                news = true;
            }
            self.scene_seq = value["sceneSeq"].as_u64().unwrap_or(self.scene_seq);
        }
        if std::mem::take(&mut self.frame_again) {
            self.want_frame();
        }
        if news || (words(self), self.model["snapshot"]["pending"].clone()) != before {
            cx.notify();
        }
    }

    /// A click, the wheel or a key at a point of the preview, sent to the page at its own coordinates.
    fn send_input(&self, mut event: Value, at: Option<Point<Pixels>>) {
        if let Some(at) = at {
            let Some((x, y)) = page_point(
                at,
                self.preview_bounds.get(),
                self.frame_size,
                self.actual_size,
                self.preview_scroll.offset(),
            ) else {
                return;
            };
            event["x"] = json!(x);
            event["y"] = json!(y);
        }
        send(json!({"request": "StreamerzPreview", "op": "input", "event": event, "id": "preview-input"}));
    }

    /// The core's answer to one of this page's requests; true when the page should be read again.
    pub fn apply(&mut self, operation: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A gift setting's picture picker: its pictures or its reloaded list.
        if let Some((index, what)) = operation.strip_prefix("gallery:").and_then(|rest| rest.split_once(':')) {
            if let (Some(form), Ok(index)) = (&self.form, index.parse()) {
                form.update(cx, |form, cx| form.gallery_reply(index, what, &value, cx));
            }
            return false;
        }
        if let Some((index, what)) = operation
            .strip_prefix("dialog-save:gallery:")
            .and_then(|rest| rest.split_once(':'))
        {
            if let (Some(form), Ok(index)) = (&self.dialog, index.parse()) {
                form.update(cx, |form, cx| form.gallery_reply(index, what, &value, cx));
            }
            return false;
        }
        if let Some(index) = operation.strip_prefix("press:").and_then(|rest| rest.parse().ok()) {
            if let Some(form) = &self.form {
                form.update(cx, |form, cx| form.press_reply(index, &value, window, cx));
            }
            return false;
        }
        if let Some(index) = operation
            .strip_prefix("dialog-save:press:")
            .and_then(|rest| rest.parse().ok())
        {
            if let Some(form) = &self.dialog {
                form.update(cx, |form, cx| form.press_reply(index, &value, window, cx));
            }
            return false;
        }
        if operation == "sample" {
            self.testing = false;
            cx.notify();
        }
        if operation == "draft" {
            self.draft_pending = self.draft_pending.saturating_sub(1);
            self.draft_invalid = crate::error::StreamerzError::from_response(&value).is_some();
            cx.notify();
        }
        if let Some(err) = crate::error::StreamerzError::from_response(&value) {
            if operation == "scene" {
                self.model["snapshot"]["pending"] = false.into();
                cx.notify();
            }
            if operation == "preview" {
                self.reloading = false;
            }
            let saving_settings = operation == "save" && self.saving;
            if operation == "save" {
                self.enable_after_save = false;
            }
            // A save that failed: the page stays, with its draft and the error.
            if matches!(operation, "save" | "draft-save") {
                self.saving = false;
                self.leaving = false;
                cx.notify();
            }
            if operation == "draft" {
                if let Some(form) = &self.settings {
                    form.update(cx, |form, cx| {
                        form.error = Some(err);
                        cx.notify();
                    });
                }
                return false;
            }
            if matches!(operation, "preview" | "frame") {
                self.frame_pending = false;
                self.preview_note = err.description.clone();
                cx.notify();
                return false;
            }
            let form = match operation {
                "save" if saving_settings => self.settings.clone(),
                "save" | "json" => self.form.clone(),
                "dialog-save" | "dialog-save:json" => self.dialog.clone(),
                _ => None,
            };
            match form {
                Some(form) => form.update(cx, |form, cx| {
                    form.pending = false;
                    form.error = Some(err);
                    cx.notify();
                }),
                None => window.push_notification(err.summary_line(), cx),
            }
            return false;
        }
        match operation {
            "frame" => {
                self.take_frame(&value, window, cx);
                false
            }
            "preview" | "controls" | "sample" | "scene" => false,
            "draft" => {
                self.model["draft"] = value["draft"].clone();
                if let Some(form) = &self.settings {
                    form.update(cx, |form, cx| {
                        form.error = None;
                        cx.notify()
                    });
                }
                // A moment typed from now (+15m) shows as the day and time it became.
                if let (Some(form), Some(shown)) = (&self.form, value["shown"].as_object()) {
                    form.update(cx, |form, cx| {
                        for (at, text) in shown {
                            if let (Ok(at), Some(text)) = (at.parse(), text.as_str()) {
                                form.set_text(at, text, window, cx);
                            }
                        }
                    });
                }
                cx.notify();
                false
            }
            "revert" => {
                self.settings = None;
                self.description_dirty = false;
                self.draft_invalid = false;
                // The form goes back to the saved values.
                self.form = None;
                self.form_kind.clear();
                true
            }
            "live" => {
                self.model["live"] = value["live"].clone();
                cx.notify();
                true
            }
            "save" if self.saving => {
                self.settings = None;
                self.description_dirty = false;
                self.draft_invalid = false;
                self.saving = false;
                if self.model["tab"] == "settings" {
                    self.form = None;
                    self.form_kind.clear();
                }
                if std::mem::take(&mut self.enable_after_save) {
                    self.live(true);
                }
                self.saved(cx)
            }
            "save" if self.form_kind.starts_with("overlay:test:") => {
                // Sent: the test form keeps what was typed, for the next one.
                if let Some(form) = &self.form {
                    form.update(cx, |form, cx| {
                        form.pending = false;
                        cx.notify();
                    });
                }
                let message = value["message"].as_str().unwrap_or_else(|| tr("overlays.test.done"));
                window.push_notification(message.to_owned(), cx);
                true
            }
            "save" => {
                // Read again with what was saved: the form is made anew from it.
                self.form = None;
                self.form_kind.clear();
                window.push_notification(tr("overlays.saved").to_owned(), cx);
                self.saved(cx)
            }
            "draft-save" => {
                self.saving = false;
                window.push_notification(tr("overlays.saved").to_owned(), cx);
                self.saved(cx)
            }
            "json" => {
                if let Some(form) = &self.form {
                    form.update(cx, |form, cx| {
                        form.show_json(value["json"].as_str().unwrap_or_default(), window, cx)
                    });
                }
                false
            }
            "act" => {
                if value["values"].is_object() {
                    super::list::show_values(&value["values"], window, cx);
                }
                if let Some(text) = value["copy"].as_str() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
                }
                if let Some(message) = value["message"].as_str() {
                    window.push_notification(message.to_owned(), cx);
                }
                true
            }
            "form" => {
                let title = value["title"].as_str().unwrap_or_default().to_owned();
                let route = format!("{}:dialog-save", self.route);
                let form = cx.new(|cx| Form::new(value, route, window, cx));
                self.dialog = Some(form.clone());
                let owner = cx.entity().downgrade();
                window.open_dialog(cx, move |dialog, window, cx| {
                    let (cancel_form, cancel_owner) = (form.clone(), owner.clone());
                    let (close_form, close_owner) = (form.clone(), owner.clone());
                    super::dialog::shell(dialog, title.clone(), 560., window, cx)
                        .child(super::dialog::body(form.clone()))
                        .footer(form.read(cx).buttons_view())
                        .on_cancel(move |_, _, cx| {
                            if cancel_form.read(cx).pending {
                                return false;
                            }
                            let _ = cancel_owner.update(cx, |page, cx| {
                                if page.dialog.as_ref() == Some(&cancel_form) {
                                    page.dialog = None;
                                }
                                cx.notify();
                            });
                            true
                        })
                        .on_close(move |_, _, cx| {
                            let _ = close_owner.update(cx, |page, _| {
                                if page.dialog.as_ref() == Some(&close_form) {
                                    page.dialog = None;
                                }
                            });
                        })
                });
                false
            }
            "dialog-save:json" => {
                if let Some(form) = &self.dialog {
                    form.update(cx, |form, cx| {
                        form.show_json(value["json"].as_str().unwrap_or_default(), window, cx)
                    });
                }
                false
            }
            "code-draft" => {
                if let Some(count) = value["unsavedCount"].as_u64() {
                    self.model["codeDraft"] = json!(count);
                    self.model["code"]["unsavedCount"] = json!(count);
                }
                self.model["code"]["validationError"] = value["validationError"].clone();
                cx.notify();
                false
            }
            "code-save" => {
                self.code_saving = false;
                if value["state"] == "conflict" {
                    let msg = value["error"]["detail"]
                        .as_str()
                        .unwrap_or_else(|| tr("overlays.code.conflict_detail"));
                    window.push_notification(msg.to_owned(), cx);
                    return true;
                }
                window.push_notification(tr("overlays.saved").to_owned(), cx);
                self.start_preview(true);
                true
            }
            "code-revert" | "code-undo" | "code-redo" | "code-restore" => {
                self.code_file.clear();
                self.code_input = None;
                true
            }
            "dialog-save" => {
                if self.dialog.take().is_some() {
                    window.close_dialog(cx);
                }
                if let Some(message) = value["message"].as_str() {
                    window.push_notification(message.to_owned(), cx);
                }
                if let Some(open_id) = value["open"].as_str().filter(|s| !s.is_empty()) {
                    cx.emit(OverlayEvent::Open(open_id.to_owned()));
                    return false;
                }
                true
            }
            _ => false,
        }
    }

    /// A toolbar or tab button: its form as a dialog, or the operation run on this overlay.
    /// Pictures the core downloaded: a gift setting's picker asks for its own again.
    pub fn images_arrived(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = &self.form {
            form.update(cx, |form, cx| form.images_arrived(cx));
        }
        if let Some(dialog) = &self.dialog {
            dialog.update(cx, |form, cx| form.images_arrived(cx));
        }
    }

    fn press(&self, button: &Value, window: &mut Window, cx: &mut App) {
        if button["id"] == "test" {
            self.sample("test");
            return;
        }
        // A button that asks first (Delete): the question, then the operation.
        if let Some(question) = button["confirm"].as_str() {
            let (question, label) = (
                question.to_owned(),
                button["label"].as_str().unwrap_or_default().to_owned(),
            );
            let danger = button["danger"] == true;
            let request = json!({"request": "StreamerzCoreAction", "domain": "overlays", "table": "overlay",
                "action": button["id"], "itemId": self.id(), "id": format!("{}:act", self.route)});
            super::dialog::confirm(window, cx, label, question, danger, move |_, _| send(request.clone()));
            return;
        }
        if let Some(kind) = button["form"].as_str() {
            send(
                json!({"request": "StreamerzEntityForm", "kind": kind, "itemId": "", "id": format!("{}:form", self.route)}),
            );
            return;
        }
        send(
            json!({"request": "StreamerzCoreAction", "domain": "overlays", "table": "overlay",
            "action": button["id"], "itemId": self.id(), "id": format!("{}:act", self.route)}),
        );
    }

    /// A button of the model with its icon and what it does, still unnamed.
    fn icon_button(&self, id: impl Into<ElementId>, spec: &Value, cx: &mut Context<Self>) -> Button {
        let spec_for_click = spec.clone();
        let icon = spec["icon"].as_str().unwrap_or("circle").to_owned();
        Button::new(id)
            .h(px(CONTROL_HEIGHT))
            .icon(Icon::empty().path(format!("icons/{icon}.svg")).size(px(13.)))
            .on_click(cx.listener(move |page, _, window, cx| page.press(&spec_for_click, window, cx)))
    }

    fn button(&self, id: impl Into<ElementId>, spec: &Value, cx: &mut Context<Self>) -> Button {
        let label = spec["label"].as_str().unwrap_or_default().to_owned();
        let button = self.icon_button(id, spec, cx);
        // A row's lesser buttons are their icon, named on hover (and in the right-click menu).
        if spec["iconOnly"] == true {
            button.tooltip(label.clone()).accessibility_label(label)
        } else {
            button.label(label)
        }
    }

    /// The item's buttons for the title row: with their words, or all folded to their icons when the
    /// title and the words don't fit on it.
    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let specs = self.model["toolbar"].as_array().map(Vec::as_slice).unwrap_or_default();
        let label = |spec: &Value| spec["label"].as_str().unwrap_or_default().to_owned();
        let wanted: f32 = specs.iter().map(|spec| label_width(&label(spec)) + SPACE_SM).sum();
        let title = self.model["title"].as_str().unwrap_or_default();
        let words = title_room(title) + wanted <= self.fit_width;
        let mut bar = div().flex().items_center().gap(px(SPACE_SM));
        let overflow: Vec<_> = specs.iter().filter(|b| b["overflow"] == true).cloned().collect();
        for (index, spec) in specs.iter().enumerate().filter(|(_, b)| b["overflow"] != true) {
            let button = self.icon_button(("overlay-button", index), spec, cx);
            bar = bar.child(foldable(button, label(spec), None, words));
        }
        if !overflow.is_empty() {
            let owner = cx.entity().downgrade();
            let more = Button::new("overlay-more")
                .h(px(CONTROL_HEIGHT))
                .icon(Icon::empty().path("icons/ellipsis.svg"));
            bar = bar.child(
                foldable(more, tr("overlays.preview.more").to_owned(), None, words).dropdown_menu(
                    move |mut menu, _, _| {
                        for spec in &overflow {
                            let (owner, spec) = (owner.clone(), spec.clone());
                            menu = menu.item(
                                PopupMenuItem::new(spec["label"].as_str().unwrap_or_default().to_owned())
                                    .disabled(spec["enabled"] == false)
                                    .icon(
                                        Icon::empty()
                                            .path(format!("icons/{}.svg", spec["icon"].as_str().unwrap_or("circle"))),
                                    )
                                    .on_click(move |_, window, cx| {
                                        let _ = owner.update(cx, |page, cx| page.press(&spec, window, cx));
                                    }),
                            );
                        }
                        menu
                    },
                ),
            );
        }
        bar
    }

    /// The overlay as OBS shows it, live: what the preview browser draws, scaled to fit (or at its own
    /// size), on what is chosen behind it, with clicks, the wheel and keys passed on to the page.
    fn live(&self, on: bool) {
        send(
            json!({"request":"StreamerzPreview","op":"live","on":on,"confirmed":on,"itemId":self.id(),"id":format!("{}:live",self.route)}),
        );
    }
    fn sample(&self, preset: &str) {
        send(
            json!({"request":"StreamerzPreview","op":"test","preset":preset,"itemId":self.id(),"scope":if self.model["live"]==true{"openPages"}else{"preview"},"id":format!("{}:sample",self.route)}),
        );
    }
    fn clear_scene(&mut self, window: &mut Window) {
        if let Some(old) = self.scene.take() {
            let _ = window.drop_image(old);
        }
        send(
            json!({"request":"StreamerzPreview","op":"forget_scene","itemId":self.id(),"id":format!("{}:scene",self.route)}),
        );
        self.model["snapshot"]["pending"] = false.into();
    }
    fn snapshot(&mut self, cx: &mut Context<Self>) {
        if self.model["snapshot"]["pending"] == true {
            return;
        }
        self.model["snapshot"]["pending"] = true.into();
        send(
            json!({"request":"StreamerzPreview","op":"scene","connection":self.connection,"width":self.model["width"],"itemId":self.id(),"id":format!("{}:scene",self.route)}),
        );
        cx.notify();
    }
    fn preview(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let bounds = self.preview_bounds.clone();
        let scene = self.scene.as_ref().filter(|_| shows_scene(self.background));
        let checker = self.background == "transparent" || (self.background == "scene" && scene.is_none());
        let back = cx.theme().table;
        let (dark, light) = theme::preview_checker(cx);
        let page = (
            self.model["width"].as_f64().unwrap_or(1920.) as f32,
            self.model["height"].as_f64().unwrap_or(1080.) as f32,
        );
        let mut stage = div()
            .id("overlay-preview-stage")
            .relative()
            .flex_1()
            .min_h(px(120.))
            .rounded(px(6.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(back)
            .overflow_hidden()
            .child(
                canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            );
        // All layers share one page rectangle, including when panning at native size.
        let mut layers = div().relative().overflow_hidden();
        if checker {
            layers = layers.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        window.paint_quad(fill(bounds, dark));
                        for square in light_squares(bounds, CHECKER) {
                            window.paint_quad(fill(square, light));
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        if let Some(scene) = scene {
            layers = layers.child(
                img(ImageSource::Render(scene.clone()))
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            );
            if self.dim {
                layers = layers.child(div().absolute().size_full().bg(cx.theme().background.opacity(0.5)));
            }
        }
        layers = match &self.frame.image {
            Some(frame) => layers.child(
                img(ImageSource::Render(frame.clone()))
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            ),
            None => layers.child(
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(SPACE_MD))
                    .child(
                        div()
                            .id("overlay-preview-notice")
                            .max_w(px(380.))
                            .px(px(SPACE_MD))
                            .py(px(SPACE_SM))
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_size(px(FONT_BODY))
                            .line_height(px(theme::LINE_BODY))
                            .text_color(theme::strong(cx))
                            .child(self.preview_note.clone()),
                    ),
            ),
        };
        stage = if self.actual_size {
            stage.child(
                div()
                    .id("overlay-preview-scroll")
                    .track_scroll(&self.preview_scroll)
                    .absolute()
                    .size_full()
                    .overflow_scroll()
                    .child(layers.flex_shrink_0().w(px(page.0)).h(px(page.1))),
            )
        } else {
            let measured = self.preview_bounds.get().size;
            let scale = (f32::from(measured.width) / page.0.max(1.)).min(f32::from(measured.height) / page.1.max(1.));
            let owner = cx.entity().downgrade();
            stage
                .flex()
                .items_center()
                .justify_center()
                .on_prepaint(move |bounds, window, cx| {
                    if (f32::from(bounds.size.width - measured.width)).abs() > 3.
                        || (f32::from(bounds.size.height - measured.height)).abs() > 3.
                    {
                        let owner = owner.clone();
                        window.defer(cx, move |_, cx| {
                            let _ = owner.update(cx, |_, cx| cx.notify());
                        });
                    }
                })
                .child(layers.w(px(page.0 * scale)).h(px(page.1 * scale)))
        };
        let stage = stage
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|page, event: &MouseDownEvent, window, cx| {
                    page.focus.focus(window, cx);
                    page.send_input(
                        json!({"type": "mouse", "event": "mousePressed", "button": "left", "clickCount": event.click_count}),
                        Some(event.position),
                    );
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|page, event: &MouseUpEvent, _, _| {
                    page.send_input(
                        json!({"type": "mouse", "event": "mouseReleased", "button": "left", "clickCount": event.click_count}),
                        Some(event.position),
                    );
                }),
            )
            .on_scroll(cx.listener(|page, event: &ScrollEvent, _, _| {
                if page.actual_size {
                    return;
                }
                let delta = event.delta.pixel_delta(px(16.));
                page.send_input(
                    json!({"type": "wheel", "deltaX": -f32::from(delta.x), "deltaY": -f32::from(delta.y)}),
                    Some(event.position),
                );
            }));
        let quick = &self.model["quickTest"];
        let choices = quick["choices"].as_array().cloned().unwrap_or_default();
        let disabled = !self.ready || self.reloading || self.testing || self.draft_pending > 0 || self.draft_invalid;
        let owner = cx.entity().downgrade();
        let live = self.model["live"] == true;
        let scope = if live {
            "overlays.preview.all"
        } else {
            "overlays.preview.only"
        };
        let tip = if live {
            "overlays.preview.all_tip"
        } else {
            "overlays.preview.only_tip"
        };
        let test = div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("preview-test")
                    .primary()
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .icon(Icon::empty().path("icons/play.svg"))
                    .label(tr("overlays.test.short"))
                    .disabled(disabled)
                    .tooltip(if disabled {
                        tr("overlays.preview.unavailable")
                    } else {
                        tr(tip)
                    })
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.testing = true;
                        page.sample("test");
                        cx.notify();
                    })),
            )
            .child(
                Button::new("preview-presets")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .icon(Icon::empty().path("icons/chevron-down.svg"))
                    .disabled(disabled || choices.is_empty())
                    .accessibility_label(tr("overlays.preview.presets"))
                    .tooltip(tr("overlays.preview.presets"))
                    .dropdown_menu(move |mut menu, _, _| {
                        for choice in &choices {
                            let owner = owner.clone();
                            let preset = choice["id"].as_str().unwrap_or_default().to_owned();
                            menu = menu.item(
                                PopupMenuItem::new(choice["label"].as_str().unwrap_or_default().to_owned()).on_click(
                                    move |_, _, cx| {
                                        let _ = owner.update(cx, |page, cx| {
                                            page.testing = true;
                                            page.sample(&preset);
                                            cx.notify();
                                        });
                                    },
                                ),
                            );
                        }
                        menu
                    }),
            )
            .child(
                div()
                    .id("preview-scope")
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(FONT_CAPTION))
                    .text_color(theme::quiet(cx))
                    .when(live, |b| b.child(Icon::empty().path("icons/radio.svg").size_3()))
                    .child(tr(if self.strained {
                        "overlays.preview.strain"
                    } else {
                        scope
                    }))
                    .tooltip(super::tip::tip(tr(tip), super::tip::on_page(window, cx))),
            );
        let owner = cx.entity().downgrade();
        let (background, dim, obs) = (self.background, self.dim, self.model["snapshot"]["available"] == true);
        let backdrop = BACKGROUNDS
            .iter()
            .find(|b| b.0 == background)
            .map_or("overlays.preview.backdrop", |b| b.1);
        let room = if self.fit_width >= WIDE {
            (self.fit_width - SPACE_MD) * 0.6
        } else {
            self.fit_width
        };
        let connections = self.model["snapshot"]["connections"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let selected = self.connection.clone();
        let connection_name = connections
            .iter()
            .find(|c| c["id"] == selected)
            .or_else(|| connections.first())
            .and_then(|c| c["name"].as_str())
            .unwrap_or_default();
        let scene_tip = if obs {
            format!("{} {}", connection_name, tr("overlays.preview.scene_tip"))
        } else {
            tr("overlays.preview.no_obs").to_owned()
        };
        let menu = Button::new("preview-backdrop")
            .small()
            .h(px(CONTROL_HEIGHT))
            .icon(Icon::empty().path("icons/chevron-down.svg"))
            .when(room > 510. || background == "scene", |b| b.label(tr(backdrop)))
            .accessibility_label(tr(backdrop))
            .tooltip(scene_tip)
            .dropdown_menu(move |mut menu, _, _| {
                for (color, label) in BACKGROUNDS {
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(tr(label))
                            .checked(background == color)
                            .disabled(color == "scene" && !obs)
                            .on_click(move |_, window, cx| {
                                let _ = owner.update(cx, |page, cx| {
                                    if page.background == "scene" && color != "scene" {
                                        page.clear_scene(window);
                                    }
                                    page.background = color;
                                    page.start_preview(false);
                                    if color == "scene" {
                                        page.snapshot(cx);
                                    }
                                    cx.notify();
                                });
                            }),
                    );
                }
                if background == "scene" && connections.len() > 1 {
                    for connection in &connections {
                        let id = connection["id"].as_str().unwrap_or_default().to_owned();
                        let label = connection["name"].as_str().unwrap_or_default().to_owned();
                        let owner = owner.clone();
                        menu = menu.item(PopupMenuItem::new(label).checked(selected == id).on_click(
                            move |_, window, cx| {
                                let _ = owner.update(cx, |page, cx| {
                                    page.clear_scene(window);
                                    page.connection = id.clone();
                                    page.snapshot(cx);
                                });
                            },
                        ));
                    }
                }
                if background == "scene" {
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(tr("overlays.preview.dim_scene"))
                            .checked(dim)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |page, cx| {
                                    page.dim = !page.dim;
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            });
        let dims = crate::i18n::trf(
            "overlays.preview.dimensions",
            &[
                ("width", &self.model["width"].to_string()),
                ("height", &self.model["height"].to_string()),
            ],
        );
        let owner = cx.entity().downgrade();
        let zoom = super::tabs::bar(
            &json!({"selected":if self.actual_size{"actual"}else{"fit"},"options":[{"id":"fit","label":tr("overlays.preview.fit")},{"id":"actual","label":tr("overlays.preview.actual")}]}),
            window,
            cx,
            move |id, _, cx| {
                let _ = owner.update(cx, |page, cx| {
                    page.actual_size = id == "actual";
                    cx.notify();
                });
            },
        );
        let view = div()
            .flex()
            .items_center()
            .gap_1()
            .child(menu)
            .when(background == "scene", |b| {
                b.child(
                    Button::new("refresh-scene")
                        .small()
                        .ghost()
                        .icon(Icon::empty().path("icons/camera.svg"))
                        .tooltip(tr("overlays.preview.refresh_scene"))
                        .accessibility_label(tr("overlays.preview.refresh_scene"))
                        .disabled(!obs || self.model["snapshot"]["pending"] == true)
                        .on_click(cx.listener(|page, _, _, cx| page.snapshot(cx))),
                )
            })
            .when(room > 625., |b| {
                b.child(
                    div()
                        .text_size(px(FONT_CAPTION))
                        .text_color(theme::quiet(cx))
                        .child(dims.clone()),
                )
            })
            .child(
                div()
                    .id("zoom")
                    .tooltip(super::tip::tip(dims, super::tip::on_page(window, cx)))
                    .child(zoom),
            )
            .child(
                Button::new("preview-reload")
                    .small()
                    .ghost()
                    .icon(Icon::empty().path("icons/refresh-cw.svg"))
                    .tooltip(tr("overlays.preview.reload"))
                    .accessibility_label(tr("overlays.preview.reload"))
                    .disabled(self.reloading)
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.start_preview(true);
                        cx.notify();
                    })),
            );
        let tools = div()
            .flex()
            .items_center()
            .flex_wrap()
            .justify_between()
            .gap(px(SPACE_SM))
            .child(test)
            .child(view);
        div()
            .id("overlay-preview")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .child(stage)
            .child(tools)
    }

    /// The tab's form (the first section with one), with Edit JSON and its own Save (or Send).
    fn form_block(&self, section: &Value, form: &Entity<Form>, cx: &mut Context<Self>) -> AnyElement {
        if section["form"]["fields"].as_array().is_some_and(|f| f.is_empty()) {
            return super::page::guide(section["form"]["empty"].as_str().unwrap_or_default(), cx).into_any_element();
        }
        // The live controls are set as they change: no Save.
        if form.read(cx).model["live"] == true || self.model["tab"] == "settings" {
            return div().child(form.clone()).into_any_element();
        }
        let pending = form.read(cx).pending;
        let label = form.read(cx).model["okLabel"]
            .as_str()
            .map_or_else(|| tr("btn.save").to_owned(), str::to_owned);
        let (form_for_save, form_for_json) = (form.clone(), form.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(form.clone())
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(SPACE_SM))
                    .when(form.read(cx).model["json"] != false, |row| {
                        row.child(
                            Button::new("overlay-form-json")
                                .h(px(CONTROL_HEIGHT))
                                .ghost()
                                .icon(Icon::empty().path("icons/braces.svg"))
                                .label(tr("btn.edit_json"))
                                .disabled(pending)
                                .on_click(move |_, _, cx| form_for_json.update(cx, |form, cx| form.submit(true, cx))),
                        )
                    })
                    .child(
                        Button::new("overlay-form-save")
                            .h(px(CONTROL_HEIGHT))
                            .primary()
                            .label(label)
                            .disabled(pending)
                            .on_click(move |_, _, cx| form_for_save.update(cx, |form, cx| form.submit(false, cx))),
                    ),
            )
            .into_any_element()
    }

    /// A line of a section's list: what it is, a quiet detail, and its button.
    fn row(&self, at: usize, row: &Value, cx: &mut Context<Self>) -> AnyElement {
        let mut buttons = div().flex().flex_wrap().justify_end().gap(px(SPACE_XS)).flex_shrink_0();
        // Ids by row and place, so a row with many buttons never shares one with the next row.
        let id = |n: usize| ElementId::from(SharedString::from(format!("overlay-row-{at}-button-{n}")));
        if row["button"].is_object() {
            buttons = buttons.child(self.button(id(0), &row["button"], cx).small());
        }
        for (n, spec) in row["buttons"].as_array().into_iter().flatten().enumerate() {
            buttons = buttons.child(self.button(id(n + 1), spec, cx).small());
        }
        // A picture of the file, else its kind's icon.
        let lead = match row["picture"].as_str() {
            Some(path) => Some(
                img(std::path::PathBuf::from(path))
                    .size(px(40.))
                    .rounded(px(4.))
                    .object_fit(ObjectFit::Contain)
                    .flex_shrink_0()
                    .into_any_element(),
            ),
            None => row["icon"].as_str().map(|icon| {
                div()
                    .size(px(40.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::empty()
                            .path(format!("icons/{icon}.svg"))
                            .size_5()
                            .text_color(theme::icon_tone(cx)),
                    )
                    .into_any_element()
            }),
        };
        // The right-click menu has the row's buttons.
        let specs: Vec<Value> = row["button"]
            .as_object()
            .map(|_| row["button"].clone())
            .into_iter()
            .chain(row["buttons"].as_array().cloned().unwrap_or_default())
            .collect();
        let owner = cx.entity().downgrade();
        div()
            .id(("overlay-row", at))
            .context_menu(move |mut menu, _, _| {
                for spec in &specs {
                    let (spec, owner) = (spec.clone(), owner.clone());
                    let icon = spec["icon"].as_str().unwrap_or("circle").to_owned();
                    menu = menu.item(
                        PopupMenuItem::new(spec["label"].as_str().unwrap_or_default().to_owned())
                            .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                            .on_click(move |_, window, cx| {
                                let _ = owner.update(cx, |page, cx| page.press(&spec, window, cx));
                            }),
                    );
                }
                menu
            })
            .flex()
            .items_center()
            .justify_between()
            .gap(px(SPACE_SM))
            .px(px(SPACE_SM))
            .min_h(px(CONTROL_HEIGHT))
            .rounded(px(4.))
            .bg(theme::row_surface(cx))
            .py(px(SPACE_XS))
            .children(lead)
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(FONT_BODY))
                            .text_color(theme::strong(cx))
                            .child(text_of(&row["text"])),
                    )
                    .when(!text_of(&row["detail"]).is_empty(), |col| {
                        col.child(
                            div()
                                .truncate()
                                .text_size(px(FONT_CAPTION))
                                .text_color(theme::quiet(cx))
                                .child(text_of(&row["detail"])),
                        )
                    }),
            )
            .child(buttons)
            .into_any_element()
    }

    /// Inline HTML / CSS / JS code editor and bounded Undo/Redo history panel for the Code tab.
    fn code_editor_block(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let code = self.model.get("code").filter(|v| v.is_object())?;
        let files = code["files"].as_array().map(Vec::as_slice).unwrap_or_default();
        let selected = code["selectedFile"].as_str().unwrap_or_default();
        let protected = code["protected"] == true;
        let conflict = code["conflict"] == true;
        let unsaved = code["unsavedCount"].as_u64().unwrap_or(0);
        let open_pages = code["openPages"].as_u64().unwrap_or(0);
        let can_undo = code["canUndo"] == true;
        let can_redo = code["canRedo"] == true;
        let history_count = code["history"].as_array().map_or(0, Vec::len);

        let mut file_bar = div().flex().flex_wrap().items_center().gap(px(SPACE_XS));
        for (idx, file) in files.iter().enumerate() {
            let name = file["name"].as_str().unwrap_or_default().to_owned();
            let dirty = file["dirty"] == true;
            let active = name == selected;
            let pick_name = name.clone();
            let label = if dirty { format!("{name} *") } else { name };
            let mut b = Button::new(("code-file", idx))
                .small()
                .h(px(CONTROL_HEIGHT))
                .icon(Icon::empty().path("icons/file-code.svg").size(px(13.)))
                .label(label)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(OverlayEvent::CodeFile(pick_name.clone()));
                }));
            if active {
                b = b.primary();
            } else {
                b = b.ghost();
            }
            file_bar = file_bar.child(b);
        }

        let history_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_XS))
            .child(
                Button::new("code-undo")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .ghost()
                    .disabled(protected || !can_undo)
                    .icon(Icon::empty().path("icons/rotate-ccw.svg").size(px(13.)))
                    .tooltip(tr("btn.undo"))
                    .accessibility_label(tr("btn.undo"))
                    .on_click(cx.listener(|page, _, _, _| {
                        send(json!({
                            "request": "StreamerzCoreAction",
                            "domain": "overlays",
                            "action": "undo_code",
                            "itemId": page.id(),
                            "value": {"apply": false},
                            "id": format!("{}:code-undo", page.route),
                        }));
                    })),
            )
            .child(
                Button::new("code-redo")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .ghost()
                    .disabled(protected || !can_redo)
                    .icon(Icon::empty().path("icons/rotate-cw.svg").size(px(13.)))
                    .tooltip(tr("overlays.code.redo"))
                    .accessibility_label(tr("overlays.code.redo"))
                    .on_click(cx.listener(|page, _, _, _| {
                        send(json!({
                            "request": "StreamerzCoreAction",
                            "domain": "overlays",
                            "action": "redo_code",
                            "itemId": page.id(),
                            "value": {"apply": false},
                            "id": format!("{}:code-redo", page.route),
                        }));
                    })),
            )
            .child(
                Button::new("code-history")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .ghost()
                    .icon(Icon::empty().path("icons/history.svg").size(px(13.)))
                    .label(if history_count > 0 {
                        format!("{} ({history_count})", tr("overlays.code.history"))
                    } else {
                        tr("overlays.code.history").to_owned()
                    })
                    .on_click(cx.listener(|page, _, window, cx| page.open_code_history(window, cx))),
            );

        let mut col = div().flex().flex_col().gap(px(SPACE_SM)).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(SPACE_SM))
                .child(file_bar)
                .child(history_bar),
        );

        if protected {
            col = col.child(super::notice::info(tr("overlays.code.protected"), cx));
        }
        if conflict {
            col = col.child(super::notice::info(tr("overlays.code.conflict_detail"), cx));
        }
        if let Some(err) = code.get("validationError").filter(|v| v.is_object()) {
            let line = err["line"].as_u64().unwrap_or(1);
            let col_num = err["column"].as_u64().unwrap_or(1);
            let msg = err["message"].as_str().unwrap_or("Syntax error");
            let formatted = format!("{selected}:{line}:{col_num}: {msg}");
            col = col.child(super::notice::error(
                &crate::error::StreamerzError::from_message(&formatted),
                cx,
            ));
        }

        if let Some(area) = &self.code_input {
            let editor = Textarea::new(area)
                .appearance(false)
                .aria_label(selected.to_owned())
                .h(px(280.))
                .font_family(cx.theme().mono_font_family.clone())
                .disabled(protected || self.code_saving);
            col = col.child(
                div()
                    .w_full()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(cx.theme().input)
                    .bg(cx.theme().background)
                    .p(px(SPACE_XS))
                    .child(editor),
            );
        }

        let base_rev = code["baseRev"].as_str().unwrap_or_default().to_owned();
        let status_label = if unsaved > 0 {
            crate::i18n::trf("overlays.draft.count", &[("count", &unsaved.to_string())])
        } else {
            tr("overlays.code.saved").to_owned()
        };
        let footer = div()
            .w_full()
            .pt(px(SPACE_SM))
            .border_t_1()
            .border_color(cx.theme().border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(SPACE_SM))
            .child(
                div()
                    .text_size(px(FONT_CAPTION))
                    .text_color(if unsaved > 0 {
                        theme::strong(cx)
                    } else {
                        theme::quiet(cx)
                    })
                    .child(status_label),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(
                        Button::new("code-revert")
                            .small()
                            .h(px(CONTROL_HEIGHT))
                            .disabled(unsaved == 0 || self.code_saving)
                            .label(tr("overlays.draft.revert"))
                            .on_click(cx.listener(|page, _, _, _| {
                                send(json!({
                                    "request": "StreamerzCoreAction",
                                    "domain": "overlays",
                                    "action": "revert_code",
                                    "itemId": page.id(),
                                    "value": {},
                                    "id": format!("{}:code-revert", page.route),
                                }));
                            })),
                    )
                    .child(
                        Button::new("code-save")
                            .small()
                            .h(px(CONTROL_HEIGHT))
                            .primary()
                            .disabled(
                                protected || unsaved == 0 || self.code_saving || code["validationError"].is_object(),
                            )
                            .label(tr("btn.save"))
                            .on_click(cx.listener(move |page, _, window, cx| {
                                let base_rev = base_rev.clone();
                                let send_save = move |page: &mut OverlayPage, cx: &mut Context<OverlayPage>| {
                                    page.code_saving = true;
                                    send(json!({
                                        "request": "StreamerzCoreAction",
                                        "domain": "overlays",
                                        "action": "save_code",
                                        "itemId": page.id(),
                                        "value": {"baseRev": base_rev},
                                        "id": format!("{}:code-save", page.route),
                                    }));
                                    cx.notify();
                                };
                                if open_pages > 0 {
                                    let owner = cx.entity().downgrade();
                                    super::dialog::confirm(
                                        window,
                                        cx,
                                        tr("btn.save").into(),
                                        crate::i18n::trf(
                                            "overlays.code.save_live_confirm",
                                            &[("count", &open_pages.to_string())],
                                        ),
                                        false,
                                        move |_, cx| {
                                            let _ = owner.update(cx, |page, cx| send_save(page, cx));
                                        },
                                    );
                                } else {
                                    send_save(page, cx);
                                }
                            })),
                    ),
            );

        Some(col.child(footer).into_any_element())
    }

    fn open_code_history(&self, window: &mut Window, cx: &mut Context<Self>) {
        let history = self.model["code"]["history"].as_array().cloned().unwrap_or_default();
        let item_id = self.id().to_owned();
        let route = self.route.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            let mut list = div().flex().flex_col().gap(px(SPACE_SM));
            if history.is_empty() {
                list = list.child(super::page::guide(tr("overlays.code.history_empty"), cx));
            } else {
                for (idx, cp) in history.iter().enumerate() {
                    let change_id = cp["id"].as_str().unwrap_or_default().to_owned();
                    let actor = cp["actor"].as_str().unwrap_or("user").to_owned();
                    let at = cp["atShown"]
                        .as_str()
                        .or_else(|| cp["at"].as_str())
                        .unwrap_or_default()
                        .to_owned();
                    let summary = cp["summary"].as_str().unwrap_or_default().to_owned();
                    let file_count = cp["fileCount"].as_u64().unwrap_or(0);
                    let diff_text: String = cp["diffs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|d| d["diff"].as_str())
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                    let restore_id = change_id.clone();
                    let restore_item = item_id.clone();
                    let restore_route = route.clone();
                    list = list.child(
                        div()
                            .p(px(SPACE_SM))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(theme::row_border(cx))
                            .bg(theme::row_surface(cx))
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
                                            .text_size(px(FONT_BODY))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme::strong(cx))
                                            .child(summary),
                                    )
                                    .child(
                                        Button::new(("code-restore-btn", idx))
                                            .small()
                                            .h(px(CONTROL_HEIGHT))
                                            .icon(Icon::empty().path("icons/rotate-ccw.svg").size(px(13.)))
                                            .label(tr("overlays.code.restore_draft"))
                                            .on_click(move |_, window, cx| {
                                                send(json!({
                                                    "request": "StreamerzCoreAction",
                                                    "domain": "overlays",
                                                    "action": "restore_draft",
                                                    "itemId": restore_item,
                                                    "value": {"changeId": restore_id, "apply": false},
                                                    "id": format!("{restore_route}:code-restore"),
                                                }));
                                                super::dialog::dismiss(window, cx);
                                            }),
                                    ),
                            )
                            .child(div().text_size(px(FONT_CAPTION)).text_color(theme::quiet(cx)).child(
                                crate::i18n::trf(
                                    "overlays.code.history_meta",
                                    &[("actor", &actor), ("at", &at), ("count", &file_count.to_string())],
                                ),
                            ))
                            .when(!diff_text.is_empty(), |card| {
                                card.child(
                                    div()
                                        .p(px(SPACE_XS))
                                        .rounded(px(4.))
                                        .bg(cx.theme().background)
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_size(px(FONT_CAPTION))
                                        .text_color(theme::quiet(cx))
                                        .child(diff_text),
                                )
                            }),
                    );
                }
            }
            let footer = super::dialog::close_footer(cx);
            super::dialog::shell(dialog, tr("overlays.code.history"), 560., window, cx)
                .child(super::dialog::body(list))
                .footer(footer)
        });
    }

    /// The tab's sections: a heading, a guide, the form, buttons and a list, each when it has one.
    fn tab_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div().flex().flex_col().gap(px(SPACE_LG)).min_w_0();
        if self.model["tab"] == "code" {
            if let Some(editor) = self.code_editor_block(cx) {
                column = column.child(editor);
            }
        }
        let mut form_drawn = false;
        let mut rows_seen = 0;
        for (index, section) in self.model["sections"].as_array().into_iter().flatten().enumerate() {
            let mut block = div().flex().flex_col().gap(px(SPACE_SM)).min_w_0();
            if let Some(title) = section["title"].as_str() {
                block = block.child(
                    div()
                        .text_size(px(theme::FONT_SECTION_TITLE))
                        .line_height(px(theme::LINE_SECTION_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::strong(cx))
                        .child(title.to_owned()),
                );
            }
            if let Some(text) = section["text"].as_str() {
                block = block.child(super::page::guide(text, cx));
            }
            if section["form"].is_object() && !form_drawn {
                if let Some(form) = self.form.clone() {
                    block = block.child(self.form_block(section, &form, cx));
                    form_drawn = true;
                }
            }
            if let Some(buttons) = section["buttons"].as_array() {
                let mut row = div().flex().flex_wrap().gap(px(SPACE_SM));
                for (at, spec) in buttons.iter().enumerate() {
                    let id = SharedString::from(format!("overlay-section-{index}-button-{at}"));
                    row = row.child(self.button(id, spec, cx));
                }
                block = block.child(row);
            }
            if let Some(rows) = section["rows"].as_array() {
                if rows.is_empty() {
                    block = block.child(super::page::guide(section["empty"].as_str().unwrap_or_default(), cx));
                }
                let mut list = div().flex().flex_col().gap(px(SPACE_XS));
                for row in rows {
                    list = list.child(self.row(rows_seen, row, cx));
                    rows_seen += 1;
                }
                block = block.child(list);
            }
            column = column.child(block);
        }
        column.into_any_element()
    }
}

impl OverlayPage {
    fn draft(&self) -> u64 {
        self.model["draft"].as_u64().unwrap_or(0)
            + self.model["codeDraft"].as_u64().unwrap_or(0)
            + u64::from(self.description_dirty)
    }

    /// Save everything pending, from any tab. On Settings its form is saved (it brings in the files
    /// typed in it) and the core saves the rest of the draft with it; elsewhere the draft is saved.
    fn save_all(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = self.settings.as_ref().or_else(|| {
            self.form
                .as_ref()
                .filter(|_| self.form_kind.starts_with("overlay:settings:"))
        }) {
            if !self.saving {
                self.saving = true;
                form.update(cx, |form, cx| form.submit(false, cx));
                return;
            }
        }
        if self.saving {
            return;
        }
        self.saving = true;
        send(
            json!({"request": "StreamerzPreview", "op": "save", "itemId": self.model["id"],
            "id": format!("{}:draft-save", self.route)}),
        );
        cx.notify();
    }

    /// A save worked: Back when Leave asked for it, else read the page again.
    fn saved(&mut self, cx: &mut Context<Self>) -> bool {
        if std::mem::take(&mut self.leaving) {
            cx.emit(OverlayEvent::Back);
            return false;
        }
        true
    }

    /// Back to the list; with a draft, asks first: Save, Discard or Cancel.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft() == 0 {
            cx.emit(OverlayEvent::Back);
            return;
        }
        let owner = cx.entity().downgrade();
        let (id, route) = (self.model["id"].clone(), self.route.clone());
        window.open_dialog(cx, move |dialog, window, cx| {
            let (save_owner, discard_owner) = (owner.clone(), owner.clone());
            let (discard_id, discard_route) = (id.clone(), route.clone());
            let buttons = div()
                .flex()
                .justify_end()
                .gap(px(SPACE_SM))
                .child(
                    Button::new("leave-cancel")
                        .label(tr("dialogs.cancel"))
                        .on_click(|_, window, cx| super::dialog::dismiss(window, cx)),
                )
                .child(
                    Button::new("leave-discard")
                        .label(tr("overlays.draft.discard"))
                        .on_click(move |_, window, cx| {
                            send(
                                json!({"request": "StreamerzPreview", "op": "revert", "itemId": discard_id,
                            "id": format!("{discard_route}:revert")}),
                            );
                            window.close_dialog(cx);
                            let _ = discard_owner.update(cx, |_, cx| cx.emit(OverlayEvent::Back));
                        }),
                )
                .child(
                    Button::new("leave-save")
                        .primary()
                        .label(tr("btn.save"))
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            // Back once it is saved: on an error the page stays and shows it.
                            let _ = save_owner.update(cx, |page, cx| {
                                page.leaving = true;
                                page.save_all(cx);
                            });
                        }),
                );
            let footer = super::dialog::footer(None, buttons, cx);
            super::dialog::shell(dialog, tr("overlays.draft.leave_title"), 448., window, cx)
                .child(super::dialog::body(tr("overlays.draft.leave")))
                .footer(footer)
        });
    }

    fn scope_switch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Switch::new("overlay-live-edit")
            .checked(self.model["live"] == true)
            .label(tr("overlays.draft.live"))
            .disabled(self.saving || self.draft_invalid || self.draft_pending > 0)
            .on_click(cx.listener(|page, on: &bool, window, cx| {
                if !on {
                    page.live(false);
                    return;
                }
                let owner = cx.entity().downgrade();
                super::dialog::confirm(
                    window,
                    cx,
                    tr("overlays.draft.live").into(),
                    tr("overlays.preview.live_confirm").into(),
                    false,
                    move |_, cx| {
                        let _ = owner.update(cx, |page, cx| {
                            if page.description_dirty {
                                page.enable_after_save = true;
                                page.save_all(cx);
                            } else {
                                page.live(true);
                            }
                        });
                    },
                );
            }))
    }
    fn draft_bar(&self, cx: &mut Context<Self>) -> Div {
        let draft = self.draft();
        let busy = self.saving || self.settings.as_ref().is_some_and(|f| f.read(cx).pending);
        let mut bar = div().flex().items_center().flex_wrap().gap(px(SPACE_SM));
        if self.model["tab"] == "settings" {
            if let Some(form) = self.form.clone().filter(|f| f.read(cx).model["json"] != false) {
                bar = bar.child(
                    Button::new("overlay-form-json")
                        .small()
                        .h(px(CONTROL_HEIGHT))
                        .ghost()
                        .icon(Icon::empty().path("icons/braces.svg"))
                        .label(tr("btn.edit_json"))
                        .disabled(busy)
                        .on_click(move |_, _, cx| form.update(cx, |form, cx| form.submit(true, cx))),
                );
            }
        }
        bar = bar.child(div().flex_1());
        if draft > 0 {
            bar=bar.child(div().text_size(px(FONT_CAPTION)).text_color(theme::quiet(cx)).child(crate::i18n::trf("overlays.draft.count",&[("count",&draft.to_string())])))
                .child(Button::new("overlay-revert").small().h(px(CONTROL_HEIGHT)).disabled(busy).label(tr("overlays.draft.revert")).on_click(cx.listener(|page,_,_,_|{
                    send(json!({"request":"StreamerzPreview","op":"revert","itemId":page.id(),"id":format!("{}:revert",page.route)}));
                })));
        }
        bar.child(
            Button::new("overlay-save")
                .small()
                .h(px(CONTROL_HEIGHT))
                .primary()
                .label(tr("btn.save"))
                .disabled(busy || draft == 0 || self.draft_invalid || self.draft_pending > 0)
                .on_click(cx.listener(|page, _, _, cx| page.save_all(cx))),
        )
    }
}

impl Render for OverlayPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wide = self.fit_width >= WIDE;
        let title = self.model["title"].as_str().unwrap_or_default().to_owned();
        let subtitle = self.model["subtitle"].as_str().unwrap_or_default().to_owned();
        let back = Button::new("overlay-back")
            .small()
            .ghost()
            .icon(Icon::empty().path("icons/arrow-left.svg").size(px(13.)))
            .label(self.model["back"].as_str().unwrap_or_default().to_owned())
            .on_click(cx.listener(|page, _, window, cx| page.leave(window, cx)));
        let owner = cx.entity().downgrade();
        let tabs = super::tabs::bar(&self.model["tabs"], window, cx, move |kind, _, cx| {
            let _ = owner.update(cx, |_, cx| cx.emit(OverlayEvent::Tab(kind)));
        });
        let header = super::page::header(Some("layers"), title, Some(self.toolbar(cx).into_any_element()), cx);
        let panel = div()
            .id("overlay-tab-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .child(self.tab_body(cx));
        let tabs_column = div()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .min_w_0()
            .min_h_0()
            .flex_1()
            .child(tabs)
            .child(self.scope_switch(cx))
            .child(panel)
            .when(
                self.draft() > 0 || matches!(self.model["tab"].as_str(), Some("settings" | "alerts")),
                |col| col.child(self.draft_bar(cx)),
            );
        let content = if wide {
            div()
                .flex()
                .gap(px(SPACE_MD))
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .w(px(
                            ((self.fit_width - SPACE_MD) * 0.6).min(self.fit_width - SPACE_MD - 384.)
                        ))
                        .flex_shrink_0()
                        .child(self.preview(window, cx)),
                )
                .child(tabs_column)
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_MD))
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .h(relative(0.4))
                        .min_h(px(160.))
                        .flex_shrink_0()
                        .child(self.preview(window, cx)),
                )
                .child(tabs_column)
        };
        div()
            .id("overlay-page")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !window.has_active_dialog(cx) {
                    page.leave(window, cx);
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(back)
                    .when(!subtitle.is_empty(), |row| {
                        row.child(
                            div()
                                .text_size(px(FONT_CAPTION))
                                .text_color(theme::quiet(cx))
                                .child(subtitle),
                        )
                    }),
            )
            .child(header)
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::{base64, draft_changes, light_squares, page_point, shows_scene, text_of, WINDOW_SHOT};
    use gpui_kit::{point, px, size, Bounds};
    use serde_json::json;

    #[test]
    fn a_picture_of_the_window_never_holds_obs_s_scene() {
        use std::sync::atomic::Ordering;
        assert!(shows_scene("scene"));
        assert!(!shows_scene("transparent"));
        WINDOW_SHOT.store(true, Ordering::Relaxed);
        let during = shows_scene("scene");
        WINDOW_SHOT.store(false, Ordering::Relaxed);
        assert!(!during, "the still is left out while the window takes its picture");
        assert!(shows_scene("scene"));
    }

    #[test]
    fn the_checkerboard_alternates_over_any_width_and_reaches_the_edges() {
        // 800 px is 50 squares a row: a fixed 40 a row once drew stripes here, and stopped short.
        let stage = Bounds::new(point(px(10.), px(20.)), size(px(800.), px(500.)));
        let squares = light_squares(stage, 16.);
        let cell = |b: &Bounds<gpui_kit::Pixels>| {
            (
                ((f32::from(b.origin.x) - 10.) / 16.) as usize,
                ((f32::from(b.origin.y) - 20.) / 16.) as usize,
            )
        };
        assert!(squares.iter().map(cell).all(|(column, row)| (column + row) % 2 == 1));
        // 50 columns by 32 rows (the last one cut by the stage), half of them light.
        assert_eq!(squares.len(), 50 * 32 / 2);
        let last = squares.iter().map(|b| f32::from(b.bottom())).fold(0., f32::max);
        let right = squares.iter().map(|b| f32::from(b.right())).fold(0., f32::max);
        assert!(
            (last - 520.).abs() < 0.01,
            "bottom must meet stage edge without overflowing: {last}"
        );
        assert!(
            (right - 810.).abs() < 0.01,
            "right must meet stage edge without overflowing: {right}"
        );
        // Non-multiple width (372 x 210): edge tiles must never spill past bounds.
        let odd = Bounds::new(point(px(0.), px(0.)), size(px(372.), px(210.)));
        for tile in light_squares(odd, 16.) {
            assert!(f32::from(tile.right()) <= 372.01, "{tile:?}");
            assert!(f32::from(tile.bottom()) <= 210.01, "{tile:?}");
        }
        assert!(light_squares(Bounds::default(), 16.).is_empty());
    }

    #[test]
    fn a_click_on_the_fitted_preview_lands_on_the_page() {
        // A 1920x1080 page fitted in 960x720: half size, centred with 90 px above and below.
        let stage = Bounds::new(point(px(100.), px(50.)), size(px(960.), px(720.)));
        let at = |x: f32, y: f32| page_point(point(px(x), px(y)), stage, (1920., 1080.), false, Default::default());
        assert_eq!(at(100., 140.), Some((0., 0.)));
        assert_eq!(at(580., 410.), Some((960., 540.)));
        assert_eq!(at(580., 100.), None, "above the picture");
        assert_eq!(
            page_point(point(px(1.), px(1.)), stage, (0., 0.), false, Default::default()),
            None
        );
    }

    #[test]
    fn a_click_on_the_preview_at_its_own_size_counts_its_scroll() {
        let stage = Bounds::new(point(px(100.), px(50.)), size(px(960.), px(720.)));
        let scrolled = point(px(-300.), px(-200.));
        let at = |x: f32, y: f32| page_point(point(px(x), px(y)), stage, (1920., 1080.), true, scrolled);
        assert_eq!(at(100., 50.), Some((300., 200.)));
        assert_eq!(at(1060., 770.), Some((1260., 920.)));
    }

    #[test]
    fn base64_decodes_and_ignores_padding_and_line_breaks() {
        assert_eq!(base64("aGVsbG8="), b"hello");
        assert_eq!(base64("aGVs\nbG8gd29y\nbGQ="), b"hello world");
        assert_eq!(base64("/+8="), [0xff, 0xef]);
        assert!(base64("").is_empty());
    }

    #[test]
    fn a_setting_put_back_as_it_was_leaves_the_draft() {
        let fields = serde_json::json!([{"value": "about"}, {"value": "A"}, {"value": 3}]);
        let mut sent = std::collections::BTreeSet::new();
        let b = serde_json::json!({"field": 1, "value": "B"});
        assert_eq!(draft_changes(vec![b.clone()], &fields, &mut sent), [b]);
        // Back to A: the form has no change left, the draft is told A.
        assert_eq!(
            draft_changes(Vec::new(), &fields, &mut sent),
            [serde_json::json!({"field": 1, "value": "A"})]
        );
        assert!(draft_changes(Vec::new(), &fields, &mut sent).is_empty(), "told once");
    }

    #[test]
    fn model_values_show_as_text() {
        assert_eq!(text_of(&json!("Alerts")), "Alerts");
        assert_eq!(text_of(&json!(null)), "");
        assert_eq!(text_of(&json!(1920)), "1920");
        assert_eq!(text_of(&json!(true)), "true");
    }

    #[cfg(feature = "test-support")]
    mod ui {
        use super::super::{OverlayEvent, OverlayPage};
        use gpui_kit::component::WindowExt;
        use gpui_kit::test::{TestQueryExt, TestWindowExt};
        use gpui_kit::{
            div, px, size, AppContext, Bounds, Entity, IntoElement, ParentElement, Render, Role, Styled,
            TestAppContext, Window, WindowBounds, WindowOptions,
        };
        use serde_json::{json, Value};

        struct OverlayHost(Entity<OverlayPage>);
        impl Render for OverlayHost {
            fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
                div().size_full().p_4().child(self.0.clone())
            }
        }

        fn overlay_model() -> Value {
            json!({
                "id": "Alerts:index.html",
                "title": "Alerts",
                "subtitle": "1920x1080",
                "back": "Overlays",
                "width": 1920,
                "height": 1080,
                "tab": "settings",
                "draft": 1,
                "live": false,
                "toolbar": [
                    {"id": "export", "label": "Export", "icon": "upload", "form": "overlay:export:Alerts:index.html"}
                ],
                "tabs": {
                    "selected": "settings",
                    "options": [{"id": "settings", "label": "Settings"}]
                },
                "sections": [
                    {
                        "form": {
                            "kind": "overlay:settings:Alerts:index.html",
                            "title": "Alerts settings",
                            "fields": [
                                {"key": "heading", "label": "Heading", "value": "New alert", "widget": {"kind": "text"}}
                            ]
                        }
                    }
                ]
            })
        }

        fn export_form_model() -> Value {
            json!({
                "kind": "overlay:export:Alerts:index.html",
                "title": "Export Alerts",
                "item": {"id": ""},
                "fields": [
                    {"key": "author", "label": "Author", "value": "", "widget": {"kind": "text"}},
                    {"key": "file", "label": "File", "value": "/tmp/alerts.streamerz", "widget": {"kind": "text"}}
                ]
            })
        }

        fn open_overlay(
            cx: &mut TestAppContext,
        ) -> (gpui_kit::WindowHandle<gpui_kit::base::Root>, Entity<OverlayPage>) {
            open_overlay_with(cx, overlay_model())
        }

        /// The Alerts tab with a rule changed: rows and no form of its own.
        fn alerts_model() -> Value {
            let mut model = overlay_model();
            model["tab"] = "alerts".into();
            model["tabs"] = json!({"selected": "alerts", "options": [
                {"id": "settings", "label": "Settings"}, {"id": "alerts", "label": "Alerts"}]});
            model["sections"] = json!([{"title": "Rules", "rows": [{"text": "Follow, Any", "icon": "bell"}]}]);
            model
        }

        fn open_overlay_with(
            cx: &mut TestAppContext,
            model: Value,
        ) -> (gpui_kit::WindowHandle<gpui_kit::base::Root>, Entity<OverlayPage>) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<OverlayPage>>>> =
                std::rc::Rc::new(std::cell::RefCell::new(None));
            let s = slot.clone();
            let window = cx.update(|cx| {
                let bounds = Bounds {
                    origin: gpui_kit::Point::default(),
                    size: size(px(1200.), px(800.)),
                };
                let (window, _) = gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| {
                        let page = cx.new(|cx| OverlayPage::new(model, "overlay:1".into(), window, cx));
                        *s.borrow_mut() = Some(page.clone());
                        cx.new(|_| OverlayHost(page))
                    },
                )
                .expect("open test window");
                window.downcast::<gpui_kit::base::Root>().expect("root window")
            });
            let page = slot.borrow().clone().expect("overlay page created");
            (window, page)
        }

        /// The window around the page: the sidebar and the frame's side padding, so the page has the
        /// width the window would give it.
        struct FramedHost(Entity<OverlayPage>);
        impl Render for FramedHost {
            fn render(&mut self, window: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
                let side = crate::theme::SIDEBAR_WIDTH;
                let pad = crate::theme::PAGE_PAD_X;
                let width = f32::from(window.viewport_size().width) - side - 2. * pad;
                self.0.update(cx, |page, cx| page.set_fit(width, cx));
                div()
                    .size_full()
                    .flex()
                    .child(div().w(px(side)).flex_shrink_0())
                    .child(div().flex_1().min_w_0().px(px(pad)).child(self.0.clone()))
            }
        }

        #[gpui_kit::test]
        fn the_header_buttons_fold_to_icons_and_leave_the_title_in_a_narrow_window(cx: &mut TestAppContext) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            // The longest words (Portuguese) and a title longer than its room.
            let labels = [
                "Adicionar ao OBS",
                "Copiar URL",
                "Abrir no navegador",
                "Abrir pasta",
                "Exportar",
            ];
            let title = "Relógio com um nome bem comprido para a página";
            for (width, words) in [(720., false), (1600., true)] {
                let mut model = overlay_model();
                model["title"] = title.into();
                model["toolbar"] = labels
                    .iter()
                    .map(|label| json!({"id": label, "label": label, "icon": "upload"}))
                    .collect();
                let window = cx.update(|cx| {
                    let bounds = Bounds {
                        origin: gpui_kit::Point::default(),
                        size: size(px(width), px(650.)),
                    };
                    let (window, _) = gpui_kit::open_window(
                        WindowOptions {
                            window_bounds: Some(WindowBounds::Windowed(bounds)),
                            ..Default::default()
                        },
                        cx,
                        move |window, cx| {
                            let page = cx.new(|cx| OverlayPage::new(model, "overlay:1".into(), window, cx));
                            cx.new(|_| FramedHost(page))
                        },
                    )
                    .expect("open test window");
                    window.downcast::<gpui_kit::base::Root>().expect("root window")
                });
                cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    let heading = window.find("page-title").bounds();
                    assert!(
                        heading.size.width >= px(100.),
                        "{width}: the title is gone: {heading:?}"
                    );
                    let mut after = heading.right();
                    for label in labels {
                        let button = window.find_by_label(label).bounds();
                        assert!(
                            button.left() >= after,
                            "{width}: {label} covers what is before it: {button:?}"
                        );
                        assert!(
                            button.right() <= px(width),
                            "{width}: {label} runs past the window: {button:?}"
                        );
                        assert!(
                            button.top() >= px(0.) && button.bottom() <= px(650.),
                            "{label}: {button:?}"
                        );
                        assert_eq!(button.size.width > px(34.), words, "{width}: {label}: {button:?}");
                        after = button.right();
                    }
                })
                .unwrap();
            }
        }

        #[gpui_kit::test]
        fn dialog_form_edit_json_handles_structured_error_draft_preservation_and_cancel_cleanup(
            cx: &mut TestAppContext,
        ) {
            let (window, page) = open_overlay(cx);

            // Open the overlay toolbar dialog form and type a draft field change.
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let reload = page.update(cx, |page, cx| page.apply("form", export_form_model(), window, cx));
                assert!(!reload);
                window.render_frame(cx);
                assert!(window.has_active_dialog(cx));
                assert!(page.read(cx).dialog.is_some());
                window.input("Streamer", cx);
                window.render_frame(cx);
                let dialog = page.read(cx).dialog.clone().expect("dialog form");
                assert_eq!(
                    dialog.read(cx).changes(cx),
                    vec![json!({"field": 0, "value": "Streamer"})]
                );

                // Clicking Edit JSON marks the dialog pending; cancel is blocked while pending.
                window.click("edit-json", cx);
            })
            .unwrap();
            cx.run_until_parked();

            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let dialog = page.read(cx).dialog.clone().expect("dialog form");
                assert!(dialog.read(cx).pending);
                crate::controls::dialog::dismiss(window, cx);
                window.render_frame(cx);
                assert!(window.has_active_dialog(cx), "pending dialog must not dismiss");
                assert!(page.read(cx).dialog.is_some());

                // A structured error on :dialog-save:json clears pending, shows the error, and preserves draft fields.
                let err_reply = json!({
                    "status": "error",
                    "code": "validation",
                    "title": "Check the entered details",
                    "error": "Author name is invalid",
                    "recommendation": "Remove invalid characters and try again."
                });
                let reload = page.update(cx, |page, cx| page.apply("dialog-save:json", err_reply, window, cx));
                assert!(!reload);
                window.render_frame(cx);
                assert!(window.has_active_dialog(cx));
                assert!(!dialog.read(cx).pending);
                let err = dialog.read(cx).error.clone().expect("structured dialog error");
                assert_eq!(err.code, "validation");
                assert_eq!(err.description, "Author name is invalid");
                assert_eq!(
                    dialog.read(cx).changes(cx),
                    vec![json!({"field": 0, "value": "Streamer"})],
                    "draft field edits must be preserved after dialog-save:json error"
                );

                // Retrying Edit JSON and receiving a draft JSON reply opens the shared JSON editor.
                window.click("edit-json", cx);
            })
            .unwrap();
            cx.run_until_parked();

            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let dialog = page.read(cx).dialog.clone().expect("dialog form");
                assert!(dialog.read(cx).pending);
                let json_reply = json!({
                    "status": "ok",
                    "json": "{\n  \"author\": \"Streamer\",\n  \"file\": \"/tmp/alerts.streamerz\"\n}"
                });
                let reload = page.update(cx, |page, cx| page.apply("dialog-save:json", json_reply, window, cx));
                assert!(!reload);
                window.render_frame(cx);
                assert!(!dialog.read(cx).pending);
                assert!(dialog.read(cx).error.is_none());
                let editors = window.find_all_by_role(Role::MultilineTextInput);
                assert_eq!(editors.len(), 1, "dialog should switch to the shared JSON editor");
                assert!(
                    editors[0]
                        .value()
                        .is_some_and(|v| v.contains("\"author\": \"Streamer\"")),
                    "JSON editor should display the draft JSON"
                );

                // Editing the JSON and failing Save preserves the JSON draft and displays the structured error.
                window.input("!", cx);
                window.render_frame(cx);
                window.click("save-form", cx);
            })
            .unwrap();
            cx.run_until_parked();

            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let dialog = page.read(cx).dialog.clone().expect("dialog form");
                assert!(dialog.read(cx).pending);
                let save_err = json!({
                    "status": "error",
                    "code": "validation",
                    "title": "Invalid JSON",
                    "error": "Unexpected token in JSON",
                    "recommendation": "Fix the JSON syntax and save again."
                });
                let reload = page.update(cx, |page, cx| page.apply("dialog-save", save_err, window, cx));
                assert!(!reload);
                window.render_frame(cx);
                assert!(window.has_active_dialog(cx));
                assert!(!dialog.read(cx).pending);
                assert_eq!(
                    dialog.read(cx).error.as_ref().map(|e| e.description.as_str()),
                    Some("Unexpected token in JSON")
                );
                let editors = window.find_all_by_role(Role::MultilineTextInput);
                assert!(
                    editors[0].value().is_some_and(|v| v.contains('!')),
                    "edited JSON draft must stay intact after save error"
                );

                // Cancelling clears OverlayPage.dialog without disturbing the Settings tab form or draft count.
                window.click("cancel-form", cx);
            })
            .unwrap();
            cx.run_until_parked();

            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(!window.has_active_dialog(cx));
                assert!(page.read(cx).dialog.is_none(), "cancel must clear dialog state");
                assert_eq!(page.read(cx).draft(), 1, "page settings draft must stay preserved");
                assert!(page.read(cx).form.is_some(), "page settings form must stay intact");

                // Reopening and saving closes the dialog, clears dialog state, and requests a page reload.
                assert!(!page.update(cx, |page, cx| page.apply("form", export_form_model(), window, cx)));
                window.render_frame(cx);
                assert!(window.has_active_dialog(cx));
                let reload = page.update(cx, |page, cx| {
                    page.apply(
                        "dialog-save",
                        json!({"status": "ok", "message": "Exported"}),
                        window,
                        cx,
                    )
                });
                assert!(reload);
                window.render_frame(cx);
                assert!(!window.has_active_dialog(cx));
                assert!(page.read(cx).dialog.is_none());
            })
            .unwrap();
        }

        /// Counts the page's Back events.
        fn backs(
            cx: &mut TestAppContext,
            page: &Entity<OverlayPage>,
        ) -> (std::rc::Rc<std::cell::Cell<u32>>, gpui_kit::Subscription) {
            let count = std::rc::Rc::new(std::cell::Cell::new(0));
            let seen = count.clone();
            let subscription = cx.update(|cx| {
                cx.subscribe(page, move |_, event: &OverlayEvent, _| {
                    if matches!(event, OverlayEvent::Back) {
                        seen.set(seen.get() + 1);
                    }
                })
            });
            (count, subscription)
        }

        #[gpui_kit::test]
        fn save_works_on_a_tab_without_a_form(cx: &mut TestAppContext) {
            let (window, page) = open_overlay_with(cx, alerts_model());
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(page.read(cx).form.is_none(), "the Alerts tab has no form");
                window.click("overlay-save", cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                assert!(page.read(cx).saving, "the whole draft is being saved");
                let reload = page.update(cx, |page, cx| {
                    page.apply("draft-save", json!({"status": "ok"}), window, cx)
                });
                assert!(reload, "read again with what was saved");
                assert!(!page.read(cx).saving);
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn leave_with_save_goes_back_only_once_it_is_saved(cx: &mut TestAppContext) {
            let (window, page) = open_overlay_with(cx, alerts_model());
            let (back, _subscription) = backs(cx, &page);
            let leave_and_save = |cx: &mut TestAppContext| {
                cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    page.update(cx, |page, cx| page.leave(window, cx));
                    window.render_frame(cx);
                    assert!(window.has_active_dialog(cx));
                    window.click("leave-save", cx);
                })
                .unwrap();
                cx.run_until_parked();
            };
            leave_and_save(cx);
            cx.update_window(window.into(), |_, window, cx| {
                assert!(page.read(cx).leaving && page.read(cx).saving);
                assert_eq!(back.get(), 0, "not before the answer");
                let failed = json!({"status": "error", "code": "validation", "error": "The disk is full"});
                assert!(!page.update(cx, |page, cx| page.apply("draft-save", failed, window, cx)));
                assert!(!page.read(cx).leaving && !page.read(cx).saving);
                assert_eq!(page.read(cx).draft(), 1, "the draft stays");
            })
            .unwrap();
            cx.run_until_parked();
            assert_eq!(back.get(), 0, "a failed save stays on the page");
            leave_and_save(cx);
            cx.update_window(window.into(), |_, window, cx| {
                assert!(!page.update(cx, |page, cx| page.apply(
                    "draft-save",
                    json!({"status": "ok"}),
                    window,
                    cx
                )));
            })
            .unwrap();
            cx.run_until_parked();
            assert_eq!(back.get(), 1, "Back once saved");
        }

        #[gpui_kit::test]
        fn leave_with_save_on_settings_waits_for_the_form(cx: &mut TestAppContext) {
            let (window, page) = open_overlay(cx);
            let (back, _subscription) = backs(cx, &page);
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                page.update(cx, |page, cx| page.leave(window, cx));
                window.render_frame(cx);
                window.click("leave-save", cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                let form = page.read(cx).form.clone().expect("settings form");
                assert!(form.read(cx).pending, "the form is saved, with the rest of the draft");
                let failed = json!({"status": "error", "code": "validation", "error": "Heading is too long"});
                page.update(cx, |page, cx| page.apply("save", failed, window, cx));
                assert!(form.read(cx).error.is_some(), "the error shows on the form");
                assert!(!page.read(cx).leaving);
            })
            .unwrap();
            cx.run_until_parked();
            assert_eq!(back.get(), 0);
        }
    }
}
