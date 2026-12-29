//! Pages of sections of labelled rows, drawn from a core model. Every change is a core request.
#[path = "stream.rs"]
mod stream;

use super::{
    form::Form,
    rows::{KeyMenu, Rows},
    shortcut::{Changed, Shortcut},
};
use crate::send;
use crate::theme::{
    self, CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, FONT_SECTION_TITLE, LINE_BODY, LINE_CAPTION, LINE_SECTION_TITLE,
    SECTION_GAP, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
};
use gpui_kit::component::{
    button::Button,
    input::{Input, InputEvent, InputState},
    select::{Select, SelectEvent, SelectState},
    switch::Switch,
    ActiveTheme, Disableable, Icon, IndexPath, Sizable, WindowExt,
};
use gpui_kit::component::{
    button::ButtonVariants,
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    table::{DataTable, TableState},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};
use std::collections::HashMap;

/// The quiet column of labels in an account's lines, and the width of a platform's name on its card.
const LABEL_WIDTH: f32 = 112.;
const PLATFORM_NAME_WIDTH: f32 = 96.;
/// How far a line under a step's heading sits in: past the step's number.
const INDENT: f32 = 20.;
/// A person's picture beside a value.
const PICTURE: f32 = 24.;
/// How long typing rests in a text setting before it is sent to the core.
const TEXT_SAVE_DELAY: std::time::Duration = std::time::Duration::from_millis(250);

/// Asks the page to show another page.
pub struct Navigate(pub String);
impl EventEmitter<Navigate> for Sections {}

pub struct Query(pub String);
impl EventEmitter<Query> for Sections {}
pub struct Sections {
    studio: stream::Studio,
    fit: f32,
    key_menu: KeyMenu,
    menu_id: String,
    endpoints: Option<Entity<TableState<Rows>>>,
    model: std::rc::Rc<Value>,
    domain: String,
    /// Where responses to this page's requests come back, as an id prefix.
    route: String,
    shortcut: Option<(Entity<Shortcut>, Subscription)>,
    selects: HashMap<String, Entity<SelectState<Vec<String>>>>,
    inputs: HashMap<String, Entity<InputState>>,
    /// Last value sent to or confirmed by the core for each text setting.
    sent_text: HashMap<String, String>,
    /// Programmatic text updates whose Change event should not echo back to the core.
    suppressed_text: HashMap<String, String>,
    /// Pending debounced saves for non-commit text settings.
    text_tasks: HashMap<String, Task<()>>,
    search: Option<Entity<InputState>>,
    form: Option<Entity<Form>>,
    form_subscription: Option<Subscription>,
    dialog: Option<Entity<Sections>>,
    dialog_subscription: Option<Subscription>,
    /// The channel finder, while it is open.
    finder: Option<Entity<super::find::Finder>>,
    /// A button asked for a dialog: the next dialog view opens it (a refresh never does).
    opening: bool,
    /// That button's label: the dialog's title when its model has none (Chat settings once had none).
    opening_title: String,
    /// A narrow window: Settings stacks a row's control under its text.
    compact: bool,
    /// The title of the page these sections fill (set by the page; empty in a dialog or inside a list).
    page_title: String,
    subscriptions: Vec<Subscription>,
}

impl Sections {
    pub(super) fn domain(&self) -> &str {
        &self.domain
    }

