//! A searchable tree with a button bar and a right-click menu, drawn from any model of nodes and
//! buttons. The core decides what the rows and buttons mean; a page decides what a press does.
use super::layer::OnTop;
use super::rows::KeyMenu;
use super::slot::Slot;
use crate::i18n::tr;
use crate::theme::{
    CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, LINE_BODY, LINE_CAPTION, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    list::ListItem,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    switch::Switch,
    tree::{tree, TreeItem, TreeState},
    ActiveTheme, Disableable, Icon, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// A row of the tree as a page needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub detail: Value,
    /// The questions this row asks instead of a button's own, by the button's id.
    pub confirm: Value,
}

pub enum PaneEvent {
    /// The selection changed (None: nothing is selected now).
    Selected(Option<Node>),
    /// A double click.
    Activate(Node),
    /// A button or menu entry, with the row it is about.
    Press { spec: Value, node: Option<Node> },
    /// The search text changed.
    Filter(String),
}
impl EventEmitter<PaneEvent> for TreePane {}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Options {
    /// Folders start closed (a picker); the others start open.
    pub closed: bool,
    /// Buttons show only their icons.
    pub compact: bool,
    /// The pane's width when known: buttons fold to their icons when a label no longer fits (under 80).
    pub width: f32,
    /// Nothing is open: every button is off.
    pub idle: bool,
    /// The first row of buttons is always icons.
    pub icons_first: bool,
    /// The title sits left of the search box.
    pub header: bool,
    /// Expand all and Collapse all beside the search box (a picker).
    pub fold_buttons: bool,
    /// The page's header carries the buttons the model marks `"header": true`, so the bar under the tree
    /// leaves them out (the Actions page: Add, Import, Templates).
    pub in_header: bool,
    /// The pane is a dialog's (a picker): its keys work while that dialog is up.
    pub in_dialog: bool,
}

pub struct TreePane {
    pub model: Value,
    state: Entity<TreeState>,
    search: Option<Entity<InputState>>,
    external_filter: String,
    visible_empty: bool,
    selected: Option<Node>,
    /// Folders the user turned away from their starting state.
    toggled: HashSet<String>,
    /// How each row looks, by its id: worked out when the model changes, not on every frame.
    visuals: Rc<HashMap<SharedString, RowVisual>>,
    /// The selected row's menu, opened from the keyboard.
    key_menu: KeyMenu,
    options: Options,
    id: SharedString,
    header_view: Entity<Slot<Self>>,
    _subscriptions: Vec<Subscription>,
}

fn find<'a>(nodes: &'a Value, id: &str) -> Option<&'a Value> {
    for node in nodes.as_array().into_iter().flatten() {
        if node["id"] == id {
            return Some(node);
        }
        if let Some(found) = find(&node["children"], id) {
            return Some(found);
        }
    }
    None
}

/// Collects the ids of every ancestor folder containing `id`.
fn ancestor_ids(nodes: &Value, id: &str, out: &mut Vec<String>) -> bool {
    for node in nodes.as_array().into_iter().flatten() {
        if node["id"] == id {
            return true;
        }
        if ancestor_ids(&node["children"], id, out) {
            if let Some(ancestor) = node["id"].as_str() {
                out.push(ancestor.to_owned());
            }
            return true;
        }
    }
    false
}

fn compact_of(options: Options, row: usize, grid_cols: f32) -> bool {
    if options.compact || (options.icons_first && row == 0) {
        return true;
    }
    if options.width > 0. {
        let cols = grid_cols.max(1.);
        return (options.width - SPACE_SM * (cols - 1.)) / cols < 80.;
    }
    false
}

pub(super) fn has_folders(nodes: &Value) -> bool {
    nodes
        .as_array()
        .into_iter()
        .flatten()
        .any(|node| node["children"].as_array().is_some_and(|kids| !kids.is_empty()) || node["kind"] == "group")
}

/// How a row looks, read from its node once per model (cheap to clone into the row's elements).
struct RowVisual {
    muted: bool,
    italic: bool,
    bold: bool,
    /// The icon's file (`icons/<name>.svg`).
    icon: SharedString,
    tip: Option<SharedString>,
    /// Checked, the switch's label and the id of the button it presses.
    toggle: Option<(bool, SharedString, SharedString)>,
    logo: Option<SharedString>,
    icon_file: Option<Arc<Path>>,
    count: Option<String>,
    note_text: Option<SharedString>,
    note_icon: SharedString,
    /// A word in a pill after the label (a template's group).
    pill: Option<SharedString>,
    warn: bool,
    off: bool,
}

fn icon_path(name: Option<&str>) -> SharedString {
    SharedString::from(format!("icons/{}.svg", name.unwrap_or("circle")))
}

impl RowVisual {
    fn from_value(value: Option<&Value>) -> Self {
        let Some(value) = value else {
            return Self {
                muted: false,
                italic: false,
                bold: false,
                icon: icon_path(None),
                tip: None,
                toggle: None,
                logo: None,
                icon_file: None,
                count: None,
                note_text: None,
                note_icon: icon_path(None),
                pill: None,
                warn: false,
                off: false,
            };
        };
        let text = |value: &Value| value.as_str().map(|text| SharedString::from(text.to_owned()));
        let muted = value["muted"] == true;
        Self {
            muted,
            italic: value["italic"] == true,
            bold: value["kind"] == "group" || value["kind"] == "category",
            icon: icon_path(value["icon"].as_str()),
            tip: text(&value["tip"]),
            toggle: value["toggle"].is_object().then(|| {
                (
                    value["toggle"]["checked"] == true,
                    text(&value["toggle"]["label"]).unwrap_or_default(),
                    text(&value["toggle"]["action"]).unwrap_or_default(),
                )
            }),
            logo: text(&value["logo"]),
            icon_file: value["iconFile"].as_str().map(|file| Arc::from(Path::new(file))),
            count: value["count"]["total"].as_u64().map(|total| {
                crate::i18n::trf(
                    "lists.enabled_count",
                    &[("on", &value["count"]["on"].to_string()), ("total", &total.to_string())],
                )
            }),
            note_text: text(&value["note"]["text"]),
            note_icon: icon_path(value["note"]["icon"].as_str()),
            pill: text(&value["pill"]),
            warn: value["warn"] == true,
            off: (value["kind"] == "trigger" && muted) || value["off"] == true,
        }
    }
}

/// Every row's look, by id, down the whole tree.
fn visuals_of(nodes: &Value, out: &mut HashMap<SharedString, RowVisual>) {
    for node in nodes.as_array().into_iter().flatten() {
        if let Some(id) = node["id"].as_str() {
            out.insert(SharedString::from(id.to_owned()), RowVisual::from_value(Some(node)));
        }
        visuals_of(&node["children"], out);
    }
}

fn node_of(value: &Value) -> Node {
    Node {
        id: value["id"].as_str().unwrap_or_default().to_owned(),
        kind: value["kind"].as_str().unwrap_or_default().to_owned(),
        label: value["label"].as_str().unwrap_or_default().to_owned(),
        detail: value["detail"].clone(),
        confirm: value["confirm"].clone(),
    }
}

/// Whether opening a row (a double click, Enter) means anything: folders only fold.
fn opens(node: &Node) -> bool {
    node.kind != "group" && node.kind != "category"
}

/// A row's menu: the tree's buttons, greyed where the row can't take them (right-click and keyboard alike).
fn row_menu(pane: &TreePane, owner: &WeakEntity<TreePane>, id: &str, mut menu: PopupMenu) -> PopupMenu {
    let (idle, node, specs) = {
        let Some(value) = find(&pane.model["nodes"], id) else {
            return menu;
        };
        let node = node_of(value);
        let specs: Vec<Value> = pane.model["buttons"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|spec| spec["hidden"] != true || enabled(spec, Some(&node)))
            .cloned()
            .collect();
        (pane.options.idle, node, specs)
    };
    for spec in specs {
        let owner = owner.clone();
        let label = spec["label"].as_str().unwrap_or_default().to_owned();
        let icon = spec["icon"].as_str().unwrap_or("circle").to_owned();
        let disabled = idle || !enabled(&spec, Some(&node));
        let row = node.clone();
        menu = menu.item(
            PopupMenuItem::new(label)
                .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                .disabled(disabled)
                .on_click(move |_, _, cx| {
                    let (pressed, row) = (spec.clone(), row.clone());
                    let _ = owner.update(cx, |pane, cx| pane.press(pressed, Some(row), cx));
                }),
        );
    }
    menu
}

/// Whether a button can act on this row.
pub fn enabled(spec: &Value, node: Option<&Node>) -> bool {
    let needs = spec["needs"].as_array().map(Vec::as_slice).unwrap_or_default();
    needs.is_empty() || node.is_some_and(|node| needs.iter().any(|need| *need == node.kind.as_str()))
}

fn key_spec(key: &str, buttons: &[Value], node: &Node) -> Option<Value> {
    if key == "f2" {
        return ["rename", "group_rename", "edit"].iter().find_map(|id| {
            buttons
                .iter()
                .find(|spec| spec["id"] == *id && enabled(spec, Some(node)))
                .cloned()
        });
    }
    let id = match key {
        "enter" => "edit",
        "delete" | "backspace" => "delete",
        "space" => "toggle",
        _ => return None,
    };
    buttons
        .iter()
        .find(|spec| spec["id"] == id && enabled(spec, Some(node)))
        .cloned()
}

/// Whether header buttons fit beside `title`, need secondary buttons folded to icons, or fold all buttons.
fn header_fold(title: &str, specs: &[Value], viewport: f32) -> (bool, bool) {
    let sidebar = if crate::app::sidebar_small(viewport) {
        crate::theme::SIDEBAR_FOLDED_WIDTH
    } else {
        crate::theme::SIDEBAR_WIDTH
    };
    let room = (viewport - sidebar - 2. * crate::theme::PAGE_PAD_X - super::page::title_room(title) - SPACE_SM).max(0.);
    let width_of = |spec: &Value| super::page::label_width(spec["label"].as_str().unwrap_or_default());
    let gaps = SPACE_SM * specs.len().saturating_sub(1) as f32;
    let full_w: f32 = specs.iter().map(width_of).sum::<f32>() + gaps;
    let fold_secondary = full_w > room;
    let compact_w: f32 = specs
        .iter()
        .map(|spec| if spec["id"] == "add" { width_of(spec) } else { 34. })
        .sum::<f32>()
        + gaps;
    let fold_all = fold_secondary && compact_w > room;
    (fold_secondary, fold_all)
}