    pub fn new(model: Value, route: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = model["searchHint"]
            .as_str()
            .map(|hint| cx.new(|cx| InputState::new(window, cx).placeholder(hint.to_owned())));
        if let Some(input) = &search {
            if let Some(query) = model["query"].as_str().filter(|q| !q.is_empty()) {
                input.update(cx, |i, cx| i.set_value(query.to_owned(), window, cx));
            }
        }
        let mut this = Self {
            studio: stream::Studio::default(),
            fit: 0.,
            key_menu: KeyMenu::default(),
            menu_id: String::new(),
            endpoints: None,
            domain: model["domain"].as_str().unwrap_or_default().to_owned(),
            model: std::rc::Rc::new(Value::Null),
            route,
            shortcut: None,
            selects: HashMap::new(),
            inputs: HashMap::new(),
            sent_text: HashMap::new(),
            suppressed_text: HashMap::new(),
            text_tasks: HashMap::new(),
            search,
            form: None,
            form_subscription: None,
            dialog: None,
            dialog_subscription: None,
            opening: false,
            opening_title: String::new(),
            finder: None,
            compact: false,
            page_title: String::new(),
            subscriptions: Vec::new(),
        };
        if let Some(search) = this.search.clone() {
            this.subscriptions
                .push(cx.subscribe(&search, |s, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        if s.model["coreSearch"] == true {
                            cx.emit(Query(input.read(cx).value().to_string()));
                        }
                        cx.notify();
                    }
                }));
        }
        this.update_model(model, window, cx);
        this
    }
    /// The core downloaded pictures: an open channel finder asks for the ones it still misses.
    pub fn images_arrived(&self, cx: &mut Context<Self>) {
        if let Some(finder) = self.finder.clone() {
            finder.update(cx, |finder, _| finder.images_arrived());
        }
        if let Some(dialog) = self.dialog.clone() {
            dialog.update(cx, |dialog, cx| dialog.images_arrived(cx));
        }
    }
    /// The page these sections fill: a heading shows only when there is more than one section, and never
    /// repeats the page's title.
    pub fn set_page(&mut self, title: String) {
        if self.page_title != title {
            self.page_title = title;
        }
    }

    fn flush_text_save(&mut self, key: &str, value: String, commit: bool) -> bool {
        self.text_tasks.remove(key);
        if self.sent_text.get(key).is_some_and(|sent| sent == &value) {
            return false;
        }
        self.sent_text.insert(key.to_owned(), value.clone());
        let id = format!("{}:{}:{key}", self.route, if commit { "commit" } else { "text" });
        send(json!({
            "request": "StreamerzCoreSetting",
            "domain": self.domain,
            "key": key,
            "value": value,
            "id": id
        }));
        true
    }

    fn schedule_text_save(&mut self, key: String, value: String, cx: &mut Context<Self>) {
        if self.sent_text.get(&key).is_some_and(|sent| sent == &value) {
            self.text_tasks.remove(&key);
            return;
        }
        let task_key = key.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TEXT_SAVE_DELAY).await;
            let _ = this.update(cx, |sections, _| {
                sections.flush_text_save(&task_key, value, false);
            });
        });
        self.text_tasks.insert(key, task);
    }

    pub fn update_model(&mut self, model: Value, window: &mut Window, cx: &mut Context<Self>) {
        let mut shortcut = None;
        for section in model["sections"].as_array().into_iter().flatten() {
            for row in section["rows"].as_array().into_iter().flatten() {
                let key = row["key"].as_str().unwrap_or_default().to_owned();
                let control = &row["control"];
                match control["type"].as_str() {
                    Some("shortcut") => {
                        let spec = &control["shortcut"];
                        if let Some((field, sub)) = self.shortcut.take() {
                            if control_of(&self.model, &key) != Some(control) {
                                field.update(cx, |field, cx| field.show(spec, cx));
                            }
                            shortcut = Some((field, sub));
                        } else {
                            let field = cx.new(|cx| Shortcut::new(spec, cx));
                            let sub = cx.subscribe(&field, move |this, field, _: &Changed, cx| {
                                this.set(&key, field.read(cx).setting());
                            });
                            shortcut = Some((field, sub));
                        }
                    }
                    Some("select") => {
                        let options: Vec<String> = control["options"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect();
                        let selected = control["value"]
                            .as_u64()
                            .and_then(|index| usize::try_from(index).ok())
                            .filter(|&index| index < options.len())
                            .map(IndexPath::new);
                        match self.selects.get(&key) {
                            Some(select) => {
                                // The items follow the model (a new language renames them); `self.model`
                                // still holds the ones the box shows.
                                let renamed =
                                    control_of(&self.model, &key).map(|c| &c["options"]) != Some(&control["options"]);
                                if renamed || select.read(cx).selected_index(cx) != selected {
                                    select.update(cx, |select, cx| {
                                        if renamed {
                                            select.set_items(options, window, cx);
                                        }
                                        select.set_selected_index(selected, window, cx);
                                    });
                                }
                            }
                            None => {
                                let select = cx.new(|cx| SelectState::new(options, selected, window, cx));
                                let (domain, route, name) = (self.domain.clone(), self.route.clone(), key.clone());
                                self.subscriptions.push(cx.subscribe(&select, move |_, select, event: &SelectEvent<Vec<String>>, cx| {
                                    let SelectEvent::Confirm(_) = event;
                                    if let Some(index) = select.read(cx).selected_index(cx) {
                                        send(json!({"request": "StreamerzCoreSetting", "domain": domain, "key": name, "value": index.row, "id": format!("{route}:set")}));
                                    }
                                }));
                                self.selects.insert(key.clone(), select);
                            }
                        }
                    }
                    Some("text") => {
                        let value = control["value"].as_str().unwrap_or_default().to_owned();
                        if let Some(input) = self.inputs.get(&key).cloned() {
                            if !input.read(cx).focus_handle(cx).is_focused(window)
                                && !self.text_tasks.contains_key(&key)
                            {
                                self.sent_text.insert(key.clone(), value.clone());
                                if input.read(cx).value().as_ref() != value {
                                    self.suppressed_text.insert(key.clone(), value.clone());
                                    input.update(cx, |input, cx| input.set_value(value, window, cx));
                                }
                            }
                        } else {
                            self.sent_text.insert(key.clone(), value.clone());
                            let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
                            let name = key.clone();
                            // A field that restarts something saves when it is left or Enter is pressed, not per key.
                            let commit = control["commit"] == true;
                            self.subscriptions.push(cx.subscribe(
                                &input,
                                move |sections, input, event: &InputEvent, cx| match event {
                                    InputEvent::Change => {
                                        let current = input.read(cx).value().to_string();
                                        if sections
                                            .suppressed_text
                                            .get(&name)
                                            .is_some_and(|expected| expected == &current)
                                        {
                                            sections.suppressed_text.remove(&name);
                                            return;
                                        }
                                        sections.suppressed_text.remove(&name);
                                        if !commit {
                                            sections.schedule_text_save(name.clone(), current, cx);
                                        }
                                    }
                                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                                        let current = input.read(cx).value().to_string();
                                        sections.flush_text_save(&name, current, commit);
                                    }
                                    _ => {}
                                },
                            ));
                            self.inputs.insert(key, input);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.shortcut = shortcut;
        let endpoints = |v: &Value| {
            v["sections"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| s["kind"] == "endpoints")
                .cloned()
        };
        let next = endpoints(&model);
        if next != endpoints(&self.model) {
            self.endpoints = next.map(|section| self.endpoint_table(&section, window, cx));
        }
        if model["studio"].is_object() {
            self.sync_studio(&model, window, cx);
        }
        if self.domain == "faces" {
            self.sync_camera(&model, window, cx);
            self.sync_maker(&model, cx);
        }
        self.model = std::rc::Rc::new(model);
        // An open dialog follows the core too (a login finishing, an extension connecting).
        if !window.has_active_dialog(cx) {
            self.dialog = None;
            self.dialog_subscription = None;
        }
        if let Some(dialog) = &self.dialog {
            let domain = dialog.read(cx).domain.clone();
            send(
                json!({"request": "StreamerzCoreView", "domain": domain, "id": format!("{}:dialog-view", self.route)}),
            );
        }
        cx.notify();
    }

    fn set(&self, key: &str, value: Value) {
        send(
            json!({"request": "StreamerzCoreSetting", "domain": self.domain, "key": key, "value": value, "id": format!("{}:set", self.route)}),
        );
    }

    pub(super) fn press(&mut self, button: Value, window: &mut Window, cx: &mut Context<Self>) {
        if button["disabled"] == true || button["enabled"] == false {
            return;
        }
        if self.domain == "faces" && (self.maker_press(&button, window, cx) || self.camera_press(&button, window, cx)) {
            return;
        }
        if button["studio"] == true {
            self.studio_press(button, window, cx);
            return;
        }
        if button["id"] == "clear_search" {
            if let Some(search) = &self.search {
                search.update(cx, |input, cx| input.set_value("", window, cx));
            }
            return;
        }
        if let Some(page) = button["go"].as_str() {
            // A button that also does something (Skip setup) tells the core before the page goes.
            if button["act"] == true {
                send(
                    json!({"request": "StreamerzCoreAction", "domain": button["domain"].as_str().unwrap_or(&self.domain), "itemId":button["itemId"],"action": button["id"], "id": format!("{}:act", self.route)}),
                );
            }
            cx.emit(Navigate(page.to_owned()));
        } else if let Some(domain) = button["dialog"].as_str() {
            self.opening = true;
            self.opening_title = button["label"].as_str().unwrap_or_default().to_owned();
            send(
                json!({"request": "StreamerzCoreView", "domain": domain, "id": format!("{}:dialog-view", self.route)}),
            );
        } else if let Some(kind) = button["form"].as_str() {
            send(
                json!({"request": "StreamerzEntityForm", "kind": kind, "itemId": button["itemId"], "id": format!("{}:form", self.route)}),
            );
        } else {
            if let Some(text) = button["copy"].as_str() {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
            }
            send(
                json!({"request": "StreamerzCoreAction", "domain": button["domain"].as_str().unwrap_or(&self.domain), "itemId":button["itemId"],"action": button["id"], "id": format!("{}:act", self.route)}),
            );
        }
        let _ = window;
    }

    /// Returns whether the page should read the core again.
    pub fn apply(&mut self, operation: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(ticket) = operation.strip_prefix("make:") {
            return self.maker_answer(ticket, value, window, cx);
        }
        if let Some(ticket) = operation.strip_prefix("camera:") {
            self.camera_answer(ticket, value, cx);
            return false;
        }
        if let Some(ticket) = operation.strip_prefix("studio-frame:") {
            self.studio_frame(ticket, value, window, cx);
            return false;
        }
        if let Some(rest) = operation.strip_prefix("dialog:") {
            return match &self.dialog {
                Some(dialog) => dialog.update(cx, |dialog, cx| dialog.apply(rest, value, window, cx)),
                None => false,
            };
        }
        // A search's answer (or its error) is the finder's.
        if let Some(number) = operation.strip_prefix("find:") {
            if let Some(finder) = &self.finder {
                let number = number.parse().unwrap_or(0);
                finder.update(cx, |finder, cx| finder.found(number, value, cx));
            }
            return false;
        }
        // A text setting's reply names its key: `commit:host`.
        let (operation, text_key) = match operation.split_once(':') {
            Some((operation @ ("text" | "commit"), key)) => (operation, Some(key)),
            _ => (operation, None),
        };
        if let Some(err) = crate::error::StreamerzError::from_response(&value) {
            // Refused: not kept as sent, so Enter sends it again, and the page is read for what is saved.
            if let Some(key) = text_key {
                self.sent_text.remove(key);
            }
            if operation == "dialog-view" {
                self.opening = false;
            }
            if matches!(operation, "save" | "json") {
                if let Some(form) = &self.form {
                    form.update(cx, |form, cx| {
                        form.pending = false;
                        form.error = Some(err);
                        cx.notify();
                    });
                }
            } else {
                // A page keeps its room: what failed is a red notification, never a card.
                super::notice::raise(&err, window, cx);
            }
            cx.notify();
            return operation == "set" || text_key.is_some();
        }
        match operation {
            "dialog-view" => {
                if let Some(dialog) = &self.dialog {
                    if window.has_active_dialog(cx) {
                        if dialog.read(cx).domain == value["domain"].as_str().unwrap_or_default() {
                            dialog.update(cx, |dialog, cx| dialog.update_model(value, window, cx));
                        }
                        return false;
                    }
                }
                // A refresh that arrives after the dialog closed opens nothing; only a press does.
                self.dialog = None;
                self.dialog_subscription = None;
                if !std::mem::take(&mut self.opening) {
                    return false;
                }
                let title = value["sections"][0]["title"]
                    .as_str()
                    .filter(|title| !title.is_empty())
                    .map_or_else(|| std::mem::take(&mut self.opening_title), str::to_owned);
                let nested = cx.new(|cx| Sections::new(value, format!("{}:dialog", self.route), window, cx));
                self.dialog_subscription =
                    Some(
                        cx.subscribe_in(&nested, window, |this, _, event: &Navigate, window, cx| {
                            this.dialog = None;
                            this.dialog_subscription = None;
                            super::dialog::dismiss(window, cx);
                            cx.emit(Navigate(event.0.clone()));
                        }),
                    );
                self.dialog = Some(nested.clone());
                let owner = cx.entity().downgrade();
                window.open_dialog(cx, move |dialog, window, cx| {
                    let owner = owner.clone();
                    let close = crate::controls::dialog::close_footer(cx);
                    let max_body = crate::controls::dialog::fit_height(180., 180., 680., window);
                    crate::controls::dialog::shell(dialog, title.clone(), 560., window, cx)
                        .child(crate::controls::dialog::body(
                            div()
                                .id("dialog-sections")
                                .w_full()
                                .max_h(px(max_body))
                                .overflow_y_scroll()
                                .pr(px(crate::theme::SPACE_XS))
                                .child(nested.clone()),
                        ))
                        .footer(close)
                        .on_cancel(move |_, _, cx| {
                            let _ = owner.update(cx, |sections, _| {
                                sections.dialog = None;
                                sections.dialog_subscription = None;
                            });
                            true
                        })
                });
                false
            }
            "form" => {
                let title = value["title"].as_str().unwrap_or_default().to_owned();
                let form = cx.new(|cx| Form::new(value, format!("{}:save", self.route), window, cx));
                self.form_subscription =
                    Some(cx.subscribe(&form, |_, _, go: &Navigate, cx| cx.emit(Navigate(go.0.clone()))));
                self.form = Some(form.clone());
                let owner = cx.entity().downgrade();
                window.open_dialog(cx, move |dialog, window, cx| {
                    crate::controls::dialog::shell(dialog, title.clone(), 560., window, cx)
                        .child(crate::controls::dialog::body(form.clone()))
                        .footer(form.read(cx).buttons_view())
                        .on_cancel({
                            let (form, owner) = (form.clone(), owner.clone());
                            move |_, _, cx| {
                                if form.read(cx).pending {
                                    return false;
                                }
                                let _ = owner.update(cx, |sections, cx| {
                                    sections.form = None;
                                    sections.form_subscription = None;
                                    cx.notify();
                                });
                                true
                            }
                        })
                });
                false
            }
            "json" => {
                if let Some(form) = &self.form {
                    form.update(cx, |form, cx| {
                        form.show_json(value["json"].as_str().unwrap_or_default(), window, cx)
                    });
                }
                false
            }
            "save" => {
                self.form = None;
                self.form_subscription = None;
                window.close_dialog(cx);
                true
            }
            "act" if value["finder"].is_object() => {
                let model = value["finder"].clone();
                let title = model["title"].as_str().unwrap_or_default().to_owned();
                let finder = cx.new(|cx| super::find::Finder::new(model, self.route.clone(), window, cx));
                self.finder = Some(finder.clone());
                let owner = cx.entity().downgrade();
                window.open_dialog(cx, move |dialog, window, cx| {
                    let owner = owner.clone();
                    crate::controls::dialog::shell(dialog, title.clone(), 560., window, cx)
                        .child(crate::controls::dialog::body(finder.clone()))
                        .footer(finder.read(cx).buttons_view())
                        .on_cancel(move |_, _, cx| {
                            let _ = owner.update(cx, |sections, _| sections.finder = None);
                            true
                        })
                });
                // The dialog takes the focus as it opens: the box gets it after.
                let focus = self.finder.clone();
                window.defer(cx, move |window, cx| {
                    if let Some(finder) = focus {
                        finder.update(cx, |finder, cx| finder.focus(window, cx));
                    }
                });
                false
            }
            "find-images" => {
                if let Some(finder) = &self.finder {
                    finder.update(cx, |finder, cx| finder.images(&value, cx));
                }
                false
            }
            "act" | "set" | "commit" => true,
            _ => false,
        }
    }

    /// The page's own buttons (`buttons`): those placed in the toolbar beside the tabs, or the rest in
    /// the page's header. A narrow window keeps their words: there are only one or two.
    pub fn page_buttons(&self, toolbar: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list: Vec<Value> = self.model["buttons"]
            .as_array()?
            .iter()
            .filter(|b| (b["place"] == "toolbar") == toolbar)
            .cloned()
            .collect();
        if list.is_empty() {
            return None;
        }
        let key = if toolbar { "~toolbar" } else { "~header" };
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .child(self.control(&json!({"control": {"type": "buttons", "buttons": list}}), key, cx))
                .into_any_element(),
        )
    }

    pub fn toolbar_search(&self) -> Option<AnyElement> {
        if self.model["coreSearch"] != true {
            return None;
        }
        Some(
            Input::new(self.search.as_ref()?)
                .small()
                .min_h(px(CONTROL_HEIGHT))
                .prefix(Icon::empty().path("icons/search.svg").small())
                .aria_label(self.model["searchHint"].as_str().unwrap_or_default().to_owned())
                .into_any_element(),
        )
    }

    pub fn set_fit(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.fit == width {
            return;
        }
        self.fit = width;
        if let Some(table) = &self.endpoints {
            table.update(cx, |table, cx| {
                table.delegate_mut().fit = width;
                table.delegate_mut().layout();
                table.refresh(cx);
                cx.notify();
            });
        }
        cx.notify();
    }

    fn endpoint_table(&self, section: &Value, window: &mut Window, cx: &mut Context<Self>) -> Entity<TableState<Rows>> {
        let columns: Vec<_> = ["name", "url", "status", "action"]
            .iter()
            .enumerate()
            .map(|(i, key)| json!({"key":key,"label":section["columns"][i],"width":([160,350,110,135][i])}))
            .collect();
        let rows: Vec<_> = section["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                let button = &r["control"]["buttons"][0];
                json!({"id":r["key"],"name":r["label"],"cells":[{"text":r["label"],"icon":r["icon"],"brand":r["brand"]},
                r["value"],r["status"],{"button":0,"text":button["label"],"tip":button["tooltip"]}]})
            })
            .collect();
        let action = &section["rows"][0]["control"]["buttons"][0];
        let model = json!({"columns":columns,"rows":rows,"actions":[{"id":"copy","needs":"row","label":action["label"],"icon":"copy"}]});
        let owner = cx.entity().downgrade();
        let buttons: Vec<_> = section["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| r["control"]["buttons"][0].clone())
            .collect();
        let handler = std::rc::Rc::new(move |_, row: usize, window: &mut Window, cx: &mut App| {
            if let Some(button) = buttons.get(row) {
                let _ = owner.update(cx, |s, cx| s.press(button.clone(), window, cx));
            }
        });
        cx.new(|cx| {
            let mut rows = Rows::new(model, handler, std::rc::Rc::new(|_, _, _, _| {}));
            rows.fit = self.fit;
            rows.layout();
            TableState::new(rows, window, cx)
                .row_selectable(true)
                .col_selectable(false)
                .sortable(false)
        })
    }

    pub fn workspace_block(&self, section: &Value, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let id = section["id"].as_str().unwrap_or_default();
        let card = section["card"] == true;
        let connection = section["kind"] == "connection" || section["kind"] == "banner";
        let mut body = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(SPACE_SM))
            .text_size(px(FONT_BODY))
            .line_height(px(LINE_BODY));
        let mut header = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(SPACE_SM))
            .min_w_0()
            .when_some(section["brand"].as_str(), |el, brand| {
                el.child(super::body::brand_logo(("workspace-brand", index), brand, px(20.), cx))
            })
            .when_some(section["icon"].as_str().filter(|icon| !icon.is_empty()), |el, icon| {
                el.child(Icon::empty().path(format!("icons/{icon}.svg")).small())
            })
            .when_some(section["title"].as_str(), |el, title| {
                el.child(
                    div()
                        .text_size(px(FONT_SECTION_TITLE))
                        .font_weight(FontWeight::BOLD)
                        .line_height(px(LINE_SECTION_TITLE))
                        .text_color(theme::strong(cx))
                        .child(title.to_owned()),
                )
            });
        let state = &section["state"];
        if let Some(health) = state["health"].as_str() {
            let (icon, color) = super::health::appearance(health, cx);
            let text = state["text"].as_str().unwrap_or_default().to_owned();
            let tip = state["tip"].as_str().unwrap_or(&text).to_owned();
            header = header.child(
                div()
                    .id(("workspace-health", index))
                    .flex()
                    .items_center()
                    .min_w_0()
                    // A long reason takes lines of its own under the title instead of leaving the card.
                    .max_w_full()
                    .gap(px(SPACE_XS))
                    .text_color(color)
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .child(Icon::empty().path(format!("icons/{icon}.svg")).small().flex_shrink_0())
                    .child(div().min_w_0().child(text))
                    .tooltip(super::tip::tip(tip, true)),
            );
        }
        let mut actions = div()
            .flex()
            .flex_wrap()
            .gap(px(SPACE_SM))
            .items_center()
            .min_w_0()
            .max_w_full()
            .when(section["end"] == true, |actions| actions.w_full().justify_end());
        let buttons = section["buttons"].as_array().map_or(&[][..], Vec::as_slice);
        let switch = &section["rows"][0];
        for gear in [false, true] {
            if gear && switch["control"]["type"] == "switch" {
                let key = switch["key"].as_str().unwrap_or_default();
                actions = actions.child(
                    div()
                        .id(("switch-label", index))
                        .flex()
                        .items_center()
                        .gap(px(SPACE_XS))
                        // Its line's own title already names it.
                        .when(switch["label"] != section["title"], |line| {
                            line.child(switch["label"].as_str().unwrap_or_default().to_owned())
                        })
                        .child(self.control(switch, key, cx))
                        .tooltip(super::tip::tip(
                            switch["tip"].as_str().unwrap_or_default().to_owned(),
                            true,
                        )),
                );
            }
            for b in buttons.iter().filter(|b| (b["icon_only"] == true) == gear) {
                actions = actions.child(self.control(&json!({"control":{"type":"buttons","buttons":[b]}}), id, cx));
            }
        }
        let has_actions = !buttons.is_empty() || switch["control"]["type"] == "switch";
        // Only a block with a heading line can take its buttons onto it: one without (a step's footer)
        // keeps them below. Icon-only actions (such as a platform's Settings gear) stay inline when narrow.
        let headed = section["title"].is_string() || state.is_object();
        let only_icons = if switch["control"]["type"] == "switch" {
            buttons.is_empty() && switch["label"] == section["title"]
        } else {
            !buttons.is_empty() && buttons.iter().all(|b| b["icon_only"] == true)
        };
        let inline = connection && headed && (self.fit >= 752. || only_icons);
        let mut footer = Some(actions);
        if inline && has_actions {
            // A step's heading and lines keep their buttons at the right edge, lined up with each other.
            let actions = footer
                .take()
                .unwrap()
                .when(section["indent"] == true || section["step"].is_string(), |actions| {
                    actions.ml_auto()
                });
            header = header.child(actions)
        }
        let empty = section["kind"] == "empty";
        if empty {
            body = super::notice::empty(
                section["icon"].as_str().unwrap_or("list"),
                section["title"].as_str().unwrap_or_default(),
                section["about"].as_str().unwrap_or_default(),
                cx,
            );
        } else if headed {
            body = body.child(header)
        }
        let identity = &section["identity"];
        if let Some(name) = identity["name"].as_str().filter(|n| !n.is_empty()) {
            let size = px(if !card {
                28.
            } else if self.fit < 752. {
                32.
            } else {
                40.
            });
            let mut person = div().flex().items_center().gap(px(SPACE_SM)).min_w_0().flex_wrap();
            person = if let Some(file) = identity["picture"].as_str().filter(|f| !f.is_empty()) {
                person.child(img(std::path::PathBuf::from(file)).size(size).rounded_full())
            } else {
                person.child(Icon::empty().path("icons/user.svg").size(size))
            };
            person = person
                .child(div().font_weight(FontWeight::BOLD).child(name.to_owned()))
                .when_some(identity["handle"].as_str(), |p, handle| {
                    p.child(div().text_color(theme::quiet(cx)).child(handle.to_owned()))
                });
            if !card && has_actions {
                person = person.child(footer.take().unwrap())
            }
            body = body.child(person);
        }
        for key in ["about", "detail", "note"] {
            if empty && key == "about" {
                continue;
            }
            if let Some(text) = section[key].as_str().filter(|t| !t.is_empty()) {
                body = body.child(quiet_lines(
                    text,
                    if key == "about" { FONT_BODY } else { FONT_CAPTION },
                    if key == "about" { LINE_BODY } else { LINE_CAPTION },
                    cx,
                ));
            }
        }
        if section["kind"] == "endpoints" {
            if let Some(table) = &self.endpoints {
                let count = section["rows"].as_array().map_or(0, Vec::len);
                body = body.child(
                    div()
                        .id("webhooks-table")
                        .w_full()
                        .h(px((count + 1) as f32 * CONTROL_HEIGHT + 4.))
                        .on_key_down(cx.listener(|s, event: &KeyDownEvent, window, cx| {
                            if KeyMenu::wanted(&event.keystroke)
                                && s.endpoints.as_ref().is_some_and(|t| Rows::open_key_menu(t, window, cx))
                            {
                                cx.stop_propagation()
                            }
                        }))
                        .child(
                            DataTable::new(table)
                                .bordered(false)
                                .scrollbar_visible(true, false)
                                .header_row_height(px(CONTROL_HEIGHT))
                                .with_size(gpui_kit::component::Size::Size(px(CONTROL_HEIGHT))),
                        ),
                );
            }
        }
        if let Some(actions) = footer.filter(|_| has_actions) {
            if card {
                body = body.flex_1().child(div().flex_1()).child(
                    div()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .pt(px(SPACE_SM))
                        .child(actions),
                )
            } else {
                body = body.child(actions.when(empty, |line| line.justify_center()))
            }
        }
        // A line under a heading (a step's services) sits in from it, under the heading's text.
        let body = body.when(section["indent"] == true && !card, |body| body.pl(px(INDENT)));
        let frame = if card {
            card_frame(index, body, cx)
        } else {
            body.id(SharedString::from(format!("block-{id}")))
        };
        self.section_menu(frame, id, section, cx)
    }

    pub(super) fn section_menu(
        &self,
        frame: Stateful<Div>,
        id: &str,
        section: &Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut items = section["buttons"].as_array().cloned().unwrap_or_default();
        items.extend(section["menu"].as_array().into_iter().flatten().cloned());
        if items.is_empty() {
            return frame.test_support().into_any_element();
        }
        let owner = cx.entity().downgrade();
        let items = std::rc::Rc::new(items);
        let build = move |mut menu: PopupMenu| {
            for b in items.iter() {
                let owner = owner.clone();
                let spec = b.clone();
                menu = menu.item(
                    PopupMenuItem::new(b["label"].as_str().unwrap_or_default().to_owned())
                        .disabled(b["disabled"] == true || b["enabled"] == false)
                        .on_click(move |_, window, cx| {
                            let _ = owner.update(cx, |s, cx| s.press(spec.clone(), window, cx));
                        }),
                );
            }
            menu
        };
        let keyboard = build.clone();
        let key = id.to_owned();
        frame
            .test_support()
            .when(self.menu_id == id, |frame| frame.children(self.key_menu.element()))
            .on_key_down(cx.listener(move |s, event: &KeyDownEvent, window, cx| {
                if KeyMenu::wanted(&event.keystroke) && !window.has_active_dialog(cx) {
                    s.menu_id.clone_from(&key);
                    s.key_menu.open(|menu, _, _| keyboard(menu), window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .context_menu(move |menu, _, _| build(menu))
            .into_any_element()
    }

    fn control(&self, row: &Value, key: &str, cx: &mut Context<Self>) -> AnyElement {
        let control = &row["control"];
        let roomy = matches!(self.domain.as_str(), "settings" | "addons");
        let compact = roomy && self.compact;
        // A narrow window folds the long buttons of an account's lines to their icon.
        let workspace = self.model["tabs"].is_object();
        let fold = !roomy && self.compact && !workspace;
        let buttons = |list: &[Value], cx: &mut Context<Self>| {
            // Never wider than its place: buttons that don't fit on one line go on the next, at the right
            // (at the left with `"start"`).
            let mut line = div()
                .flex()
                .flex_wrap()
                .when(control["start"] != true, |line| line.justify_end())
                .gap_2()
                .flex_shrink_0()
                .max_w_full()
                .when(compact, |line| line.w_full());
            for (index, button) in list.iter().enumerate() {
                let spec = button.clone();
                let label = button["label"].as_str().unwrap_or_default().to_owned();
                let login = spec["id"]
                    .as_str()
                    .is_some_and(|id| id.ends_with("login") || id.ends_with("logout"));
                // A gear and the like are always just their icon (the label is its tooltip).
                let icon_only = (fold && !login && spec["icon"].is_string() && spec["keepLabel"] != true)
                    || spec["icon_only"] == true
                    || spec["iconOnly"] == true;
                let mut widget = Button::new((
                    SharedString::from(format!("{key}-{}", spec["id"].as_str().unwrap_or_default())),
                    index,
                ))
                .small()
                .h(px(CONTROL_HEIGHT))
                .font_weight(FontWeight::NORMAL)
                .min_w(px(if workspace && !icon_only {
                    0.
                } else if icon_only {
                    CONTROL_HEIGHT
                } else if label.chars().count() > 5 {
                    120.
                } else {
                    90.
                }))
                // A column of equal buttons, each as wide as its label needs past that.
                .when(roomy && !compact, |button| {
                    button.min_w(px(if list.len() == 1 { 150. } else { 114. }))
                })
                .when(compact, |button| button.flex_1())
                .map(|button| {
                    super::body::filled(
                        button,
                        spec["icon"].as_str(),
                        (!icon_only).then(|| label.clone()),
                        spec["primary"] == true,
                        cx,
                    )
                })
                .when(icon_only, |button| button.tooltip(label.clone()))
                .when(spec["primary"] == true, |b| b.primary())
                .disabled(spec["enabled"] == false || spec["disabled"] == true)
                .accessibility_label(label);
                if let Some(tip) = spec["tooltip"].as_str() {
                    widget = widget.tooltip(tip.to_owned());
                }
                line = line
                    .child(widget.on_click(
                        cx.listener(move |sections, _, window, cx| sections.press(spec.clone(), window, cx)),
                    ));
            }
            line
        };
        match control["type"].as_str() {
            Some("shortcut") => div()
                .w(px(300.))
                .max_w_full()
                .children(self.shortcut.as_ref().map(|(field, _)| field.clone()))
                .into_any_element(),
            Some("switch") => {
                let key = key.to_owned();
                let mut line = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .when(roomy, |line| line.px(px(SPACE_XS)))
                    .when(roomy && control["button"].is_object(), |line| {
                        line.w(px(180.)).justify_start()
                    });
                line = line.child(
                    Switch::new(SharedString::from(format!("switch-{key}")))
                        .disabled(control["enabled"] == false)
                        .accessibility_label(row["label"].as_str().unwrap_or_default().to_owned())
                        .checked(control["value"] == true)
                        .on_click(cx.listener({
                            let key = key.clone();
                            move |sections, checked: &bool, _, _| sections.set(&key, json!(checked))
                        })),
                );
                if control["button"].is_object() {
                    line = line.child(buttons(std::slice::from_ref(&control["button"]), cx));
                }
                line.into_any_element()
            }
            Some("select") => {
                let mut line = div().flex().flex_wrap().items_center().gap_2().min_w_0().max_w_full();
                if let Some(select) = self.selects.get(key) {
                    line = line.child(
                        div()
                            .when(compact, |select| select.w_full())
                            .when(!compact, |select| select.w(px(if roomy { 200. } else { 230. })))
                            .child(
                                Select::new(select)
                                    .small()
                                    .icon(Icon::empty().path("icons/chevrons-up-down.svg").size(px(16.)))
                                    .h(px(CONTROL_HEIGHT))
                                    .accessibility_label(row["label"].as_str().unwrap_or_default().to_owned()),
                            ),
                    );
                }
                if control["button"].is_object() {
                    line = line.child(buttons(std::slice::from_ref(&control["button"]), cx));
                }
                line.into_any_element()
            }
            Some("text") => match self.inputs.get(key) {
                Some(input) => div()
                    .w(px(230.))
                    .flex_shrink_0()
                    .child(
                        Input::new(input)
                            .small()
                            .min_h(px(CONTROL_HEIGHT))
                            .aria_label(row["label"].as_str().unwrap_or_default().to_owned()),
                    )
                    .into_any_element(),
                None => div().into_any_element(),
            },
            Some("buttons") => buttons(control["buttons"].as_array().map_or(&[], Vec::as_slice), cx).into_any_element(),
            _ => div().into_any_element(),
        }
    }
}

/// The control of row `key` in `model`.
fn control_of<'a>(model: &'a Value, key: &str) -> Option<&'a Value> {
    model["sections"]
        .as_array()?
        .iter()
        .flat_map(|section| section["rows"].as_array().into_iter().flatten())
        .find(|row| row["key"] == key)
        .map(|row| &row["control"])
}

/// A card's frame: rounded, bordered, a shade apart from the page.
fn card_frame(index: usize, content: Div, cx: &App) -> Stateful<Div> {
    div()
        .id(("card", index))
        .flex()
        .flex_col()
        .p(px(SPACE_LG))
        .flex_1()
        .min_w_0()
        .rounded(px(8.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(content)
}

/// A small rounded tag: a category, a stream tag. Longer than its card, it wraps: it is never cut.
fn chip(id: ElementId, icon: Option<&str>, text: String, cx: &App) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .aria_label(text.clone())
        .flex()
        .items_center()
        .gap(px(SPACE_XS))
        .min_h(px(LINE_CAPTION + SPACE_SM))
        .min_w_0()
        .max_w_full()
        .px(px(SPACE_SM))
        .rounded(px((LINE_CAPTION + SPACE_SM) / 2.))
        .bg(cx.theme().muted)
        .text_size(px(FONT_CAPTION))
        .line_height(px(LINE_CAPTION))
        .text_color(cx.theme().foreground)
        .when_some(icon, |chip, icon| {
            chip.child(
                Icon::empty()
                    .path(format!("icons/{icon}.svg"))
                    .size(px(12.))
                    .text_color(super::body::icon_tone(cx))
                    .flex_shrink_0(),
            )
        })
        .child(div().min_w_0().child(text))
}

impl Sections {
    /// A section drawn as a card (`"card": true`): its logo, title and short state (the reason on hover)
    /// on top, then a headline, chips and quiet lines, and its buttons at the bottom under a line.
    fn card(&self, section: &Value, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = &section["state"];
        let (icon, color) = super::health::appearance(state["health"].as_str().unwrap_or_default(), cx);
        let tip = state["tip"]
            .as_str()
            .filter(|tip| !tip.is_empty())
            .map(|tip| SharedString::from(tip.to_owned()));
        let mut header = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .min_h(px(LINE_SECTION_TITLE))
            .flex_wrap()
            .when_some(section["brand"].as_str(), |header, brand| {
                header.child(super::body::brand_logo(
                    SharedString::from(format!("card-brand-{index}")),
                    brand,
                    px(20.),
                    cx,
                ))
            })
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(FONT_SECTION_TITLE))
                    .line_height(px(LINE_SECTION_TITLE))
                    .text_color(theme::strong(cx))
                    .child(section["title"].as_str().unwrap_or_default().to_owned()),
            )
            .child(div().flex_1());
        if state.is_object() {
            header = header.child(
                div()
                    .id(("card-state", index))
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .flex_shrink_0()
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .text_color(color)
                    .child(Icon::empty().path(format!("icons/{icon}.svg")).size(px(14.)))
                    .child(state["text"].as_str().unwrap_or_default().to_owned())
                    .when_some(tip, |state, tip| {
                        state.tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                        })
                    }),
            );
        }
        let mut body = div().flex().flex_col().gap(px(SPACE_SM)).flex_grow(1.);
        if let Some(headline) = section["headline"].as_str() {
            let muted = section["headlineMuted"] == true;
            body = body.child(
                div()
                    .text_size(px(FONT_SECTION_TITLE))
                    .line_height(px(LINE_SECTION_TITLE))
                    .id(("card-headline", index))
                    .tooltip(super::tip::tip(headline.to_owned(), true))
                    .line_clamp(2)
                    .text_color(if muted {
                        crate::theme::quiet(cx)
                    } else {
                        crate::theme::strong(cx)
                    })
                    .child(headline.to_owned()),
            );
        }
        let chips = section["chips"].as_array().cloned().unwrap_or_default();
        if !chips.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(SPACE_SM))
                    .children(chips.iter().enumerate().map(|(chip_index, chip_spec)| {
                        chip(
                            ("chip", (index << 16) + chip_index).into(),
                            chip_spec["icon"].as_str(),
                            chip_spec["text"].as_str().unwrap_or_default().to_owned(),
                            cx,
                        )
                    })),
            );
        }
        for line in section["lines"].as_array().into_iter().flatten() {
            let muted = line["muted"] == true;
            let (size, height) = if muted {
                (FONT_CAPTION, LINE_CAPTION)
            } else {
                (FONT_BODY, LINE_BODY)
            };
            body = body.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(SPACE_SM))
                    .text_size(px(size))
                    .line_height(px(height))
                    .text_color(if muted {
                        crate::theme::quiet(cx)
                    } else {
                        theme.foreground
                    })
                    .when_some(line["icon"].as_str(), |line, icon| {
                        line.child(
                            div().h(px(height)).flex().items_center().flex_shrink_0().child(
                                Icon::empty()
                                    .path(format!("icons/{icon}.svg"))
                                    .size(px(14.))
                                    .text_color(super::body::icon_tone(cx)),
                            ),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .child(line["text"].as_str().unwrap_or_default().to_owned()),
                    ),
            );
        }
        let mut footer = div()
            .flex()
            .flex_wrap()
            .gap(px(SPACE_SM))
            .pt(px(SPACE_MD))
            .border_t_1()
            .border_color(theme.border);
        for (button_index, spec) in section["buttons"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .enumerate()
        {
            let label = spec["label"].as_str().unwrap_or_default().to_owned();
            let id = spec["id"].as_str().unwrap_or_default().to_owned();
            let mut widget = Button::new((SharedString::from(format!("card-{index}-{id}")), button_index))
                .small()
                .h(px(CONTROL_HEIGHT))
                .font_weight(FontWeight::NORMAL)
                .map(|button| super::body::with_body(button, spec["icon"].as_str(), Some(label.clone()), cx))
                .disabled(spec["enabled"] == false)
                .accessibility_label(label);
            if let Some(tooltip) = spec["tooltip"].as_str() {
                widget = widget.tooltip(tooltip.to_owned());
            }
            footer =
                footer
                    .child(widget.on_click(
                        cx.listener(move |sections, _, window, cx| sections.press(spec.clone(), window, cx)),
                    ));
        }
        let frame = card_frame(
            index,
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(SPACE_MD))
                .child(header)
                .child(body)
                .child(footer),
            cx,
        );
        self.section_menu(frame, &format!("card-{index}"), section, cx)
    }
}