impl TreePane {
    pub fn new(
        id: impl Into<SharedString>,
        model: Value,
        searchable: bool,
        options: Options,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| TreeState::new(cx));
        let search = searchable.then(|| {
            let hint = model["searchHint"].as_str().unwrap_or_default().to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(hint))
        });
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(&state, |pane, _, event, cx| {
            use gpui_kit::base::TreeEvent;
            // The picked row shows again inside the folder just opened.
            if let (Some(node), TreeEvent::Expanded(_)) = (&pane.selected, event) {
                let id: SharedString = node.id.clone().into();
                pane.state.update(cx, |state, cx| {
                    if state.selected_index().is_none() {
                        if let Some(ix) = state.index_of(&id) {
                            state.set_selected_index(Some(ix), cx);
                        }
                    }
                });
            }
            if !pane.query(cx).is_empty() {
                return;
            }
            let (id, open) = match event {
                TreeEvent::Expanded(id) => (id.to_string(), true),
                TreeEvent::Collapsed(id) => (id.to_string(), false),
            };
            // Turned away from the starting state, or back to it.
            if open == !pane.options.closed {
                pane.toggled.remove(&id);
            } else {
                pane.toggled.insert(id.clone());
            }
            pane.persist_folds(Some((&id, open)));
        }));
        if let Some(search) = &search {
            subscriptions.push(cx.subscribe(search, |pane, search, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = search.read(cx).value().to_string();
                    pane.rebuild(cx);
                    cx.emit(PaneEvent::Filter(query));
                }
            }));
        }
        let header_view = Slot::new(
            |pane, window, cx| {
                pane.header_buttons(window, cx)
                    .unwrap_or_else(|| div().into_any_element())
            },
            cx,
        );
        let mut pane = Self {
            model,
            header_view,
            state,
            search,
            external_filter: String::new(),
            visible_empty: false,
            selected: None,
            toggled: HashSet::new(),
            visuals: Rc::default(),
            key_menu: KeyMenu::default(),
            options,
            id: id.into(),
            _subscriptions: subscriptions,
        };
        pane.load_folds();
        pane.visuals = Self::visuals(&pane.model);
        pane.rebuild(cx);
        pane
    }

    /// The page-wide buttons as their own view, for the page's header.
    pub fn header_view(&self) -> Entity<Slot<Self>> {
        self.header_view.clone()
    }
    pub fn selected(&self) -> Option<&Node> {
        self.selected.as_ref()
    }
    pub fn set_options(&mut self, options: Options, cx: &mut Context<Self>) {
        let (closed, now) = (self.options.closed, options);
        let options = Options { closed, ..now };
        if self.options != options {
            self.options = options;
            cx.notify();
        }
    }
    fn query(&self, cx: &App) -> String {
        match &self.search {
            Some(search) => search.read(cx).value().trim().to_lowercase(),
            None => self.external_filter.trim().to_lowercase(),
        }
    }
    /// A search typed elsewhere filters this tree too.
    pub fn set_filter(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.search.is_none() && self.external_filter != query {
            self.external_filter = query.to_owned();
            self.rebuild(cx);
        }
    }
    fn load_folds(&mut self) {
        if self.model["tableId"] != "actions.tree" {
            return;
        }
        let closed = &self.model["layout"]["collapsed"];
        self.toggled = self.model["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|node| node["kind"] == "group")
            .filter(|node| closed.as_array().is_some_and(|ids| ids.contains(&node["id"])) != self.options.closed)
            .filter_map(|node| node["id"].as_str().map(str::to_owned))
            .collect();
    }
    fn persist_folds(&mut self, change: Option<(&str, bool)>) {
        if self.model["tableId"] != "actions.tree" {
            return;
        }
        let mut ids = Vec::new();
        for node in self.model["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|n| n["kind"] == "group")
        {
            let Some(id) = node["id"].as_str() else { continue };
            let closed = match change {
                Some((changed, open)) if id == changed => !open,
                Some(_) => self.model["layout"]["collapsed"]
                    .as_array()
                    .is_some_and(|ids| ids.contains(&node["id"])),
                None => self.toggled.contains(id) != self.options.closed,
            };
            if closed {
                ids.push(id.to_owned());
            }
        }
        self.model["layout"]["collapsed"] = serde_json::json!(ids);
        crate::send(
            serde_json::json!({"request":"StreamerzTable","tableId":"actions.tree","op":"layout","collapsed":ids,"id":"actions-folds"}),
        );
    }
    /// Open (or close) every folder.
    pub fn open_all(&mut self, open: bool, cx: &mut Context<Self>) {
        fn folders(nodes: &Value, out: &mut HashSet<String>) {
            for node in nodes.as_array().into_iter().flatten() {
                if node["children"].as_array().is_some_and(|kids| !kids.is_empty()) {
                    if let Some(id) = node["id"].as_str() {
                        out.insert(id.to_owned());
                    }
                    folders(&node["children"], out);
                }
            }
        }
        if self.model["tableId"] == "actions.tree" && !self.query(cx).is_empty() {
            return;
        }
        self.toggled.clear();
        // Folders start closed in a picker: opening all turns every one away from that.
        if open == self.options.closed {
            folders(&self.model["nodes"], &mut self.toggled);
        }
        self.persist_folds(None);
        self.rebuild(cx);
    }
    pub fn set_model(&mut self, model: Value, cx: &mut Context<Self>) {
        let changed = self.model["layout"] != model["layout"];
        self.model = model;
        if changed {
            self.load_folds();
        }
        self.visuals = Self::visuals(&self.model);
        self.rebuild(cx);
    }

    /// Every row's look, worked out once per model.
    fn visuals(model: &Value) -> Rc<HashMap<SharedString, RowVisual>> {
        let mut visuals = HashMap::new();
        visuals_of(&model["nodes"], &mut visuals);
        Rc::new(visuals)
    }

    /// Opens the selected row's menu from the keyboard (the Menu key or Shift+F10), under that row.
    fn open_key_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.state.read(cx).selected_index() else {
            return false;
        };
        let Some(id) = self.selected.as_ref().map(|node| node.id.clone()) else {
            return false;
        };
        self.state.update(cx, |state, _| {
            state.scroll_to_item(ix, gpui_kit::ScrollStrategy::Nearest)
        });
        let owner = cx.entity().downgrade();
        let key_menu = self.key_menu.clone();
        key_menu.open(|menu, _, _| row_menu(self, &owner, &id, menu), window, cx);
        cx.notify();
        true
    }

    fn items(&self, nodes: &Value, query: &str) -> Vec<TreeItem> {
        nodes
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|node| {
                let id = node["id"].as_str()?;
                let label = node["label"].as_str().unwrap_or_default();
                let own = query.is_empty()
                    || label.to_lowercase().contains(query)
                    || (node["kind"] == "item"
                        && ["text", "keywords"].iter().any(|key| {
                            node["detail"][key]
                                .as_str()
                                .is_some_and(|text| text.to_lowercase().contains(query))
                        }));
                // A folder that matches shows everything in it.
                let children = if own && !query.is_empty() {
                    self.items(&node["children"], "")
                } else {
                    let children = self.items(&node["children"], query);
                    if !own && children.is_empty() {
                        return None;
                    }
                    children
                };
                let open = !query.is_empty() || (self.toggled.contains(id) == self.options.closed);
                Some(
                    TreeItem::new(id.to_owned(), label.to_owned())
                        .children(children)
                        .expanded(open),
                )
            })
            .collect()
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let query = self.query(cx);
        let items = self.items(&self.model["nodes"], &query);
        self.visible_empty = items.is_empty();
        let wanted = self.selected.as_ref().map(|node| node.id.clone());
        self.state.update(cx, |state, cx| {
            state.set_items(items, cx);
            if let Some(id) = &wanted {
                let ix = state.index_of(&id.clone().into());
                state.set_selected_index(ix, cx);
            }
        });
        // A row folded away or hidden by the search stays picked while it is still in the tree.
        let now = wanted.and_then(|id| find(&self.model["nodes"], &id)).map(node_of);
        if now != self.selected {
            self.selected = now.clone();
            cx.emit(PaneEvent::Selected(now));
        }
        cx.notify();
    }

    /// Select a row by its id, opening the folders above it.
    pub fn select(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(value) = find(&self.model["nodes"], id) else {
            return;
        };
        let node = node_of(value);
        if self.query(cx).is_empty() {
            let mut ancestors = Vec::new();
            ancestor_ids(&self.model["nodes"], id, &mut ancestors);
            for ancestor in ancestors {
                if self.options.closed {
                    self.toggled.insert(ancestor);
                } else {
                    self.toggled.remove(&ancestor);
                }
            }
        }
        let wanted: SharedString = id.to_owned().into();
        self.state.update(cx, |state, cx| {
            state.reveal_item(&wanted, gpui_kit::ScrollStrategy::Nearest, cx);
            let ix = state.index_of(&wanted);
            state.set_selected_index(ix, cx);
        });
        if self.selected.as_ref() != Some(&node) {
            self.selected = Some(node.clone());
            cx.emit(PaneEvent::Selected(Some(node)));
        }
        cx.notify();
    }

    fn clicked(&mut self, id: &str, clicks: usize, cx: &mut Context<Self>) {
        let Some(value) = find(&self.model["nodes"], id) else {
            return;
        };
        let node = node_of(value);
        if self.selected.as_ref() != Some(&node) {
            self.selected = Some(node.clone());
            cx.emit(PaneEvent::Selected(Some(node.clone())));
        }
        if clicks >= 2 && opens(&node) {
            cx.emit(PaneEvent::Activate(node));
        }
        cx.notify();
    }

    pub fn press(&mut self, spec: Value, node: Option<Node>, cx: &mut Context<Self>) {
        if matches!(spec["id"].as_str(), Some("group_enable_all" | "group_disable_all")) && !self.query(cx).is_empty() {
            return;
        }
        if !self.options.idle && enabled(&spec, node.as_ref()) {
            cx.emit(PaneEvent::Press { spec, node });
        }
    }

    /// The buttons the model marks `"header": true`, in a row for the page's header (none unless the options
    /// hand them over). Secondary buttons fold to icons with tooltips on narrow windows so the title stays whole.
    fn header_buttons(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.options.in_header {
            return None;
        }
        let specs: Vec<Value> = self.model["buttons"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|spec| spec["header"] == true && spec["menuOnly"] != true)
            .cloned()
            .collect();
        if specs.is_empty() {
            return None;
        }
        let title = self.model["title"].as_str().unwrap_or_default();
        let (fold_secondary, fold_all) = header_fold(title, &specs, f32::from(window.viewport_size().width));
        let mut row = div().flex().items_center().gap(px(SPACE_SM)).flex_shrink_0();
        for spec in specs {
            let label = spec["label"].as_str().unwrap_or_default().to_owned();
            let id = spec["id"].as_str().unwrap_or_default().to_owned();
            let words = !fold_all && (!fold_secondary || id == "add");
            let tip = spec["tooltip"].as_str().map(str::to_owned);
            let a11y = match self.model["title"].as_str() {
                Some(title) if !title.is_empty() => format!("{title}: {label}"),
                _ => label.clone(),
            };
            let button = Button::new(SharedString::from(format!("{}-header-{id}", self.id)))
                .small()
                .h(px(CONTROL_HEIGHT))
                .icon(Icon::empty().path(format!("icons/{}.svg", spec["icon"].as_str().unwrap_or("circle"))))
                .disabled(self.options.idle || !enabled(&spec, None))
                .on_click(cx.listener(move |pane, _, _, cx| {
                    let node = pane.selected.clone();
                    pane.press(spec.clone(), node, cx)
                }));
            row = row.child(super::page::foldable(button, label, tip, words).accessibility_label(a11y));
        }
        Some(row.into_any_element())
    }

    /// The button bar. `fill`: the buttons share the row's width (under a tree); otherwise they take the width
    /// of their labels and wrap (the empty state).
    fn buttons(&self, fill: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let empty = self.model["nodes"].as_array().is_none_or(Vec::is_empty);
        let specs: Vec<Value> = self.model["buttons"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|spec| spec["menuOnly"] != true)
            .filter(|spec| !(self.options.in_header && spec["header"] == true))
            .filter(|spec| !empty || enabled(spec, None))
            .filter(|spec| spec["hidden"] != true || enabled(spec, self.selected.as_ref()))
            .filter(|spec| {
                !empty
                    || matches!(
                        spec["id"].as_str(),
                        Some("add" | "templates" | "import" | "templates_show" | "templates_back")
                    )
            })
            .cloned()
            .collect();
        if specs.is_empty() {
            return None;
        }
        let requested = self.model["perRow"].as_u64().unwrap_or(4).max(1) as usize;
        // Wrap before folding so labelled actions remain available in an ordinary tree pane.
        let per_row = if self.options.width > 0. && !self.options.compact {
            requested.min(((self.options.width + SPACE_SM) / 104.).floor().max(1.) as usize)
        } else {
            requested
        };
        let per_row = if fill { per_row } else { specs.len() };
        let grid_cols = per_row.min(specs.len()).max(1) as f32;
        let mut column = div().flex().flex_col().gap(px(SPACE_SM)).w_full().flex_shrink_0();
        for (row, chunk) in specs.chunks(per_row).enumerate() {
            let mut line = div()
                .flex()
                .gap(px(SPACE_SM))
                .w_full()
                .when(!fill, |line| line.flex_wrap().justify_center());
            let compact = fill && compact_of(self.options, row, grid_cols);
            for (at, spec) in chunk.iter().enumerate() {
                let label = spec["label"].as_str().unwrap_or_default().to_owned();
                let on = !self.options.idle && enabled(spec, self.selected.as_ref());
                let spec = spec.clone();
                line = line.child(
                    Button::new(SharedString::from(format!(
                        "{}-{}-{}",
                        self.id,
                        spec["id"].as_str().unwrap_or_default(),
                        row * per_row + at
                    )))
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .when(fill, |button| button.flex_1().min_w_0())
                    .icon(Icon::empty().path(format!("icons/{}.svg", spec["icon"].as_str().unwrap_or("circle"))))
                    .when(!compact, |button| button.label(label.clone()))
                    .accessibility_label(match self.model["title"].as_str() {
                        Some(title) if !title.is_empty() => format!("{title}: {label}"),
                        _ => label.clone(),
                    })
                    .tooltip(spec["tooltip"].as_str().map_or(label.clone(), str::to_owned))
                    .disabled(!on)
                    .on_click(cx.listener(move |pane, _, _, cx| {
                        let node = pane.selected.clone();
                        pane.press(spec.clone(), node, cx)
                    })),
                );
            }
            column = column.child(line);
        }
        Some(column.into_any_element())
    }
}