/// The parts of a page, to set the gap above each one (docs/UI.md, "Page frame").
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    /// A row of buttons or a search box under the guide.
    Toolbar,
    /// What the page is for, right under its header.
    Guide,
    /// A section or a grid of cards.
    Content,
    /// A quiet note under the content.
    Note,
}

/// The gap above `part` when `before` comes right above it: 12 under a guide and above a note, 8 under a
/// toolbar, 16 between sections.
fn gap_above(before: Part, part: Part) -> f32 {
    match (before, part) {
        (_, Part::Note) | (Part::Guide, _) => SPACE_MD,
        (Part::Toolbar, _) => SPACE_SM,
        _ => SECTION_GAP,
    }
}

/// A row that is only a few words of text (an introduction), maybe with buttons beside it.
fn only_text(row: &Value) -> bool {
    row["about"].as_str().is_some_and(|about| !about.is_empty())
        && row["label"].as_str().is_none_or(str::is_empty)
        && row["value"].is_null()
        && row["status"].is_null()
}

/// Text on lines of its own, in `size` and `height`, quiet.
fn quiet_lines(text: &str, size: f32, height: f32, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .text_size(px(size))
        .line_height(px(height))
        .text_color(theme::quiet(cx))
        .children(text.split('\n').map(|line| div().child(line.to_owned())))
}