impl Render for TreePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_page = super::tip::on_page(window, cx);
        let weak = cx.entity().downgrade();
        // A selection made with the keyboard.
        let current = self.state.read(cx).selected_item().map(|item| item.id.to_string());
        if current.as_deref() != self.selected.as_ref().map(|node| node.id.as_str()) {
            if let Some(id) = current {
                let owner = cx.entity();
                window.defer(cx, move |_, cx| owner.update(cx, |pane, cx| pane.clicked(&id, 1, cx)));
            }
        }
        let rows = {
            let weak = weak.clone();
            let id = self.id.clone();
            let has_folders = has_folders(&self.model["nodes"]);
            let (visuals, key_menu) = (self.visuals.clone(), self.key_menu.clone());
            move |ix: usize, entry: &gpui_kit::base::TreeEntry, selected: bool, _: &mut Window, cx: &mut App| {
                let item = entry.item();
                let node_id = item.id.clone();
                let fallback;
                let visual = match visuals.get(&item.id) {
                    Some(visual) => visual,
                    None => {
                        fallback = RowVisual::from_value(None);
                        &fallback
                    }
                };
                let color = if visual.muted {
                    cx.theme().muted_foreground
                } else {
                    cx.theme().foreground
                };
                let folder = entry.is_folder();
                let band = folder && visuals.get(&item.id).is_some_and(|v| v.count.is_some());
                let mut label = div()
                    .when(!band, |label| label.flex_1())
                    .min_w_0()
                    .truncate()
                    .child(item.label.to_string());
                if visual.italic {
                    label = label.italic();
                }
                if visual.bold {
                    label = label.font_weight(FontWeight::BOLD);
                }
                let weak = weak.clone();
                let toggle_owner = weak.clone();
                let switch = visual.toggle.clone().map(|(checked, toggle_label, action)| {
                    let weak = toggle_owner.clone();
                    let node_id = item.id.clone();
                    Switch::new(SharedString::from(format!("{id}-toggle-{ix}")))
                        .small()
                        .checked(checked)
                        .accessibility_label(toggle_label)
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            let _ = weak.update(cx, |pane, cx| {
                                let spec = pane.model["buttons"]
                                    .as_array()
                                    .and_then(|buttons| buttons.iter().find(|spec| spec["id"] == action.as_ref()))
                                    .cloned();
                                let node = find(&pane.model["nodes"], &node_id).map(node_of);
                                if let Some(spec) = spec {
                                    pane.press(spec, node, cx);
                                }
                            });
                        })
                });
                // A group of items wears the grouped tables' band: chevron, icon, name, count and pills,
                // then its switch and its menu at the right (docs/UI.md, Grouped tables).
                let band = folder && visual.count.is_some();
                let (lead, trail) = if band { (None, switch) } else { (switch, None) };
                let menu_owner = weak.clone();
                let menu_id = item.id.to_string();
                let tip = visual.tip.clone().or_else(|| {
                    let s = item.label.to_string();
                    (!s.is_empty()).then(|| SharedString::from(s))
                });
                ListItem::new(SharedString::from(format!("{id}-row-{ix}")))
                    .selected(selected)
                    .accessibility_label(item.label.to_string())
                    .px(px(SPACE_MD))
                    .py(px(0.))
                    .h(px(CONTROL_HEIGHT))
                    .on_click(move |event, _, cx| {
                        let clicks = event.click_count();
                        let _ = weak.update(cx, |pane, cx| pane.clicked(&node_id, clicks, cx));
                    })
                    // The menu the keyboard opened hangs under the selected row.
                    .when(selected, |row| row.children(key_menu.element()))
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-line-{ix}")))
                            .flex()
                            .items_center()
                            .gap(px(SPACE_SM))
                            .w_full()
                            // What the row is, on hover (an action: what starts it and what it runs, or full label).
                            .when_some(tip, |line, tip| line.tooltip(super::tip::tip(tip, on_page)))
                            .text_size(px(FONT_BODY))
                            .line_height(px(LINE_BODY))
                            .pl(px(entry.depth() as f32 * SPACE_LG))
                            .text_color(color)
                            .children(lead)
                            .child(
                                div()
                                    .w(px(SPACE_LG))
                                    .flex_shrink_0()
                                    .when(!has_folders, |slot| slot.w(px(0.)))
                                    .when(folder, |slot| {
                                        slot.child(
                                            Icon::empty()
                                                .path(if entry.is_expanded() {
                                                    "icons/chevron-down.svg"
                                                } else {
                                                    "icons/chevron-right.svg"
                                                })
                                                .size_3(),
                                        )
                                    }),
                            )
                            .child(match visual.icon_file.clone() {
                                // A platform's or app's logo, in its own colours.
                                None if visual.logo.is_some() && !visual.muted => {
                                    img(visual.logo.clone().unwrap_or_default())
                                        .id(SharedString::from(format!("{id}-logo-{ix}")))
                                        .size_4()
                                        .flex_shrink_0()
                                        .into_any_element()
                                }
                                // A group's own picture replaces the folder.
                                Some(file) => img(file)
                                    .id(SharedString::from(format!("{id}-icon-{ix}")))
                                    .size_4()
                                    .rounded_sm()
                                    .flex_shrink_0()
                                    .object_fit(ObjectFit::Cover)
                                    .into_any_element(),
                                None => Icon::empty().path(visual.icon.clone()).small().into_any_element(),
                            })
                            .child(label)
                            .when_some(visual.count.clone(), |row, count| {
                                row.child(super::list::pill(("action-count", ix), None, Some(count), cx))
                            })
                            // A template's group says so (Show template actions).
                            .when_some(visual.pill.clone(), |row, text| {
                                row.child(super::list::pill(("row-pill", ix), None, Some(text.to_string()), cx))
                            })
                            .when(band, |row| row.child(div().flex_1()))
                            // A quiet count at the right (an action's sub-actions).
                            .when_some(visual.note_text.clone(), |row, text| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(SPACE_XS))
                                        .text_size(px(FONT_CAPTION))
                                        .line_height(px(LINE_CAPTION))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(Icon::empty().path(visual.note_icon.clone()).size_3())
                                        .child(text),
                                )
                            })
                            // Something this item needs isn't ready (the reasons are in its tooltip).
                            .when(visual.warn, |row| {
                                row.child(
                                    Icon::empty()
                                        .path("icons/triangle-alert.svg")
                                        .small()
                                        .text_color(cx.theme().warning),
                                )
                            })
                            .when(visual.off, |row| {
                                row.pr(px(SPACE_LG))
                                    .child(Icon::empty().path("icons/power-off.svg").small())
                            })
                            .children(trail)
                            .when(band, |row| {
                                row.child(
                                    Button::new(SharedString::from(format!("{id}-more-{ix}")))
                                        .small()
                                        .ghost()
                                        .icon(Icon::empty().path("icons/ellipsis.svg"))
                                        .accessibility_label(tr("lists.groups_menu"))
                                        // Its menu opens; the row isn't also picked, nor opened on a double click.
                                        .keeps_presses()
                                        .dropdown_menu(move |menu, _, cx| match menu_owner.upgrade() {
                                            Some(pane) => row_menu(pane.read(cx), &menu_owner, &menu_id, menu),
                                            None => menu,
                                        }),
                                )
                            }),
                    )
            }
        };
        let menu_weak = weak.clone();
        let list = tree(&self.state, rows).context_menu(move |_, entry, menu, _, cx| match menu_weak.upgrade() {
            Some(pane) => row_menu(pane.read(cx), &menu_weak, &entry.item().id, menu),
            None => menu,
        });
        let empty = self.model["nodes"].as_array().is_none_or(Vec::is_empty);
        // Keys on the selected row (the search box keeps its own): Enter/F2 edit/rename (Enter opens a row
        // with nothing to edit, as a double click does), Delete deletes, Space switches, the Menu key and
        // Shift+F10 open its menu.
        let mut body = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .min_h_0()
            .on_key_down(cx.listener(|pane, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.control
                    || event.keystroke.modifiers.alt
                    || event.keystroke.modifiers.platform
                    || (window.has_active_dialog(cx) && !pane.options.in_dialog)
                {
                    return;
                }
                let typing = pane
                    .search
                    .as_ref()
                    .is_some_and(|search| search.read(cx).focus_handle(cx).contains_focused(window, cx));
                let Some(node) = pane.selected.clone().filter(|_| !typing) else {
                    return;
                };
                if KeyMenu::wanted(&event.keystroke) {
                    if pane.open_key_menu(window, cx) {
                        cx.stop_propagation();
                    }
                    return;
                }
                let buttons = pane.model["buttons"].as_array().map(Vec::as_slice).unwrap_or_default();
                let key = event.keystroke.key.as_str();
                if let Some(spec) = key_spec(key, buttons, &node) {
                    pane.press(spec, Some(node), cx);
                    cx.stop_propagation();
                } else if key == "enter" && !event.keystroke.modifiers.shift && opens(&node) {
                    cx.emit(PaneEvent::Activate(node));
                    cx.stop_propagation();
                }
            }));
        if let Some(search) = &self.search {
            // In a column the box keeps its own height; beside a title it takes the rest of the row.
            let field = div()
                .when(self.options.header, |field| field.flex_1())
                .when(!self.options.header, |field| field.w_full().flex_shrink_0())
                .min_w_0()
                .h(px(CONTROL_HEIGHT))
                .child(
                    Input::new(search)
                        .small()
                        .prefix(
                            Icon::empty()
                                .path("icons/search.svg")
                                .small()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .min_h(px(CONTROL_HEIGHT))
                        .bg(cx.theme().table)
                        .text_size(px(FONT_BODY))
                        .aria_label(self.model["searchHint"].as_str().unwrap_or_default().to_owned()),
                );
            let field = if self.options.fold_buttons {
                let fold = |id: &'static str, icon: &str, tip: &'static str, open: bool| {
                    Button::new(id)
                        .small()
                        .h(px(CONTROL_HEIGHT))
                        .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                        .tooltip(tr(tip))
                        .accessibility_label(tr(tip))
                        .on_click(cx.listener(move |pane, _, _, cx| pane.open_all(open, cx)))
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .w_full()
                    .flex_shrink_0()
                    .child(field.flex_1().w_auto())
                    .child(fold("tree-expand-all", "chevrons-up-down", "lists.expand_all", true))
                    .child(fold(
                        "tree-collapse-all",
                        "chevrons-down-up",
                        "lists.collapse_all",
                        false,
                    ))
            } else {
                field
            };
            body = body.child(if self.options.header {
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .w_full()
                    .flex_shrink_0()
                    .child(
                        div()
                            .pr(px(SPACE_MD))
                            .flex_shrink_0()
                            .text_color(cx.theme().foreground)
                            .child(self.model["title"].as_str().unwrap_or_default().to_owned()),
                    )
                    .child(field)
                    .into_any_element()
            } else {
                field.into_any_element()
            });
        }
        if empty && self.query(cx).is_empty() {
            let owner = weak.clone();
            let mut state =
                super::notice::empty("folder-tree", "", self.model["empty"].as_str().unwrap_or_default(), cx)
                    .id("empty-tree-state")
                    .flex_1()
                    .min_h_0();
            if let Some(buttons) = self.buttons(false, cx) {
                state = state.child(buttons);
            }
            return body.child(state.context_menu(move |mut menu, _, cx| {
                let Some(pane) = owner.upgrade() else {
                    return menu;
                };
                let (idle, specs) = {
                    let pane = pane.read(cx);
                    let specs: Vec<Value> = pane.model["buttons"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|spec| spec["hidden"] != true || enabled(spec, None))
                        .cloned()
                        .collect();
                    (pane.options.idle, specs)
                };
                for spec in specs {
                    let label = spec["label"].as_str().unwrap_or_default().to_owned();
                    let icon = spec["icon"].as_str().unwrap_or("circle").to_owned();
                    let disabled = idle || !enabled(&spec, None);
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                            .disabled(disabled)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |pane, cx| pane.press(spec.clone(), None, cx));
                            }),
                    );
                }
                menu
            }));
        }
        body = body.child(
            div()
                .id(SharedString::from(format!("{}-tree", self.id)))
                .flex_1()
                .min_h_0()
                .relative()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().input)
                .bg(cx.theme().table)
                .child(list)
                .when(self.visible_empty, |frame| {
                    let message = if self.query(cx).is_empty() {
                        self.model["empty"].as_str().unwrap_or_default().to_owned()
                    } else {
                        tr("lists.no_matches").to_owned()
                    };
                    frame.child(
                        div()
                            .id(SharedString::from(format!("{}-empty-overlay", self.id)))
                            .test_support()
                            .aria_label(message.clone())
                            .absolute()
                            .inset_0()
                            .p(px(SPACE_MD))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_center()
                            .text_color(cx.theme().muted_foreground)
                            .child(div().w_full().min_w_0().child(message)),
                    )
                }),
        );
        if let Some(buttons) = self.buttons(true, cx) {
            body = body.child(buttons);
        }
        body
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{ancestor_ids, compact_of, enabled, key_spec, Node, Options};
    use serde_json::{json, Value};

    fn node(kind: &str) -> Node {
        Node {
            id: format!("{kind}-1"),
            kind: kind.into(),
            label: kind.into(),
            detail: Value::Null,
            confirm: Value::Null,
        }
    }

    #[test]
    fn compact_of_folds_grid_as_one_and_respects_compact_flag() {
        let narrow = Options {
            width: 300.,
            ..Options::default()
        };
        // A 4-column grid at 300px folds every row together (69px per slot < 80px).
        assert!(compact_of(narrow, 0, 4.));
        assert!(compact_of(narrow, 1, 4.));
        // A 2-column grid at 300px keeps labels on every row (146px per slot >= 80px).
        assert!(!compact_of(narrow, 0, 2.));
        assert!(!compact_of(narrow, 1, 2.));
        // Explicit compact stays compact even when width is wide.
        let forced = Options {
            compact: true,
            width: 800.,
            ..Options::default()
        };
        assert!(compact_of(forced, 0, 2.));
        assert!(compact_of(forced, 1, 2.));
        // icons_first folds only the first row.
        let first_only = Options {
            icons_first: true,
            width: 800.,
            ..Options::default()
        };
        assert!(compact_of(first_only, 0, 2.));
        assert!(!compact_of(first_only, 1, 2.));
    }

    #[test]
    fn ancestor_ids_finds_nested_folders_and_enabled_checks_needs() {
        let nodes = json!([
            {
                "id": "g1",
                "kind": "group",
                "children": [
                    {
                        "id": "g2",
                        "kind": "group",
                        "children": [
                            {"id": "a1", "kind": "action"}
                        ]
                    }
                ]
            }
        ]);
        let mut ancestors = Vec::new();
        assert!(ancestor_ids(&nodes, "a1", &mut ancestors));
        assert_eq!(ancestors, vec!["g2", "g1"]);

        let mut missing = Vec::new();
        assert!(!ancestor_ids(&nodes, "unknown", &mut missing));
        assert!(missing.is_empty());

        let needs_action = json!({"id": "edit", "needs": ["action"]});
        assert!(enabled(&needs_action, Some(&node("action"))));
        assert!(!enabled(&needs_action, Some(&node("group"))));
        assert!(!enabled(&needs_action, None));
    }

    #[test]
    fn f2_picks_rename_group_rename_or_edit_for_node_kind() {
        let buttons = vec![
            json!({"id": "edit", "needs": ["action"]}),
            json!({"id": "group_rename", "needs": ["group"]}),
        ];
        assert_eq!(
            key_spec("f2", &buttons, &node("group")).map(|spec| spec["id"].clone()),
            Some(json!("group_rename"))
        );
        assert_eq!(
            key_spec("f2", &buttons, &node("action")).map(|spec| spec["id"].clone()),
            Some(json!("edit"))
        );
        assert!(key_spec("enter", &buttons, &node("group")).is_none());

        let with_rename = vec![
            json!({"id": "edit", "needs": ["action"]}),
            json!({"id": "rename", "needs": ["action"]}),
        ];
        assert_eq!(
            key_spec("f2", &with_rename, &node("action")).map(|spec| spec["id"].clone()),
            Some(json!("rename"))
        );
    }

    #[test]
    fn header_buttons_fold_secondary_actions_before_squeezing_the_title() {
        let specs = vec![
            json!({"id": "add", "label": "Add"}),
            json!({"id": "import", "label": "Import"}),
            json!({"id": "templates", "label": "Templates"}),
            json!({"id": "templates_hide", "label": "Hide template actions"}),
        ];
        assert_eq!(super::header_fold("Actions", &specs, 1280.), (false, false));
        assert_eq!(super::header_fold("Actions", &specs, 620.), (true, false));
        assert_eq!(super::header_fold("Actions", &specs, 320.), (true, true));
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn matching_ids(pane: &super::TreePane, cx: &gpui_kit::App) -> Vec<String> {
        fn collect(items: &[gpui_kit::component::tree::TreeItem], out: &mut Vec<String>) {
            for item in items {
                out.push(item.id.to_string());
                collect(&item.children, out);
            }
        }
        let query = pane.query(cx);
        let items = pane.items(&pane.model["nodes"], &query);
        let mut ids = Vec::new();
        collect(&items, &mut ids);
        ids
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn search_input(
        pane: &super::TreePane,
    ) -> Option<gpui_kit::Entity<gpui_kit::component::input::InputState>> {
        pane.search.clone()
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn is_visible_empty(pane: &super::TreePane) -> bool {
        pane.visible_empty
    }

    /// Gives the keyboard to the tree's rows (as a click on one does).
    #[cfg(feature = "test-support")]
    pub(crate) fn focus_rows(
        pane: &gpui_kit::Entity<super::TreePane>,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    ) {
        let state = pane.read(cx).state.clone();
        state.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Presses a key (with its modifiers, `shift-f10`) where the keyboard is.
    #[cfg(feature = "test-support")]
    pub(crate) fn press(key: &str, window: &mut gpui_kit::Window, cx: &mut gpui_kit::App) {
        use gpui_kit::test::TestEventExt;
        window.key_down(key, false, cx);
        window.key_up(key, cx);
    }

    #[cfg(feature = "test-support")]
    mod ui {
        use super::super::{Options, TreePane};
        use super::{focus_rows, is_visible_empty, matching_ids, press, search_input};
        use gpui_kit::test::{TestQueryExt, TestWindowExt};
        use gpui_kit::{
            div, px, size, AppContext, Bounds, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext,
            Window, WindowBounds, WindowOptions,
        };
        use serde_json::json;

        struct TreeHost(Entity<TreePane>);
        impl Render for TreeHost {
            fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
                div().size_full().p_4().child(self.0.clone())
            }
        }

        fn open_tree(
            model: serde_json::Value,
            searchable: bool,
            options: Options,
            cx: &mut TestAppContext,
        ) -> (gpui_kit::WindowHandle<gpui_kit::base::Root>, Entity<TreePane>) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<TreePane>>>> =
                std::rc::Rc::new(std::cell::RefCell::new(None));
            let s = slot.clone();
            let window = cx.update(|cx| {
                let bounds = Bounds {
                    origin: gpui_kit::Point::default(),
                    size: size(px(480.), px(600.)),
                };
                let (window, _) = gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| {
                        let pane = cx.new(|cx| TreePane::new("test", model, searchable, options, window, cx));
                        *s.borrow_mut() = Some(pane.clone());
                        cx.new(|_| TreeHost(pane))
                    },
                )
                .expect("open test window");
                window.downcast::<gpui_kit::base::Root>().expect("root window")
            });
            let pane = slot.borrow().clone().expect("pane created");
            (window, pane)
        }

        fn type_text(
            input: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
            text: &str,
            window: &mut Window,
            cx: &mut gpui_kit::App,
        ) {
            use gpui_kit::test::TestEventExt;
            input.update(cx, |input, cx| input.focus(window, cx));
            window.key_down("ctrl-a", false, cx);
            window.key_up("ctrl-a", cx);
            if text.is_empty() {
                window.key_down("backspace", false, cx);
                window.key_up("backspace", cx);
            } else {
                window.input(text, cx);
            }
        }

        #[gpui_kit::test]
        fn search_filters_labels_details_and_shows_empty_overlay(cx: &mut TestAppContext) {
            let model = json!({
                "title": "Pick Trigger",
                "searchHint": "Search triggers",
                "empty": "No triggers configured.",
                "nodes": [
                    {
                        "id": "cat-twitch",
                        "kind": "category",
                        "label": "Twitch",
                        "children": [
                            {
                                "id": "t-follow",
                                "kind": "item",
                                "label": "Follow",
                                "detail": {"text": "Fires when a new follower arrives."}
                            },
                            {
                                "id": "t-sub",
                                "kind": "item",
                                "label": "Subscription",
                                "detail": {"text": "Fires when someone subscribes."}
                            }
                        ]
                    },
                    {
                        "id": "cat-obs",
                        "kind": "category",
                        "label": "OBS Studio",
                        "children": [
                            {
                                "id": "t-scene",
                                "kind": "item",
                                "label": "Scene Changed",
                                "detail": {"text": "Active scene switched."}
                            }
                        ]
                    }
                ]
            });
            let (window, pane) = open_tree(
                model,
                true,
                Options {
                    closed: true,
                    ..Options::default()
                },
                cx,
            );
            let no_matches = crate::i18n::tr("lists.no_matches");
            let search = cx
                .update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    assert!(window.try_find_by_label(no_matches).is_none());
                    assert_eq!(
                        matching_ids(pane.read(cx), cx),
                        vec!["cat-twitch", "t-follow", "t-sub", "cat-obs", "t-scene"]
                    );
                    let search = search_input(pane.read(cx)).expect("search input");
                    // Search by item label filters tree and opens matching folder.
                    type_text(&search, "Scene", window, cx);
                    search
                })
                .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(matching_ids(pane.read(cx), cx), vec!["cat-obs", "t-scene"]);
                assert!(!is_visible_empty(pane.read(cx)));
                assert!(window.try_find_by_label(no_matches).is_none());

                // Search by detail text matches item.
                type_text(&search, "follower", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(matching_ids(pane.read(cx), cx), vec!["cat-twitch", "t-follow"]);

                // Zero matching items must display the no-matches overlay even when nodes is non-empty.
                type_text(&search, "zzz-nomatch", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(matching_ids(pane.read(cx), cx).is_empty());
                assert!(is_visible_empty(pane.read(cx)));
                let overlay = window
                    .try_find_by_label(no_matches)
                    .expect("no-matches overlay should render when search matches 0 items");
                assert_eq!(overlay.label(), Some(no_matches));

                // Clearing search restores all nodes and removes the overlay.
                type_text(&search, "", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(!is_visible_empty(pane.read(cx)));
                assert!(window.try_find_by_label(no_matches).is_none());
                assert_eq!(
                    matching_ids(pane.read(cx), cx),
                    vec!["cat-twitch", "t-follow", "t-sub", "cat-obs", "t-scene"]
                );
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn external_filter_updates_non_searchable_tree(cx: &mut TestAppContext) {
            let model = json!({
                "title": "Triggers",
                "empty": "None",
                "nodes": [
                    {"id": "t1", "kind": "trigger", "label": "Chat Message"},
                    {"id": "t2", "kind": "trigger", "label": "Channel Follow"}
                ]
            });
            let (window, pane) = open_tree(model, false, Options::default(), cx);
            let no_matches = crate::i18n::tr("lists.no_matches");
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                pane.update(cx, |pane, cx| pane.set_filter("Follow", cx));
                window.render_frame(cx);
                assert_eq!(matching_ids(pane.read(cx), cx), vec!["t2"]);
                assert!(window.try_find_by_label(no_matches).is_none());

                pane.update(cx, |pane, cx| pane.set_filter("zzz", cx));
                window.render_frame(cx);
                assert!(matching_ids(pane.read(cx), cx).is_empty());
                assert!(window.try_find_by_label(no_matches).is_some());

                pane.update(cx, |pane, cx| pane.set_filter("", cx));
                window.render_frame(cx);
                assert_eq!(matching_ids(pane.read(cx), cx), vec!["t1", "t2"]);
                assert!(window.try_find_by_label(no_matches).is_none());
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn select_keeps_revealed_ancestor_open_across_set_model_and_idle_blocks_press(cx: &mut TestAppContext) {
            let model = json!({
                "title": "Actions",
                "nodes": [
                    {
                        "id": "g1",
                        "kind": "group",
                        "label": "Group 1",
                        "children": [
                            {"id": "a1", "kind": "action", "label": "Action 1"}
                        ]
                    }
                ],
                "buttons": [
                    {"id": "edit", "label": "Edit", "icon": "pencil", "needs": ["action"]}
                ]
            });
            let (window, pane) = open_tree(
                model.clone(),
                true,
                Options {
                    closed: true,
                    ..Options::default()
                },
                cx,
            );
            let pressed = std::rc::Rc::new(std::cell::Cell::new(0usize));
            let pressed_cb = pressed.clone();
            cx.update_window(window.into(), |_, window, cx| {
                cx.subscribe(&pane, move |_, event: &super::super::PaneEvent, _| {
                    if matches!(event, super::super::PaneEvent::Press { .. }) {
                        pressed_cb.set(pressed_cb.get() + 1);
                    }
                })
                .detach();
                window.render_frame(cx);

                // Selecting a child inside a closed folder marks the ancestor expanded so set_model preserves it.
                pane.update(cx, |pane, cx| pane.select("a1", cx));
                assert_eq!(pane.read(cx).selected().map(|n| n.id.as_str()), Some("a1"));
                pane.update(cx, |pane, cx| pane.set_model(model.clone(), cx));
                assert_eq!(pane.read(cx).selected().map(|n| n.id.as_str()), Some("a1"));

                // Idle panes ignore press events.
                let spec = model["buttons"][0].clone();
                let node = pane.read(cx).selected().cloned();
                pane.update(cx, |pane, cx| {
                    pane.set_options(
                        Options {
                            idle: true,
                            ..Options::default()
                        },
                        cx,
                    );
                    pane.press(spec.clone(), node.clone(), cx);
                });
                assert_eq!(pressed.get(), 0);
                pane.update(cx, |pane, cx| {
                    pane.set_options(Options::default(), cx);
                    pane.press(spec, node, cx);
                });
            })
            .unwrap();
            cx.run_until_parked();
            assert_eq!(pressed.get(), 1);
        }

        fn actions_model() -> serde_json::Value {
            json!({
                "title": "Actions",
                "nodes": [
                    {
                        "id": "g1",
                        "kind": "group",
                        "label": "Group 1",
                        "children": [
                            {"id": "a1", "kind": "action", "label": "Action 1"},
                            {"id": "a2", "kind": "action", "label": "Action 2"}
                        ]
                    }
                ],
                "buttons": [
                    {"id": "rename", "label": "Rename", "icon": "pencil", "needs": ["action"]},
                    {"id": "delete", "label": "Delete", "icon": "trash-2", "needs": ["action"]}
                ]
            })
        }

        #[gpui_kit::test]
        fn the_menu_key_and_shift_f10_open_the_selected_rows_menu(cx: &mut TestAppContext) {
            let (window, pane) = open_tree(actions_model(), true, Options::default(), cx);
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                pane.update(cx, |pane, cx| pane.select("a1", cx));
                window.render_frame(cx);
                assert!(window.try_find("popup-menu").is_none());
                focus_rows(&pane, window, cx);
                press("shift-f10", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(pane.read(cx).key_menu.is_open(), "Shift+F10 opens the row's menu");
                let menu = window.find("popup-menu").bounds();
                for label in ["Rename", "Delete"] {
                    let item = window.find_by_label(label).bounds();
                    assert!(menu.contains(&item.center()), "{label} is in the menu");
                }
                // It hangs under the selected row.
                let row = window.find("test-row-1").bounds();
                assert!(menu.top() >= row.top(), "{menu:?} under {row:?}");
                press("escape", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(!pane.read(cx).key_menu.is_open(), "Escape closes it");
                assert!(window.try_find("popup-menu").is_none());
                focus_rows(&pane, window, cx);
                press("menu", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert!(pane.read(cx).key_menu.is_open(), "the Menu key opens it too");
                assert!(window.try_find("popup-menu").is_some());
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn a_folded_or_searched_away_pick_stays_picked(cx: &mut TestAppContext) {
            let (window, pane) = open_tree(
                actions_model(),
                true,
                Options {
                    closed: true,
                    ..Options::default()
                },
                cx,
            );
            let cleared = std::rc::Rc::new(std::cell::Cell::new(false));
            let cleared_cb = cleared.clone();
            cx.update_window(window.into(), |_, window, cx| {
                cx.subscribe(&pane, move |_, event: &super::super::PaneEvent, _| {
                    if matches!(event, super::super::PaneEvent::Selected(None)) {
                        cleared_cb.set(true);
                    }
                })
                .detach();
                window.render_frame(cx);
                pane.update(cx, |pane, cx| pane.select("a1", cx));
                pane.update(cx, |pane, cx| pane.open_all(false, cx));
                window.render_frame(cx);
                assert_eq!(pane.read(cx).selected().map(|n| n.id.as_str()), Some("a1"));
                assert!(!cleared.get(), "Collapse all keeps the pick");
                // Opened again, the row shows as picked.
                pane.update(cx, |pane, cx| pane.open_all(true, cx));
                assert_eq!(
                    pane.read(cx)
                        .state
                        .read(cx)
                        .selected_item()
                        .map(|item| item.id.to_string()),
                    Some("a1".into())
                );
                let search = search_input(pane.read(cx)).expect("search input");
                type_text(&search, "zzz", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(pane.read(cx).selected().map(|n| n.id.as_str()), Some("a1"));
                assert!(!cleared.get(), "a search that hides it keeps the pick");
                // Gone from the model: nothing is picked.
                let mut model = actions_model();
                model["nodes"][0]["children"] = json!([{"id": "a2", "kind": "action", "label": "Action 2"}]);
                pane.update(cx, |pane, cx| pane.set_model(model, cx));
                assert!(pane.read(cx).selected().is_none());
            })
            .unwrap();
            cx.run_until_parked();
            assert!(cleared.get());
        }

        #[gpui_kit::test]
        fn enter_opens_a_row_with_nothing_to_edit_and_folds_a_folder(cx: &mut TestAppContext) {
            let model = json!({
                "nodes": [
                    {
                        "id": "cat",
                        "kind": "category",
                        "label": "Twitch",
                        "children": [{"id": "101", "kind": "item", "label": "Follow"}]
                    }
                ]
            });
            let (window, pane) = open_tree(model, true, Options::default(), cx);
            let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
            let opened_cb = opened.clone();
            cx.update_window(window.into(), |_, window, cx| {
                cx.subscribe(&pane, move |_, event: &super::super::PaneEvent, _| {
                    if let super::super::PaneEvent::Activate(node) = event {
                        opened_cb.borrow_mut().push(node.id.clone());
                    }
                })
                .detach();
                window.render_frame(cx);
                pane.update(cx, |pane, cx| pane.select("cat", cx));
                focus_rows(&pane, window, cx);
                press("enter", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            assert!(opened.borrow().is_empty(), "a folder doesn't open");
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                pane.update(cx, |pane, cx| pane.select("101", cx));
                window.render_frame(cx);
                focus_rows(&pane, window, cx);
                press("enter", window, cx);
            })
            .unwrap();
            cx.run_until_parked();
            assert_eq!(*opened.borrow(), vec!["101"]);
        }

        #[gpui_kit::test]
        fn rows_are_drawn_from_looks_worked_out_with_the_model(cx: &mut TestAppContext) {
            let model = json!({
                "nodes": [
                    {"id": "t1", "kind": "trigger", "label": "Follow", "toggle": {"checked": true, "label": "On", "action": "switch"}},
                    {"id": "t2", "kind": "trigger", "label": "Cheer", "muted": true}
                ],
                "buttons": [{"id": "switch", "label": "On/Off", "icon": "power", "needs": ["trigger"]}]
            });
            let (window, pane) = open_tree(model.clone(), false, Options::default(), cx);
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                {
                    let visuals = &pane.read(cx).visuals;
                    assert_eq!(visuals.len(), 2);
                    assert!(visuals["t1"].toggle.is_some());
                    assert!(visuals["t2"].muted && visuals["t2"].off);
                }
                assert!(window.try_find("test-toggle-0").is_some());
                // Drawing reads the looks, not the model: a model changed behind the pane's back draws the same.
                pane.update(cx, |pane, cx| {
                    pane.model["nodes"][0]["toggle"] = serde_json::Value::Null;
                    cx.notify();
                });
                window.render_frame(cx);
                assert!(window.try_find("test-toggle-0").is_some());
                // A new model works them out again.
                let mut model = model.clone();
                model["nodes"][0]["toggle"] = serde_json::Value::Null;
                pane.update(cx, |pane, cx| pane.set_model(model, cx));
                window.render_frame(cx);
                assert!(window.try_find("test-toggle-0").is_none());
                assert!(pane.read(cx).visuals["t1"].toggle.is_none());
            })
            .unwrap();
        }
    }
}