/// `el` in `block`, `gap` px under what is there.
fn stack<P: ParentElement>(mut block: P, gap: f32, el: impl IntoElement) -> P {
    block.extend([div().mt(px(gap)).w_full().child(el).into_any_element()]);
    block
}

impl Render for Sections {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.compact = f32::from(window.viewport_size().width) < 700.;
        if self.model["studio"].is_object() {
            return self.render_studio(window, cx);
        }
        if self.making() {
            return self.render_maker(window, cx);
        }
        // Settings is laid out roomier than the other pages.
        let roomy = matches!(self.domain.as_str(), "settings" | "addons");
        let mut parts: Vec<(Part, AnyElement)> = Vec::new();
        let model = self.model.clone();
        let mut sections = model["sections"].as_array().map_or(&[][..], Vec::as_slice);
        let mut found = Vec::new();
        if let Some(search) = self.search.as_ref().filter(|_| self.model["coreSearch"] != true) {
            parts.push((
                Part::Toolbar,
                Input::new(search)
                    .small()
                    .min_h(px(CONTROL_HEIGHT))
                    .prefix(Icon::empty().path("icons/search.svg").small())
                    .aria_label(self.model["searchHint"].as_str().unwrap_or_default().to_owned())
                    .into_any_element(),
            ));
            let query = search.read(cx).value().trim().to_lowercase();
            if !query.is_empty() {
                found.extend_from_slice(sections);
                for section in &mut found {
                    let title_matches = section["title"]
                        .as_str()
                        .is_some_and(|title| title.to_lowercase().contains(&query));
                    if !title_matches {
                        if let Some(rows) = section["rows"].as_array_mut() {
                            rows.retain(|row| {
                                ["label", "about", "tip"].iter().any(|key| {
                                    row[key]
                                        .as_str()
                                        .is_some_and(|text| text.to_lowercase().contains(&query))
                                })
                            });
                        }
                    }
                }
                found.retain(|section| section["rows"].as_array().is_some_and(|rows| !rows.is_empty()));
                sections = &found;
                if sections.is_empty() {
                    let msg = crate::i18n::tr("lists.no_matches");
                    parts.push((
                        Part::Content,
                        div()
                            .id("sections-no-matches")
                            .test_support()
                            .aria_label(msg)
                            .child(super::notice::info(msg, cx))
                            .into_any_element(),
                    ));
                }
            }
        }
        // Cards sit side by side, two to a row when there is room.
        let width = f32::from(window.viewport_size().width);
        let in_dialog = self.route.ends_with(":dialog");
        let columns = if !in_dialog
            && (if self.model["tabs"].is_object() {
                self.fit >= 752.
            } else {
                width >= 1000.
            }) {
            2
        } else {
            1
        };
        // Cards of rows go two to a row only on a very wide window: their lines need the room.
        let wide_columns = if !in_dialog && width >= 1600. { 2 } else { 1 };
        let mut cards: Vec<AnyElement> = Vec::new();
        // Cards holding rows (an account's) are wider than the others.
        let mut wide = false;
        let grid = |cards: &mut Vec<AnyElement>, wide: &mut bool| {
            let columns = if std::mem::take(wide) { wide_columns } else { columns };
            let mut grid = div().flex().flex_col().gap(px(SPACE_MD)).w_full();
            let mut drained: Vec<AnyElement> = std::mem::take(cards);
            let columns = columns.min(drained.len());
            while !drained.is_empty() {
                let rest = drained.split_off(drained.len().min(columns));
                let row_cards = std::mem::replace(&mut drained, rest);
                // A single card can use the full row. Keep columns aligned in larger grids.
                let short = columns - row_cards.len();
                let row = div()
                    .flex()
                    .gap(px(SPACE_MD))
                    .w_full()
                    .children(
                        row_cards
                            .into_iter()
                            .map(|card| div().flex().flex_1().min_w_0().child(card)),
                    )
                    .children((0..short).map(|_| div().flex_1()));
                grid = grid.child(row);
            }
            grid.into_any_element()
        };
        for (section_index, section) in sections.iter().enumerate() {
            if section["mirror"].is_object() {
                continue;
            }
            if matches!(
                section["kind"].as_str(),
                Some("connection" | "identity" | "channel" | "service" | "heading" | "endpoints" | "empty" | "banner")
            ) {
                if !cards.is_empty()
                    && (section["card"] != true || sections[section_index - 1]["group"] != section["group"])
                {
                    parts.push((Part::Content, grid(&mut cards, &mut wide)));
                }
                let block = self.workspace_block(section, section_index, cx);
                if section["card"] == true {
                    cards.push(block)
                } else {
                    parts.push((Part::Content, block))
                }
                continue;
            }
            // A card of rows draws its section as usual, inside the card's frame.
            let boxed = section["card"] == true && section["rows"].is_array();
            let after_cards = section_index > 0 && sections[section_index - 1]["card"] == true;
            if section["card"] == true && !boxed {
                cards.push(self.card(section, section_index, cx));
                continue;
            }
            if !cards.is_empty() && !boxed {
                parts.push((Part::Content, grid(&mut cards, &mut wide)));
            }
            let title = section["title"].as_str().unwrap_or_default().to_owned();
            let titled = !title.is_empty();
            // A platform's section: its brand and state on the heading's line.
            let plat = section["inline"] == true && section["brand"].is_string();
            // A heading shows only on a page with more than one section, and never repeats the page's
            // title; a platform's (with its state) always does.
            let carries_state = section["inline"] == true && section["rows"][0]["status"].is_object();
            let framed = !self.page_title.is_empty();
            let heading_shown = !framed
                || plat
                || carries_state
                || (sections.len() > 1 && title.to_lowercase() != self.page_title.to_lowercase());
            // An inline section puts its first row's state and button on the heading's line.
            let inline = section["inline"] == true;
            let mut rows = section["rows"].as_array().map_or(&[][..], Vec::as_slice);
            // The page's introduction goes under its header as the guide; its buttons, as a toolbar.
            if section_index == 0 && !titled && !boxed && rows.first().is_some_and(only_text) {
                let lead = &rows[0];
                parts.push((
                    Part::Guide,
                    quiet_lines(lead["about"].as_str().unwrap_or_default(), FONT_BODY, LINE_BODY, cx)
                        .into_any_element(),
                ));
                if lead["control"].is_object() {
                    let key = format!("~{section_index}.0");
                    parts.push((
                        Part::Toolbar,
                        div().flex().child(self.control(lead, &key, cx)).into_any_element(),
                    ));
                }
                rows = &rows[1..];
                if rows.is_empty() {
                    continue;
                }
            }
            // A note under the cards stays quiet and small.
            if after_cards
                && !titled
                && !boxed
                && rows.len() == 1
                && only_text(&rows[0])
                && !rows[0]["control"].is_object()
            {
                parts.push((
                    Part::Note,
                    quiet_lines(
                        rows[0]["about"].as_str().unwrap_or_default(),
                        FONT_CAPTION,
                        LINE_CAPTION,
                        cx,
                    )
                    .into_any_element(),
                ));
                continue;
            }
            let mut block = div().flex().flex_col().w_full();
            // Whether anything is in the block yet, and whether only its heading is.
            let (mut placed, mut after_heading) = (false, false);
            let mut heading = div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .h(px(LINE_SECTION_TITLE))
                .font_weight(FontWeight::BOLD)
                .text_size(px(FONT_SECTION_TITLE))
                .line_height(px(LINE_SECTION_TITLE))
                .text_color(theme::strong(cx));
            if let Some(brand) = section["brand"].as_str() {
                heading = heading.child(
                    img(format!("brands/{brand}.svg"))
                        .id(("brand", section_index))
                        .size(px(LINE_SECTION_TITLE))
                        .flex_shrink_0(),
                );
            } else if let Some(icon) = section["icon"].as_str().filter(|icon| !icon.is_empty()) {
                heading = heading.child(Icon::empty().path(format!("icons/{icon}.svg")).small());
            }
            if !title.is_empty() && heading_shown && !in_dialog {
                if let (true, Some(first)) = (inline, rows.first().filter(|row| row["status"].is_object())) {
                    let (icon, color) =
                        super::health::appearance(first["status"]["health"].as_str().unwrap_or_default(), cx);
                    heading = heading
                        .h(px(CONTROL_HEIGHT))
                        .child(
                            div()
                                .min_w(px(if plat { PLATFORM_NAME_WIDTH } else { LABEL_WIDTH }))
                                .flex_shrink_0()
                                .child(title),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SPACE_SM))
                                .flex_1()
                                .font_weight(FontWeight::NORMAL)
                                .text_size(px(FONT_BODY))
                                .line_height(px(LINE_BODY))
                                .text_color(color)
                                .min_w_0()
                                .overflow_hidden()
                                .child(Icon::empty().path(format!("icons/{icon}.svg")).small().flex_shrink_0())
                                .child({
                                    let st = first["status"]["text"].as_str().unwrap_or_default().to_owned();
                                    let st_tip = st.clone();
                                    div()
                                        .id(SharedString::from(format!("card-st-{section_index}")))
                                        .min_w_0()
                                        .truncate()
                                        .child(st)
                                        .when(!st_tip.is_empty(), |el| {
                                            el.tooltip(move |window, cx| {
                                                gpui_kit::component::tooltip::Tooltip::new(st_tip.clone())
                                                    .build(window, cx)
                                            })
                                        })
                                }),
                        );
                    if first["control"].is_object() {
                        let key = format!("~{section_index}.0");
                        heading = heading.child(
                            div()
                                .flex()
                                .font_weight(FontWeight::NORMAL)
                                .text_size(px(FONT_BODY))
                                .line_height(px(LINE_BODY))
                                .child(self.control(first, &key, cx)),
                        );
                    }
                    rows = &rows[1..];
                } else {
                    heading = heading.child(title);
                }
                block = block.child(heading);
                (placed, after_heading) = (true, true);
            }
            if let Some(tiles) = section["tiles"].as_array() {
                block = stack(
                    block,
                    if placed { SPACE_SM } else { 0. },
                    self.tiles(tiles, section_index, cx),
                );
                (placed, after_heading) = (true, false);
            }
            // A flow section lays its inputs side by side on one line, each with its label.
            let flow = section["flow"] == true;
            let mut flowing: Vec<AnyElement> = Vec::new();
            for (row_index, row) in rows.iter().enumerate() {
                // A row without a key still needs its own element ids (two Edit buttons must not share one).
                let key = match row["key"].as_str().filter(|key| !key.is_empty()) {
                    Some(key) => key.to_owned(),
                    None => format!("~{section_index}.{row_index}"),
                };
                let label = row["label"].as_str().unwrap_or_default().to_owned();
                let about = row["about"].as_str().unwrap_or_default().to_owned();
                if let (true, Some(input)) = (flow, self.inputs.get(&key).filter(|_| row["control"]["type"] == "text"))
                {
                    flowing.push(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_SM))
                            .flex_1()
                            .min_w_0()
                            .child(div().flex_shrink_0().child(label))
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(input)
                                        .small()
                                        .min_h(px(CONTROL_HEIGHT))
                                        .aria_label(row["label"].as_str().unwrap_or_default().to_owned()),
                                ),
                            )
                            .into_any_element(),
                    );
                    continue;
                }
                if !flowing.is_empty() {
                    let line = div()
                        .flex()
                        .gap(px(SPACE_MD))
                        .w_full()
                        .min_h(px(CONTROL_HEIGHT))
                        .children(flowing.drain(..));
                    block = stack(block, if placed { SPACE_SM } else { 0. }, line);
                    (placed, after_heading) = (true, false);
                }
                // An introduction alone in its row: a note under its heading sits close to it.
                let about_only = !about.is_empty()
                    && (!titled || inline)
                    && label.is_empty()
                    && row["value"].is_null()
                    && row["status"].is_null()
                    && !row["control"].is_object();
                let logo = row["logo"] == true;
                let mut text = div().flex().flex_col().flex_1().min_w_0();
                let value = row["value"].as_str().map(str::to_owned);
                // A platform's channel is one wide button: it shows the channel and opens the picker.
                let pick = row["control"]["buttons"][0].clone();
                let channel = plat && key.ends_with(".channel") && pick.is_object();
                if let (true, Some(value)) = (channel, value.clone()) {
                    let spec = pick.clone();
                    // The channel's picture when it is known, else the search icon.
                    let face = row["picture"]
                        .as_str()
                        .filter(|file| !file.is_empty())
                        .map(std::path::PathBuf::from);
                    text = text.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_MD))
                            .child(
                                div()
                                    .w(px(LABEL_WIDTH))
                                    .flex_shrink_0()
                                    .text_right()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(label),
                            )
                            .child(
                                Button::new((SharedString::from(format!("{key}-pick")), 0usize))
                                    .small()
                                    .text_size(px(FONT_BODY))
                                    .h(px(CONTROL_HEIGHT))
                                    .w(px(220.))
                                    .when(face.is_none(), |button| {
                                        button.icon(Icon::empty().path("icons/search.svg")).label(value.clone())
                                    })
                                    .when_some(face, |button, face| {
                                        let tone = super::body::icon_tone(cx);
                                        button.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(SPACE_SM))
                                                .child(
                                                    img(face)
                                                        .size(px(18.))
                                                        .rounded_full()
                                                        .object_fit(ObjectFit::Cover)
                                                        .with_fallback(move || {
                                                            Icon::empty()
                                                                .path("icons/search.svg")
                                                                .size(px(14.))
                                                                .text_color(tone)
                                                                .into_any_element()
                                                        }),
                                                )
                                                .child(value.clone()),
                                        )
                                    })
                                    .accessibility_label(value)
                                    .on_click(cx.listener(move |sections, _, window, cx| {
                                        sections.press(spec.clone(), window, cx)
                                    })),
                            )
                            // Whose channel it is, beside the button.
                            .child({
                                let about_tip = about.clone();
                                div()
                                    .id(SharedString::from(format!("about-{key}")))
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(FONT_CAPTION))
                                    .line_height(px(LINE_CAPTION))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(about.clone())
                                    .when(!about_tip.is_empty(), |el| {
                                        el.tooltip(move |window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(about_tip.clone())
                                                .build(window, cx)
                                        })
                                    })
                            }),
                    );
                } else if let Some(value) = value {
                    // A labelled value (an account, a channel): the label stays in a quiet column.
                    let muted = row["muted"] == true;
                    text = text.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_MD))
                            .child(
                                div()
                                    .w(px(LABEL_WIDTH))
                                    .flex_shrink_0()
                                    .when(plat, |label| label.text_right())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(SPACE_SM))
                                    .when(
                                        plat && (key.ends_with(".account") || key.ends_with(".bot"))
                                            && row["picture"].is_null(),
                                        // No picture (yet): a person in its place; none when nobody's logged in.
                                        |line| {
                                            line.child(
                                                div()
                                                    .size(px(PICTURE))
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .when(!muted, |place| {
                                                        place.rounded_full().bg(cx.theme().muted).child(
                                                            Icon::empty()
                                                                .path("icons/user-round.svg")
                                                                .size(px(14.))
                                                                .text_color(super::body::icon_tone(cx)),
                                                        )
                                                    }),
                                            )
                                        },
                                    )
                                    .when_some(row["picture"].as_str(), |line, file| {
                                        let pic_size = if plat { PICTURE } else { 20. };
                                        let muted_bg = cx.theme().muted;
                                        let tone = super::body::icon_tone(cx);
                                        line.child(
                                            img(std::path::PathBuf::from(file))
                                                .id(SharedString::from(format!("picture-{key}")))
                                                .size(px(pic_size))
                                                .rounded_full()
                                                .flex_shrink_0()
                                                .object_fit(ObjectFit::Cover)
                                                .with_fallback(move || {
                                                    div()
                                                        .size(px(pic_size))
                                                        .rounded_full()
                                                        .bg(muted_bg)
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            Icon::empty()
                                                                .path("icons/user-round.svg")
                                                                .size(px(14.))
                                                                .text_color(tone),
                                                        )
                                                        .into_any_element()
                                                }),
                                        )
                                    })
                                    .child({
                                        let val_tip = value.clone();
                                        div()
                                            .id(SharedString::from(format!("val-{key}")))
                                            .min_w_0()
                                            .truncate()
                                            .when(muted, |v| v.text_color(cx.theme().muted_foreground))
                                            .child(value)
                                            .when(!val_tip.is_empty(), |el| {
                                                el.tooltip(move |window, cx| {
                                                    gpui_kit::component::tooltip::Tooltip::new(val_tip.clone())
                                                        .build(window, cx)
                                                })
                                            })
                                    }),
                            ),
                    );
                } else if let (true, Some(status)) = (plat && !label.is_empty(), row["status"].as_object()) {
                    // A state beside its label, in the same columns as an account's value.
                    let (icon, color) = super::health::appearance(status["health"].as_str().unwrap_or_default(), cx);
                    text = text.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_MD))
                            .child(
                                div()
                                    .w(px(LABEL_WIDTH))
                                    .flex_shrink_0()
                                    .text_right()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(SPACE_SM))
                                    .flex_1()
                                    .min_w_0()
                                    .when(row["picture"].is_null() && !key.ends_with(".sending"), |line| {
                                        line.pl(px(PICTURE + SPACE_SM))
                                    })
                                    .when(row["picture"].is_null() && key.ends_with(".sending"), |line| {
                                        // The browser account has no picture yet: a person in its place.
                                        line.child(
                                            div()
                                                .size(px(PICTURE))
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded_full()
                                                .bg(cx.theme().muted)
                                                .child(
                                                    Icon::empty()
                                                        .path("icons/user-round.svg")
                                                        .size(px(14.))
                                                        .text_color(super::body::icon_tone(cx)),
                                                ),
                                        )
                                    })
                                    .when_some(row["picture"].as_str(), |line, file| {
                                        let muted_bg = cx.theme().muted;
                                        let tone = super::body::icon_tone(cx);
                                        line.child(
                                            img(std::path::PathBuf::from(file))
                                                .id(SharedString::from(format!("picture-{key}")))
                                                .size(px(PICTURE))
                                                .rounded_full()
                                                .flex_shrink_0()
                                                .object_fit(ObjectFit::Cover)
                                                .with_fallback(move || {
                                                    div()
                                                        .size(px(PICTURE))
                                                        .rounded_full()
                                                        .bg(muted_bg)
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            Icon::empty()
                                                                .path("icons/user-round.svg")
                                                                .size(px(14.))
                                                                .text_color(tone),
                                                        )
                                                        .into_any_element()
                                                }),
                                        )
                                    })
                                    .text_color(color)
                                    .child(Icon::empty().path(format!("icons/{icon}.svg")).small().flex_shrink_0())
                                    .child({
                                        let st = status["text"].as_str().unwrap_or_default().to_owned();
                                        let st_tip = st.clone();
                                        div()
                                            .id(SharedString::from(format!("st-{key}")))
                                            .min_w_0()
                                            .truncate()
                                            .child(st)
                                            .when(!st_tip.is_empty(), |el| {
                                                el.tooltip(move |window, cx| {
                                                    gpui_kit::component::tooltip::Tooltip::new(st_tip.clone())
                                                        .build(window, cx)
                                                })
                                            })
                                    }),
                            ),
                    );
                } else if let Some(status) = row["status"].as_object() {
                    if !label.is_empty() {
                        text = text.child(div().font_weight(FontWeight::BOLD).child(label));
                    }
                    let (icon, color) = super::health::appearance(status["health"].as_str().unwrap_or_default(), cx);
                    text = text.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_SM))
                            .text_color(color)
                            .child(Icon::empty().path(format!("icons/{icon}.svg")).small().flex_shrink_0())
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .child(status["text"].as_str().unwrap_or_default().to_owned()),
                            ),
                    );
                } else if !label.is_empty() {
                    text = text.child(
                        div()
                            .id(SharedString::from(format!("label-{key}")))
                            .test_support()
                            .when(logo, |label| {
                                label
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(FONT_SECTION_TITLE))
                                    .line_height(px(LINE_SECTION_TITLE))
                            })
                            .child(label),
                    );
                }
                if !about.is_empty() && !channel {
                    text = text.child(
                        quiet_lines(&about, FONT_CAPTION, LINE_CAPTION, cx)
                            .when(!about_only, |about| about.mt(px(SPACE_XS))),
                    );
                }
                if let Some(percent) = row["progress"].as_f64() {
                    text = text.child(
                        div()
                            .id(SharedString::from(format!("progress-{key}")))
                            .test_support()
                            .mt(px(SPACE_XS))
                            .child(super::health::bar(percent as f32, cx)),
                    );
                }
                let mut line = div()
                    .flex()
                    .items_center()
                    .gap(px(if roomy { SPACE_LG } else { SPACE_MD }))
                    .min_h(px(CONTROL_HEIGHT))
                    .w_full();
                // Narrow: a select or buttons go under the text, a switch stays beside it.
                let stacked = roomy && self.compact && row["control"].is_object() && row["control"]["type"] != "switch";
                if stacked {
                    line = line.flex_col().items_stretch().gap(px(SPACE_SM));
                }
                if roomy && logo {
                    text = text.self_start();
                }
                if logo {
                    line = line
                        .min_h(px(64.))
                        .child(img("brands/streamerz.svg").id("app-logo").size(px(56.)).flex_shrink_0());
                } else if let Some(brand) = row["brand"].as_str().filter(|b| !b.is_empty()) {
                    line = line.child(super::body::brand_logo(
                        SharedString::from(format!("logo-{key}")),
                        brand,
                        px(CONTROL_HEIGHT),
                        cx,
                    ));
                } else if let Some(icon) = row["icon"].as_str().filter(|i| !i.is_empty()) {
                    line = line.child(super::body::brand_logo(
                        SharedString::from(format!("logo-{key}")),
                        icon,
                        px(CONTROL_HEIGHT),
                        cx,
                    ));
                }
                // Text keeps a readable width beside its buttons: when both don't fit, the buttons go under
                // it, at the right, instead of squeezing it to a word per line.
                let beside = row["control"].is_object() && !channel;
                let has_text = row["label"].as_str().is_some_and(|label| !label.is_empty())
                    || !about.is_empty()
                    || row["value"].is_string()
                    || row["status"].is_object();
                if beside && has_text && !roomy {
                    line = line.flex_wrap();
                    text = text.min_w(px(200.));
                }
                // A shortcut grows under its button (guidance, the manual list): the label stays beside
                // that button, its short words giving up room before it would go under them.
                if row["control"]["type"] == "shortcut" && !stacked {
                    line = line.items_start();
                    text = text.min_w(px(120.)).min_h(px(CONTROL_HEIGHT)).justify_center();
                }
                line = line.child(text);
                if beside {
                    line = line.child(div().ml_auto().max_w_full().child(self.control(row, &key, cx)));
                }
                let gap = match (placed, after_heading && about_only) {
                    (false, _) => 0.,
                    (true, true) => SPACE_XS,
                    (true, false) => SPACE_SM,
                };
                block = stack(block, gap, line);
                (placed, after_heading) = (true, false);
            }
            if !flowing.is_empty() {
                let line = div()
                    .flex()
                    .gap(px(SPACE_MD))
                    .w_full()
                    .min_h(px(CONTROL_HEIGHT))
                    .children(flowing.drain(..));
                block = stack(block, if placed { SPACE_SM } else { 0. }, line);
            }
            if boxed {
                wide = true;
                cards.push(card_frame(section_index, block, cx).test_support().into_any_element());
            } else {
                parts.push((Part::Content, block.into_any_element()));
            }
        }
        if !cards.is_empty() {
            parts.push((Part::Content, grid(&mut cards, &mut wide)));
        }
        let mut page = div()
            .id(SharedString::from(format!("sections-{}", self.domain)))
            .flex()
            .flex_col()
            .w_full()
            .when(
                self.domain == "faces" && self.model["sections"][0]["mirror"].is_object(),
                |page| {
                    page.on_drop(cx.listener(|page, paths: &ExternalPaths, window, cx| {
                        if let Some(path) = paths.paths().first() {
                            page.take_file(path, window, cx);
                        }
                    }))
                },
            );
        let mut before = None;
        for (part, el) in parts {
            let gap = before.map_or(0., |before| gap_above(before, part));
            page = stack(page, gap, el);
            before = Some(part);
        }
        page.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{gap_above, only_text, Part};
    use serde_json::json;

    #[test]
    fn gaps_follow_the_page_pattern() {
        // A guide is 12 from what follows, a toolbar 8, sections 16 apart, a note 12 under its content.
        assert_eq!(gap_above(Part::Guide, Part::Content), 12.);
        assert_eq!(gap_above(Part::Guide, Part::Toolbar), 12.);
        assert_eq!(gap_above(Part::Toolbar, Part::Content), 8.);
        assert_eq!(gap_above(Part::Content, Part::Content), 16.);
        assert_eq!(gap_above(Part::Content, Part::Note), 12.);
    }

    #[test]
    fn an_introduction_is_a_row_of_only_text() {
        assert!(only_text(&json!({"about": "Pick whose chat to read."})));
        assert!(only_text(&json!({"about": "Hint", "control": {"type": "buttons"}})));
        assert!(!only_text(&json!({"about": "Hint", "label": "Theme"})));
        assert!(!only_text(&json!({"about": "Hint", "value": "x"})));
        assert!(!only_text(&json!({"label": "Theme"})));
    }

    #[cfg(feature = "test-support")]
    mod ui {
        use super::super::Sections;
        use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
        use gpui_kit::{
            div, px, size, AppContext, Bounds, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext,
            Window, WindowBounds, WindowOptions,
        };
        use serde_json::json;

        struct SectionsHost(Option<Entity<Sections>>);
        impl Render for SectionsHost {
            fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
                div().size_full().p_4().children(self.0.clone())
            }
        }

        #[gpui_kit::test]
        fn the_stream_page_asks_one_live_picture_per_canvas_on_screen_only_when_focused(cx: &mut TestAppContext) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let canvas = |id: &str, w: u64, h: u64, sample: bool| {
                json!({"id": id, "name": id, "size": {"width": w, "height": h}, "inspectedId": format!("s-{id}"),
                    "canSample": sample, "scenes": [{"id": format!("s-{id}"), "name": "Scene", "items": []}]})
            };
            let model = json!({"domain": "stream", "sections": [], "studio": {
                "connectionId": "c1", "generation": 4, "revision": 1, "state": "ready",
                "canvases": [canvas("main", 1920, 1080, true), canvas("cv", 1080, 1920, false)],
                "preview": {"mode": "raw", "quality": 1},
                "secondaryCanvasId": "cv", "connections": [], "mixer": [], "transport": {}}});
            let host_slot: std::rc::Rc<std::cell::RefCell<Option<Entity<SectionsHost>>>> = Default::default();
            let s = host_slot.clone();
            let window = cx.update(|cx| {
                let bounds = Bounds {
                    origin: gpui_kit::Point::default(),
                    size: size(px(1280.), px(820.)),
                };
                let (window, _) = gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    cx,
                    move |_, cx| {
                        let host = cx.new(|_| SectionsHost(None));
                        *s.borrow_mut() = Some(host.clone());
                        host
                    },
                )
                .expect("open test window");
                window.downcast::<gpui_kit::base::Root>().expect("root window")
            });
            let host = host_slot.borrow().clone().expect("host created");
            crate::SENT.with_borrow_mut(Vec::clear);
            cx.update_window(window.into(), |_, window, cx| {
                let sections = cx.new(|cx| Sections::new(model, "stream".into(), window, cx));
                host.update(cx, |host, cx| {
                    host.0 = Some(sections);
                    cx.notify();
                });
            })
            .unwrap();
            let frames = || {
                crate::SENT.with_borrow(|sent| {
                    sent.iter()
                        .filter(|r| r["request"] == "StreamerzStudioFrame" && r["canvasId"].is_string())
                        .cloned()
                        .collect::<Vec<_>>()
                })
            };
            let render = |cx: &mut TestAppContext| {
                for _ in 0..2 {
                    cx.update_window(window.into(), |_, window, cx| window.render_frame(cx))
                        .unwrap();
                    cx.run_until_parked();
                }
            };
            // A window in the background asks OBS for nothing.
            render(cx);
            assert!(frames().is_empty(), "{:?}", frames());
            cx.update_window(window.into(), |_, window, _| window.activate_window())
                .unwrap();
            cx.run_until_parked();
            render(cx);
            // The main canvas asks once (a second frame waits for the first); a canvas OBS can't picture asks nothing.
            let asked = frames();
            assert_eq!(asked.len(), 1, "{asked:?}");
            assert_eq!(asked[0]["canvasId"], "main");
            assert_eq!(asked[0]["sceneId"], "s-main");
            assert_eq!(asked[0]["generation"], 4);
            assert!(asked[0]["maxEdge"].as_u64().is_some_and(|e| (320..=1280).contains(&e)));
        }

        /// OBS's picture redrew the whole page around it, 30 times a second.
        #[gpui_kit::test]
        fn a_new_obs_picture_leaves_the_page_alone(cx: &mut TestAppContext) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let model = json!({"domain": "stream", "sections": [], "studio": {
                "connectionId": "c1", "generation": 4, "revision": 1, "state": "ready",
                "canvases": [{"id": "main", "name": "main", "size": {"width": 1920, "height": 1080}, "inspectedId": "s1",
                    "canSample": true, "scenes": [{"id": "s1", "name": "Scene", "items": []}]}],
                "preview": {"mode": "raw", "quality": 1}, "connections": [], "transport": {},
                "mixer": [{"id": "m1", "name": "Mic", "volumeDb": 0, "actions": [{}, {}, {}]}]}});
            let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<SectionsHost>>>> = Default::default();
            let keep = slot.clone();
            let window = cx.update(|cx| {
                let (window, _) = gpui_kit::open_window(WindowOptions::default(), cx, move |_, cx| {
                    let host = cx.new(|_| SectionsHost(None));
                    *keep.borrow_mut() = Some(host.clone());
                    host
                })
                .expect("open test window");
                window
            });
            let page = cx
                .update_window(window, |_, window, cx| {
                    window.activate_window();
                    let page = cx.new(|cx| Sections::new(model, "stream".into(), window, cx));
                    page.update(cx, |page, cx| page.layers(cx));
                    slot.borrow().as_ref().unwrap().update(cx, |host, cx| {
                        host.0 = Some(page.clone());
                        cx.notify();
                    });
                    page
                })
                .unwrap();
            cx.run_until_parked();
            let told = std::rc::Rc::new(std::cell::Cell::new(0));
            let count = told.clone();
            let _watch = cx.update(|cx| cx.observe(&page, move |_, _| count.set(count.get() + 1)));
            let mut picture = |scene: &str| {
                told.set(0);
                page.update(cx, |page, cx| page.test_picture("main", scene, cx));
                cx.run_until_parked();
                cx.update_window(window, |_, window, cx| window.render_frame(cx))
                    .unwrap();
                (told.get() > 0, page.read_with(cx, |page, cx| page.test_places(cx)))
            };
            // The mat, then the mat and the picture; the levels' place is over the page.
            assert_eq!(picture("s0"), (true, [1, 1]), "a picture of another scene waits");
            assert_eq!(picture("s1"), (true, [2, 1]), "the first of this scene");
            assert_eq!(picture("s1"), (false, [2, 1]), "the next ones redraw only their layer");
            assert!(page.read_with(cx, |page, _| page.is_live()));
        }

        #[gpui_kit::test]
        fn the_drawn_view_asks_obs_only_for_the_layers_it_cannot_draw(cx: &mut TestAppContext) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let item = |id: u64, name: &str, category: &str| {
                json!({"id": format!("l{id}"), "sourceId": format!("i-{name}"), "name": name, "category": category,
                    "visible": true, "sourceSize": {"width": 640, "height": 360}, "settingsRev": 0,
                    "geometry": {"frame": {"x": 100 * id, "y": 0, "width": 640, "height": 360, "rotation": 0},
                        "content": {"x": 0, "y": 0, "width": 640, "height": 360},
                        "crop": {"left": 0, "top": 0, "right": 0, "bottom": 0},
                        "corners": [[100 * id, 0], [100 * id + 640, 0], [100 * id + 640, 360], [100 * id, 360]]}})
            };
            let model = json!({"domain": "stream", "sections": [], "studio": {
                "connectionId": "c1", "generation": 4, "revision": 1, "state": "ready",
                "canvases": [{"id": "main", "name": "main", "size": {"width": 1920, "height": 1080},
                    "inspectedId": "s-main", "canSample": true, "scenes": [{"id": "s-main", "name": "Scene",
                    "items": [item(1, "Cam", "camera"), item(2, "Logo", "image"), item(3, "Fill", "color")]}]}],
                "preview": {"mode": "drawn", "layerFps": 2}, "connections": [], "mixer": [], "transport": {}}});
            let host_slot: std::rc::Rc<std::cell::RefCell<Option<Entity<SectionsHost>>>> = Default::default();
            let s = host_slot.clone();
            let window = cx.update(|cx| {
                let bounds = Bounds {
                    origin: gpui_kit::Point::default(),
                    size: size(px(1280.), px(820.)),
                };
                let (window, _) = gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    cx,
                    move |_, cx| {
                        let host = cx.new(|_| SectionsHost(None));
                        *s.borrow_mut() = Some(host.clone());
                        host
                    },
                )
                .expect("open test window");
                window.downcast::<gpui_kit::base::Root>().expect("root window")
            });
            let host = host_slot.borrow().clone().expect("host created");
            crate::SENT.with_borrow_mut(Vec::clear);
            cx.update_window(window.into(), |_, window, cx| {
                window.activate_window();
                let sections = cx.new(|cx| Sections::new(model, "stream".into(), window, cx));
                host.update(cx, |host, cx| {
                    host.0 = Some(sections);
                    cx.notify();
                });
            })
            .unwrap();
            cx.run_until_parked();
            for _ in 0..2 {
                cx.update_window(window.into(), |_, window, cx| window.render_frame(cx))
                    .unwrap();
                cx.run_until_parked();
            }
            let sent = crate::SENT.with_borrow(Clone::clone);
            let pictures: Vec<_> = sent
                .iter()
                .filter(|r| r["request"] == "StreamerzStudioFrame" && r["canvasId"].is_string())
                .collect();
            // The camera alone: no picture of the whole canvas, the colour is drawn, the image waits for its file.
            assert_eq!(pictures.len(), 1, "{pictures:?}");
            assert_eq!(pictures[0]["source"], "Cam");
            assert!(pictures[0]["maxEdge"].as_u64().is_some_and(|e| (64..=960).contains(&e)));
            // The picture file's settings are read once, for the drawn view to draw it itself.
            let reads: Vec<_> = sent.iter().filter(|r| r["textPreview"] == true).collect();
            assert_eq!(reads.len(), 1, "{reads:?}");
            assert_eq!(reads[0]["names"], json!(["Logo"]));
        }

        #[gpui_kit::test]
        fn a_card_fills_its_dialog_even_in_a_wide_window(cx: &mut TestAppContext) {
            let (window, host) = cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
                let bounds = Bounds {
                    origin: gpui_kit::Point::default(),
                    size: size(px(1700.), px(650.)),
                };
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    cx,
                    |_, cx| cx.new(|_| DialogHost(None)),
                )
                .expect("open test window")
            });
            cx.update_window(window, |_, window, cx| {
                let model = json!({"domain": "tiktok_sending", "sections": [{"card": true, "rows": [
                    {"about": "Extension setup"}, {"label": "Address", "value": "ws://127.0.0.1:8090"}
                ]}, {"rows": [{"about": "Browser list"}]}]});
                let sections = cx.new(|cx| Sections::new(model, "accounts:dialog".into(), window, cx));
                host.update(cx, |host, cx| {
                    host.0 = Some(sections);
                    cx.notify();
                });
                window.render_frame(cx);
                assert!(window.viewport_size().width >= px(1600.));
                assert_eq!(window.find(("card", 0_usize)).bounds().size.width, px(520.));
            })
            .unwrap();
        }

        /// A tag longer than its card wraps inside it: none of its words are cut off.
        #[gpui_kit::test]
        fn a_long_chip_wraps_inside_its_card(cx: &mut TestAppContext) {
            let (window, host) = cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
                gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| DialogHost(None)))
                    .expect("open test window")
            });
            let long = "a very long stream category ".repeat(12).trim().to_owned();
            cx.update_window(window, |_, window, cx| {
                let model = json!({"domain": "stream", "sections": [{"card": true, "title": "Twitch",
                    "chips": [{"text": "short"}, {"icon": "layers", "text": long}]}]});
                let sections = cx.new(|cx| Sections::new(model, "stream".into(), window, cx));
                host.update(cx, |host, cx| {
                    host.0 = Some(sections);
                    cx.notify();
                });
                window.render_frame(cx);
                let card = window.find(("card", 0_usize)).bounds();
                let short = window.find_by_label("short").bounds();
                let chip = window.find_by_label(&long).bounds();
                assert!(chip.right() <= card.right(), "{chip:?} leaves {card:?}");
                assert!(chip.size.height > short.size.height, "{chip:?} stays on one line");
            })
            .unwrap();
        }

        struct DialogHost(Option<Entity<Sections>>);
        impl Render for DialogHost {
            fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
                div().w(px(520.)).children(self.0.clone())
            }
        }

        #[gpui_kit::test]
        fn search_filters_sections_by_title_label_about_tip_and_shows_no_matches(cx: &mut TestAppContext) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let model = json!({
                "domain": "settings",
                "searchHint": "Search settings",
                "sections": [
                    {
                        "title": "Appearance",
                        "rows": [
                            {"key": "theme", "label": "Theme", "about": "Dark or light", "tip": "Restart not needed"}
                        ]
                    },
                    {
                        "title": "Audio",
                        "rows": [
                            {"key": "device", "label": "Microphone", "about": "Input device", "tip": "USB audio supported"}
                        ]
                    }
                ]
            });
            let host_slot: std::rc::Rc<std::cell::RefCell<Option<Entity<SectionsHost>>>> =
                std::rc::Rc::new(std::cell::RefCell::new(None));
            let s = host_slot.clone();
            let window = cx.update(|cx| {
                let bounds = Bounds {
                    origin: gpui_kit::Point::default(),
                    size: size(px(800.), px(600.)),
                };
                let (window, _) = gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    cx,
                    move |_, cx| {
                        let host = cx.new(|_| SectionsHost(None));
                        *s.borrow_mut() = Some(host.clone());
                        host
                    },
                )
                .expect("open test window");
                window.downcast::<gpui_kit::base::Root>().expect("root window")
            });
            let host = host_slot.borrow().clone().expect("host created");
            let sections = cx
                .update_window(window.into(), |_, window, cx| {
                    let sections = cx.new(|cx| Sections::new(model, "settings".into(), window, cx));
                    host.update(cx, |host, cx| {
                        host.0 = Some(sections.clone());
                        cx.notify();
                    });
                    sections
                })
                .unwrap();
            let no_matches = crate::i18n::tr("lists.no_matches");

            let type_query = |text: &str, sections: &Entity<Sections>, window: &mut Window, cx: &mut gpui_kit::App| {
                let search = sections.read(cx).search.clone().expect("search input");
                search.update(cx, |input, cx| input.focus(window, cx));
                window.key_down("ctrl-a", false, cx);
                window.key_up("ctrl-a", cx);
                if text.is_empty() {
                    window.key_down("backspace", false, cx);
                    window.key_up("backspace", cx);
                } else {
                    window.input(text, cx);
                }
            };

            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(window.try_find_by_label(no_matches).is_none());
                // Search by row tip keeps Audio (no no-matches notice).
                type_query("USB audio", &sections, window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(window.try_find_by_label(no_matches).is_none());

                // Unmatched query renders the shared no-matches notice.
                type_query("zzz-nomatch", &sections, window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(window.try_find_by_label(no_matches).is_some());

                // Clearing search restores sections and hides no-matches notice.
                type_query("", &sections, window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(window.try_find_by_label(no_matches).is_none());
            })
            .unwrap();
        }

        /// With its list open the shortcut is three lines tall: the label stays beside the button.
        #[gpui_kit::test]
        fn a_shortcut_label_lines_up_with_its_button(cx: &mut TestAppContext) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let model = json!({"domain": "floating_chat", "sections": [{"title": "Window", "rows": [{
                "key": "keyCode", "label": "Lock shortcut", "control": {"type": "shortcut", "shortcut":
                    {"keys": [{"name": "K", "native": "xkb:k", "code": 75}], "code": 75, "mask": 2}}}]}]});
            // A dialog on a wide window, and on the narrowest.
            for width in [520., 470.] {
                let model = model.clone();
                let (window, host) = cx.update(|cx| {
                    let bounds = Bounds {
                        origin: gpui_kit::Point::default(),
                        size: size(px(width), px(400.)),
                    };
                    gpui_kit::open_window(
                        WindowOptions {
                            window_bounds: Some(WindowBounds::Windowed(bounds)),
                            ..Default::default()
                        },
                        cx,
                        |_, cx| cx.new(|_| SectionsHost(None)),
                    )
                    .expect("open test window")
                });
                cx.update_window(window, |_, window, cx| {
                    let sections = cx.new(|cx| Sections::new(model, "floating_chat".into(), window, cx));
                    host.update(cx, |host, cx| {
                        host.0 = Some(sections);
                        cx.notify();
                    });
                })
                .unwrap();
                cx.run_until_parked();
                cx.update_window(window, |_, window, cx| {
                    window.render_frame(cx);
                    window.click("pick-shortcut", cx);
                    window.render_frame(cx);
                    let label = window.find("label-keyCode").bounds().center().y;
                    let button = window.find("record-shortcut").bounds().center().y;
                    assert!((label - button).abs() < px(2.), "{width}: {label} and {button}");
                })
                .unwrap();
            }
        }

        #[gpui_kit::test]
        fn text_settings_debounce_skip_unchanged_and_sync_external_updates(cx: &mut TestAppContext) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let model = json!({
                "domain": "settings",
                "sections": [
                    {
                        "title": "General",
                        "rows": [
                            {
                                "key": "instance",
                                "label": "Instance",
                                "control": {"type": "text", "value": "Main"}
                            },
                            {
                                "key": "host",
                                "label": "Host",
                                "control": {"type": "text", "value": "127.0.0.1", "commit": true}
                            },
                            {
                                "key": "mode",
                                "label": "Mode",
                                "control": {"type": "select", "options": ["A", "B"], "value": 99}
                            }
                        ]
                    }
                ]
            });
            let host_slot: std::rc::Rc<std::cell::RefCell<Option<Entity<SectionsHost>>>> =
                std::rc::Rc::new(std::cell::RefCell::new(None));
            let s = host_slot.clone();
            let window = cx.update(|cx| {
                let bounds = Bounds {
                    origin: gpui_kit::Point::default(),
                    size: size(px(800.), px(600.)),
                };
                let (window, _) = gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    cx,
                    move |_, cx| {
                        let host = cx.new(|_| SectionsHost(None));
                        *s.borrow_mut() = Some(host.clone());
                        host
                    },
                )
                .expect("open test window");
                window.downcast::<gpui_kit::base::Root>().expect("root window")
            });
            let host = host_slot.borrow().clone().expect("host created");
            let sections = cx
                .update_window(window.into(), |_, window, cx| {
                    let sections = cx.new(|cx| Sections::new(model, "settings".into(), window, cx));
                    host.update(cx, |host, cx| {
                        host.0 = Some(sections.clone());
                        cx.notify();
                    });
                    sections
                })
                .unwrap();

            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                // Out-of-bounds select value stays unselected instead of setting an invalid index.
                let mode = sections.read(cx).selects.get("mode").cloned().expect("mode select");
                assert_eq!(mode.read(cx).selected_index(cx), None);

                // Commit text field does not send when flushed unchanged.
                assert!(!sections.update(cx, |s, _| s.flush_text_save("host", "127.0.0.1".into(), true)));

                // Non-commit typing schedules a debounced task instead of sending on every keystroke.
                let instance = sections
                    .read(cx)
                    .inputs
                    .get("instance")
                    .cloned()
                    .expect("instance input");
                instance.update(cx, |input, cx| input.focus(window, cx));
                window.input("2", cx);
            })
            .unwrap();
            cx.update_window(window.into(), |_, _, cx| {
                assert!(
                    sections.read(cx).text_tasks.contains_key("instance"),
                    "typing should queue a debounced save"
                );
                assert_eq!(
                    sections.read(cx).sent_text.get("instance").map(String::as_str),
                    Some("Main")
                );
            })
            .unwrap();

            // Flushing commits the pending value and clears the timer task.
            cx.update_window(window.into(), |_, window, cx| {
                assert!(sections.update(cx, |s, _| s.flush_text_save("instance", "Main2".into(), false)));
                assert!(!sections.read(cx).text_tasks.contains_key("instance"));
                assert_eq!(
                    sections.read(cx).sent_text.get("instance").map(String::as_str),
                    Some("Main2")
                );

                // External update for unfocused commit field updates the box without queueing a save.
                let updated = json!({
                    "domain": "settings",
                    "sections": [{
                        "title": "General",
                        "rows": [
                            {"key": "instance", "label": "Instance", "control": {"type": "text", "value": "Main2"}},
                            {"key": "host", "label": "Host", "control": {"type": "text", "value": "0.0.0.0", "commit": true}},
                            {"key": "mode", "label": "Mode", "control": {"type": "select", "options": ["A", "B"], "value": 1}}
                        ]
                    }]
                });
                sections.update(cx, |s, cx| s.update_model(updated, window, cx));
                let host = sections.read(cx).inputs.get("host").cloned().expect("host input");
                assert_eq!(host.read(cx).value().as_ref(), "0.0.0.0");
                let mode = sections.read(cx).selects.get("mode").cloned().expect("mode select");
                assert_eq!(mode.read(cx).selected_index(cx).map(|i| i.row), Some(1));

                // New option labels (another language) replace the old ones, keeping the selection.
                let renamed = json!({
                    "domain": "settings",
                    "sections": [{
                        "title": "General",
                        "rows": [
                            {"key": "mode", "label": "Mode", "control": {"type": "select", "options": ["Um", "Dois"], "value": 1}}
                        ]
                    }]
                });
                sections.update(cx, |s, cx| s.update_model(renamed, window, cx));
                assert_eq!(mode.read(cx).selected_index(cx).map(|i| i.row), Some(1));
                assert_eq!(mode.read(cx).selected_value().map(String::as_str), Some("Dois"));

                // Error on dialog-view resets opening so a later refresh cannot hijack the dialog.
                sections.update(cx, |s, cx| {
                    s.opening = true;
                    s.apply("dialog-view", json!({"status": "error", "error": "fail"}), window, cx);
                    assert!(!s.opening);
                });

                // The commit field back on screen, with something typed in it.
                let shown = json!({
                    "domain": "settings",
                    "sections": [{
                        "title": "General",
                        "rows": [
                            {"key": "host", "label": "Host", "control": {"type": "text", "value": "0.0.0.0", "commit": true}}
                        ]
                    }]
                });
                sections.update(cx, |s, cx| s.update_model(shown, window, cx));
                window.render_frame(cx);
                let host = sections.read(cx).inputs.get("host").cloned().expect("host input");
                host.update(cx, |input, cx| input.focus(window, cx));
                window.render_frame(cx);
                window.input("9", cx);
            })
            .unwrap();
            let press_enter = |cx: &mut TestAppContext| {
                cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    window.press("enter", cx);
                })
                .unwrap();
                cx.run_until_parked();
            };
            press_enter(cx);

            // A refused value is forgotten and the page read again, so Enter sends the same one again.
            let typed = cx
                .update_window(window.into(), |_, window, cx| {
                    let host = sections.read(cx).inputs.get("host").cloned().expect("host input");
                    let typed = host.read(cx).value().to_string();
                    assert_ne!(typed, "0.0.0.0");
                    assert_eq!(sections.read(cx).sent_text.get("host"), Some(&typed));
                    sections.update(cx, |s, cx| {
                        assert!(s.apply("commit:host", json!({"status": "error", "error": "fail"}), window, cx));
                        assert!(!s.sent_text.contains_key("host"));
                    });
                    typed
                })
                .unwrap();
            press_enter(cx);
            cx.update_window(window.into(), |_, _, cx| {
                assert_eq!(sections.read(cx).sent_text.get("host"), Some(&typed));
            })
            .unwrap();
        }
    }
}
