//! Virtualized rows with shared action definitions for buttons and context menus.

use super::layer::OnTop;
use crate::i18n::tr;
use crate::i18n::trf;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    switch::Switch,
    table::{Column, ColumnSort, TableDelegate, TableState},
    ActiveTheme, Disableable, Icon, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Add,
    Edit,
    Toggle,
    Delete,
    Connect,
    ConnectAll,
    DisconnectAll,
    Refresh,
    /// An operation the core describes itself: an index into the model's `actions`.
    Custom(usize),
}
impl Action {
    pub const ALL: [Self; 4] = [Self::Add, Self::Edit, Self::Toggle, Self::Delete];
    pub const CONNECTIONS: [Self; 4] = [Self::Connect, Self::ConnectAll, Self::DisconnectAll, Self::Refresh];
    fn named(id: &str) -> Option<Self> {
        Some(match id {
            "add" => Self::Add,
            "edit" => Self::Edit,
            "toggle" => Self::Toggle,
            "delete" => Self::Delete,
            "connect" => Self::Connect,
            "connect-all" => Self::ConnectAll,
            "disconnect-all" => Self::DisconnectAll,
            "refresh" => Self::Refresh,
            _ => return None,
        })
    }
    /// The buttons the model lists, in its order.
    pub fn base_actions(model: &Value) -> Vec<Self> {
        match model["actions"].as_array() {
            None => Self::ALL.to_vec(),
            Some(actions) => actions
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| match entry.as_str() {
                    Some(id) => Self::named(id),
                    None => entry.is_object().then_some(Self::Custom(index)),
                })
                .collect(),
        }
    }
    pub fn actions(model: &Value) -> Vec<Self> {
        let mut actions = Self::base_actions(model);
        if model["switchToggle"] == true && !actions.iter().any(|action| matches!(action, Self::Toggle)) {
            actions.push(Self::Toggle);
        }
        if model["connection"].is_object() {
            if !actions.iter().any(|action| matches!(action, Self::Connect)) {
                actions.push(Self::Connect);
            }
            if model["rows"].as_array().is_some_and(|rows| rows.len() > 1) {
                actions.push(Self::ConnectAll);
                actions.push(Self::DisconnectAll);
            }
        }
        actions
    }
    /// A stable id for the core's `can` flags and for button ids.
    pub fn id(self, model: &Value) -> String {
        match self {
            Self::Add => "add".into(),
            Self::Edit => "edit".into(),
            Self::Toggle => "toggle".into(),
            Self::Delete => "delete".into(),
            Self::Connect => "connect".into(),
            Self::ConnectAll => "connect-all".into(),
            Self::DisconnectAll => "disconnect-all".into(),
            Self::Refresh => "refresh".into(),
            Self::Custom(index) => model["actions"][index]["id"].as_str().unwrap_or_default().to_owned(),
        }
    }
    pub fn label(self, model: &Value) -> String {
        match self {
            Self::Custom(index) => model["actions"][index]["label"].as_str().unwrap_or_default().to_owned(),
            _ => tr(match self {
                Self::Add => "btn.add",
                Self::Edit => "btn.edit",
                Self::Toggle => "btn.on_off",
                Self::Delete => "btn.delete",
                Self::Connect => "btn.connect",
                Self::ConnectAll => "btn.connect_all",
                Self::DisconnectAll => "btn.disconnect_all",
                _ => "btn.refresh",
            })
            .to_owned(),
        }
    }
    pub fn icon(self, model: &Value) -> Icon {
        match self {
            Self::Custom(index) => Icon::empty().path(format!(
                "icons/{}.svg",
                model["actions"][index]["icon"].as_str().unwrap_or("circle")
            )),
            _ => Icon::empty().path(match self {
                Self::Add => "icons/plus.svg",
                Self::Edit => "icons/pencil.svg",
                Self::Toggle => "icons/power.svg",
                Self::Delete => "icons/trash-2.svg",
                Self::Connect | Self::ConnectAll => "icons/plug.svg",
                Self::DisconnectAll => "icons/unplug.svg",
                _ => "icons/refresh-cw.svg",
            }),
        }
    }
    pub fn enabled(self, model: &Value, row: Option<usize>) -> bool {
        let row = row.filter(|row| *row < model["rows"].as_array().map_or(0, Vec::len));
        let allowed = |row: usize, id: &str| model["rows"][row]["can"][id] != false;
        match self {
            Self::Connect if row.is_none() && model["connection"].is_object() => {
                model["rows"].as_array().is_some_and(|rows| !rows.is_empty())
            }
            Self::ConnectAll => model["connection"]["canConnect"] == true,
            Self::DisconnectAll => model["connection"]["canDisconnect"] == true,
            Self::Refresh | Self::Add => true,
            Self::Custom(index) => {
                let spec = &model["actions"][index];
                spec["enabled"] != false
                    && (spec["needs"] != "row"
                        || row.is_some_and(|row| allowed(row, spec["id"].as_str().unwrap_or_default())))
            }
            _ => row.is_some_and(|row| allowed(row, &self.id(model))),
        }
    }
    /// Why the button is off, when the core says (shown on hover).
    pub fn tip(self, model: &Value) -> Option<String> {
        match self {
            Self::Custom(index) => model["actions"][index]["tip"].as_str().map(str::to_owned),
            _ => None,
        }
    }
    pub fn row_label(self, model: &Value, row: Option<usize>) -> String {
        if matches!(self, Self::Connect) {
            match row {
                Some(row) if model["rows"][row]["connected"] == true => return tr("btn.disconnect").to_owned(),
                Some(_) => return tr("btn.connect").to_owned(),
                None if model["connection"].is_object() => {
                    let count = model["rows"].as_array().map_or(0, Vec::len);
                    if count == 0 {
                        return tr("btn.connect").to_owned();
                    }
                    if model["connection"]["canConnect"] == true {
                        return tr(if count > 1 { "btn.connect_all" } else { "btn.connect" }).to_owned();
                    }
                    return tr(if count > 1 {
                        "btn.disconnect_all"
                    } else {
                        "btn.disconnect"
                    })
                    .to_owned();
                }
                _ => {}
            }
        }
        self.label(model)
    }
    pub fn row_icon(self, model: &Value, row: Option<usize>) -> Icon {
        if matches!(self, Self::Connect) {
            let disconnecting = match row {
                Some(row) => model["rows"][row]["connected"] == true,
                None => {
                    model["rows"].as_array().is_some_and(|rows| !rows.is_empty())
                        && model["connection"]["canConnect"] != true
                }
            };
            return Icon::empty().path(if disconnecting {
                "icons/unplug.svg"
            } else {
                "icons/plug.svg"
            });
        }
        self.icon(model)
    }
}
pub type Handler = Rc<dyn Fn(Action, usize, &mut Window, &mut App)>;

/// A row's menu opened from the keyboard (the Menu key or Shift+F10): the same items as its right-click
/// menu, drawn under the row and focused, so arrows, Enter and Escape work as in any menu. `Rows` and
/// `TreePane` share it.
#[derive(Clone, Default)]
pub struct KeyMenu(Rc<RefCell<KeyMenuState>>);
#[derive(Default)]
struct KeyMenuState {
    menu: Option<Entity<PopupMenu>>,
    _dismissed: Option<Subscription>,
}
impl KeyMenu {
    /// Whether this key opens the selected row's menu.
    pub fn wanted(keystroke: &Keystroke) -> bool {
        let keys = &keystroke.modifiers;
        if keys.control || keys.alt || keys.platform {
            return false;
        }
        match keystroke.key.as_str() {
            "menu" => true,
            "f10" => keys.shift,
            _ => false,
        }
    }

    /// Builds the menu and focuses it; Escape, a pick or a click outside closes it and gives the focus back.
    pub fn open(
        &self,
        build: impl FnOnce(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu,
        window: &mut Window,
        cx: &mut App,
    ) {
        let back = window.focused(cx);
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = build(menu, window, cx);
            match back {
                Some(handle) => menu.action_context(handle),
                None => menu,
            }
        });
        menu.focus_handle(cx).focus(window, cx);
        let state = Rc::downgrade(&self.0);
        let dismissed = window.subscribe(&menu, cx, move |_, _: &DismissEvent, window, _| {
            if let Some(state) = state.upgrade() {
                state.borrow_mut().menu = None;
                window.refresh();
            }
        });
        let mut state = self.0.borrow_mut();
        state.menu = Some(menu);
        state._dismissed = Some(dismissed);
    }

    #[cfg(all(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.0.borrow().menu.is_some()
    }

    /// The open menu, for the row it is about: it hangs under that row.
    pub fn element(&self) -> Option<AnyElement> {
        let menu = self.0.borrow().menu.clone()?;
        Some(
            div()
                .absolute()
                .left(px(crate::theme::SPACE_LG))
                .top(relative(1.))
                .child(
                    deferred(anchored().snap_to_window_with_margin(px(8.)).child(menu))
                        .with_priority(gpui_kit::base::POPUP_PRIORITY),
                )
                .into_any_element(),
        )
    }
}

fn row_label(cmd: &Value) -> String {
    cmd["label"].as_str().unwrap_or_default().to_owned()
}

fn command_item(menu: PopupMenu, cmd: &Value, index: usize, row: usize, handler: &Handler) -> PopupMenu {
    if cmd["separator"] == true {
        return menu.separator();
    }
    let handler = handler.clone();
    let item = PopupMenuItem::new(row_label(cmd))
        .disabled(cmd["enabled"] == false)
        .on_click(move |_, window, cx| handler(Action::Custom(index), row, window, cx));
    menu.item(match cmd["checked"].as_bool() {
        Some(on) => item.checked(on),
        None => item,
    })
}

/// A row's menu: every action, greyed where the row can't take it (right-click and keyboard alike).
pub(super) fn row_menu(
    model: &Value,
    handler: &Handler,
    row: usize,
    mut menu: PopupMenu,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    if let Some(commands) = model["rows"][row]["commands"].as_array() {
        for (index, cmd) in commands.iter().enumerate().filter(|(_, c)| c["within"] != true) {
            menu = if let Some(places) = cmd["places"].as_array() {
                // A menu of its own, of commands that follow in the same list.
                let inside: Vec<_> = places
                    .iter()
                    .filter_map(|p| p.as_u64().map(|p| p as usize))
                    .filter_map(|p| Some((p, commands.get(p)?.clone())))
                    .collect();
                let inner = PopupMenu::build(window, cx, |menu, _, _| {
                    let menu = menu.scrollable(inside.len() > 10).max_h(px(320.));
                    inside
                        .iter()
                        .fold(menu, |menu, (i, cmd)| command_item(menu, cmd, *i, row, handler))
                });
                // A table builds its menu away from the menu's own context, so the two are tied here: a
                // pick or a click outside closes both.
                let whole = menu.focus_handle(cx);
                window
                    .subscribe(&inner, cx, move |_, _: &DismissEvent, window, cx| {
                        whole.dispatch_action(&gpui_kit::base::actions::Cancel, window, cx)
                    })
                    .detach();
                menu.item(
                    PopupMenuItem::submenu(row_label(cmd), inner).when_some(cmd["icon"].as_str(), |item, name| {
                        item.icon(Icon::empty().path(format!("icons/{name}.svg")))
                    }),
                )
            } else {
                command_item(menu, cmd, index, row, handler)
            };
        }
        return menu;
    }
    for action in Action::actions(model) {
        let handler = handler.clone();
        menu = menu.item(
            PopupMenuItem::new(action.row_label(model, Some(row)))
                .icon(action.row_icon(model, Some(row)))
                .disabled(!action.enabled(model, Some(row)))
                .on_click(move |_, window, cx| handler(action, row, window, cx)),
        );
    }
    menu
}

/// Called with a column key and whether it should sort descending, when a header asks for it.
pub type Sorter = Rc<dyn Fn(String, bool, &mut Window, &mut App)>;
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Group(usize, usize),
    Item(usize),
}

#[derive(Clone, Default)]
pub(super) struct TableActions {
    pub route: String,
    pub table: String,
    pub filtered: bool,
    pub collapsed: Vec<String>,
    pub groups: Vec<String>,
}
impl TableActions {
    pub fn send(&self, mut request: Value) {
        let operation = if request["action"] == "add" { "form" } else { "table" };
        request["request"] = "StreamerzTable".into();
        request["tableId"] = self.table.clone().into();
        request["id"] = format!("{}:{operation}", self.route).into();
        crate::send(request);
    }
    pub fn fold_all(&self, open: bool) {
        if !self.filtered {
            self.send(
                json!({"op":"layout","mode":"grouped","collapsed":if open { &[][..] } else { &self.groups[..] }}),
            );
        }
    }
    fn fold(&self, id: &str) {
        if self.filtered {
            return;
        }
        let mut ids = self.collapsed.clone();
        if let Some(i) = ids.iter().position(|s| s == id) {
            ids.remove(i);
        } else {
            ids.push(id.into());
        }
        self.send(json!({"op":"layout","collapsed":ids}));
    }
    fn group(&self, id: &str, action: &str) {
        if !self.filtered || action == "add" {
            self.send(json!({"op":"group","groupId":id,"action":action}));
        }
    }
    fn menu(&self, group: &Value, mut menu: PopupMenu) -> PopupMenu {
        let id = group["id"].as_str().unwrap_or_default().to_owned();
        let closed = self.collapsed.contains(&id);
        for (key, all) in [
            (if closed { "lists.expand" } else { "lists.collapse" }, None),
            ("lists.expand_all", Some(true)),
            ("lists.collapse_all", Some(false)),
        ] {
            let (ops, id) = (self.clone(), id.clone());
            menu = menu.item(
                PopupMenuItem::new(tr(key))
                    .disabled(self.filtered)
                    .on_click(move |_, _, _| match all {
                        Some(open) => ops.fold_all(open),
                        None => ops.fold(&id),
                    }),
            );
        }
        for button in group["buttons"].as_array().into_iter().flatten() {
            let (ops, id) = (self.clone(), id.clone());
            let action = button["id"].as_str().unwrap_or_default().to_owned();
            menu = menu.item(
                PopupMenuItem::new(button["label"].as_str().unwrap_or_default().to_owned())
                    .icon(Icon::empty().path(format!("icons/{}.svg", button["icon"].as_str().unwrap_or("folder"))))
                    .disabled(button["enabled"] == false || self.filtered && action != "add")
                    .on_click(move |_, _, _| ops.group(&id, &action)),
            );
        }
        menu
    }
}
pub struct Rows {
    projection: Option<Vec<Entry>>,
    pub(super) ops: Rc<TableActions>,
    order: Vec<usize>,
    pinned: bool,
    movable: bool,
    /// Shared with the list it shows, unless a search leaves rows out.
    pub model: Rc<Value>,
    pub action: Handler,
    pub sort: Sorter,
    /// The width the table has to draw in (0 until it is known): columns shrink to fit it and the
    /// last one takes what is left, so a narrow window needs no horizontal scrolling.
    pub fit: f32,
    visible: Vec<usize>,
    fitted: Vec<f32>,
    key_menu: KeyMenu,
    /// The row the keyboard's menu is about.
    key_row: Option<usize>,
}
impl Rows {
    pub fn new(model: impl Into<Rc<Value>>, action: Handler, sort: Sorter) -> Self {
        let mut rows = Self {
            ops: Rc::default(),
            projection: None,
            order: Vec::new(),
            pinned: false,
            movable: false,
            model: model.into(),
            action,
            sort,
            fit: 0.,
            visible: Vec::new(),
            fitted: Vec::new(),
            key_menu: KeyMenu::default(),
            key_row: None,
        };
        rows.layout();
        rows
    }

    pub(super) fn project(&mut self, route: &str, filtered: bool) {
        let groups = self.model["grouping"]["groups"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let ids = |list: &Value| {
            list.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        };
        self.ops = Rc::new(TableActions {
            route: route.into(),
            table: self.model["tableId"].as_str().unwrap_or_default().into(),
            filtered,
            collapsed: ids(&self.model["layout"]["collapsed"]),
            groups: groups
                .iter()
                .filter_map(|g| g["id"].as_str())
                .map(str::to_owned)
                .collect(),
        });
        self.projection = None;
        if self.model["layout"]["mode"] != "grouped" || groups.is_empty() {
            return;
        }
        let lookup: std::collections::HashMap<_, _> = self
            .ops
            .groups
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        if lookup.len() != groups.len() {
            return;
        }
        let mut buckets = vec![Vec::new(); groups.len()];
        for (i, row) in self.model["rows"].as_array().into_iter().flatten().enumerate() {
            let Some(&group) = row["groupId"].as_str().and_then(|id| lookup.get(id)) else {
                return;
            };
            buckets[group].push(i);
        }
        let mut entries = Vec::new();
        for (i, items) in buckets.into_iter().enumerate() {
            if items.is_empty() {
                continue;
            }
            entries.push(Entry::Group(i, items.len()));
            if filtered || !self.ops.collapsed.contains(&self.ops.groups[i]) {
                entries.extend(items.into_iter().map(Entry::Item));
            }
        }
        self.projection = Some(entries);
    }
    fn entry(&self, row: usize) -> Option<Entry> {
        match &self.projection {
            Some(entries) => entries.get(row).copied(),
            None => self.model["rows"].get(row).map(|_| Entry::Item(row)),
        }
    }
    pub fn item(&self, row: usize) -> Option<usize> {
        match self.entry(row)? {
            Entry::Item(i) => Some(i),
            _ => None,
        }
    }
    pub fn position(&self, item: usize) -> Option<usize> {
        match &self.projection {
            None => Some(item),
            Some(entries) => entries.iter().position(|e| *e == Entry::Item(item)),
        }
    }
    pub fn count(&self) -> usize {
        self.projection
            .as_ref()
            .map_or_else(|| self.model["rows"].as_array().map_or(0, Vec::len), Vec::len)
    }
    fn suppressed(&self, column: &Value) -> bool {
        self.projection.is_some() && column["key"] == self.model["grouping"]["column"]
    }
    fn moved(&self, from: usize, to: usize) -> Option<Vec<usize>> {
        if !self.movable || from == to || from.max(to) >= self.visible.len() || self.pinned && from.min(to) == 0 {
            return None;
        }
        let mut visible = self.visible.clone();
        let source = visible.remove(from);
        visible.insert(to, source);
        let mut order = self.order.clone();
        for (slot, source) in order.iter_mut().filter(|slot| self.visible.contains(slot)).zip(visible) {
            *slot = source;
        }
        Some(order)
    }
    fn reorder(&mut self, from: usize, to: usize) {
        if let Some(order) = self.moved(from, to) {
            self.order = order;
            let source = self.visible.remove(from);
            self.visible.insert(to, source);
            let width = self.fitted.remove(from);
            self.fitted.insert(to, width);
        }
    }
    fn keys(&self, order: &[usize]) -> Vec<Value> {
        order.iter().map(|&i| self.model["columns"][i]["key"].clone()).collect()
    }
    pub fn persist_order(&self) {
        self.ops.send(json!({"op":"layout","order":self.keys(&self.order)}));
    }
    fn menu(&self, row: usize, menu: PopupMenu, window: &mut Window, cx: &mut App) -> PopupMenu {
        match self.entry(row) {
            Some(Entry::Group(i, _)) => self.ops.menu(&self.model["grouping"]["groups"][i], menu),
            Some(Entry::Item(i)) => row_menu(&self.model, &self.action, i, menu, window, cx),
            None => menu,
        }
    }
    /// Recompute only when the model or measured width changes, never per visible cell.
    pub fn layout(&mut self) {
        let columns = self.model["columns"].as_array().map_or(&[][..], Vec::as_slice);
        let rows = self.model["rows"].as_array().map_or(&[][..], Vec::as_slice);
        self.pinned = columns
            .first()
            .is_some_and(|c| c["role"] == "switch" || rows.iter().take(64).any(|r| r["cells"][0].is_boolean()));
        let mut keys = std::collections::HashSet::new();
        self.movable = self.model["tableId"].is_string()
            && columns
                .iter()
                .all(|c| c["key"].as_str().is_some_and(|k| !k.is_empty() && keys.insert(k)));
        self.order.clear();
        if self.pinned {
            self.order.push(0);
        }
        for key in self.model["layout"]["order"].as_array().into_iter().flatten() {
            if let Some(i) = columns.iter().position(|c| c["key"] == *key) {
                if !self.order.contains(&i) {
                    self.order.push(i);
                }
            }
        }
        for i in 0..columns.len() {
            if !self.order.contains(&i) {
                self.order.push(i);
            }
        }
        let mut widths = Vec::with_capacity(columns.len());
        let mut naturals = Vec::with_capacity(columns.len());
        let mut mins = Vec::with_capacity(columns.len());
        let mut priorities = Vec::with_capacity(columns.len());
        let mut hidden = Vec::with_capacity(columns.len());
        for (index, column) in columns.iter().enumerate() {
            if index == 0 && self.pinned {
                widths.push(52.);
                naturals.push(52.);
                mins.push(52.);
                priorities.push(0);
                hidden.push(false);
                continue;
            }
            let sample = rows.iter().take(64).map(|row| &row["cells"][index]);
            let mut longest = 0;
            let mut logos = 0;
            let mut is_switch = false;
            let mut has_icon = false;
            for value in sample {
                is_switch |= value.is_boolean();
                has_icon |= value["icon"].is_string() || value["brand"].is_string() || value["health"].is_string();
                logos = logos.max(value["platforms"].as_array().map_or(0, Vec::len));
                longest = longest.max(
                    value
                        .as_str()
                        .or_else(|| value["text"].as_str())
                        .map_or(0, |s| s.chars().count()),
                );
            }
            let key = column["key"].as_str().unwrap_or_default();
            let header_chars = column["label"].as_str().map_or(0, |s| s.chars().count());
            let essential = is_switch || matches!(key, "name" | "command" | "action" | "what" | "agent" | "when");
            let priority = column["priority"]
                .as_u64()
                .unwrap_or(if essential { 0 } else { 1 + index as u64 });
            let icon_extra = if has_icon { 22. } else { 0. };
            let header_min = if is_switch {
                48.
            } else {
                (28. + header_chars as f32 * 7.2).min(110.)
            };
            let content_min = if is_switch {
                48.
            } else if logos > 0 {
                logos as f32 * 24. + 16.
            } else if longest == 0 {
                48.
            } else {
                (24. + icon_extra + longest as f32 * 6.4).clamp(64., if essential { 128. } else { 96. })
            };
            let min = content_min.max(header_min);
            let preferred = column["width"].as_f64().unwrap_or(160.) as f32;
            let content_width = 24. + icon_extra + longest as f32 * 7.6;
            let base = if is_switch || logos > 0 {
                min
            } else {
                preferred.min(content_width.max(min)).max(min)
            };
            let natural = if is_switch || logos > 0 {
                min
            } else {
                content_width.max(preferred).max(min).min(420.)
            };
            widths.push(base);
            naturals.push(natural);
            mins.push(min);
            priorities.push(priority);
            hidden.push(column["hidden"] == true || self.suppressed(column));
        }
        let shown = visible_columns(&mins, &priorities, &hidden, self.fit);
        self.visible = self.order.iter().copied().filter(|i| shown.contains(i)).collect();
        self.fitted = self.visible.iter().map(|&index| widths[index]).collect();
        let visible_mins: Vec<_> = self.visible.iter().map(|&index| mins[index]).collect();
        let visible_naturals: Vec<_> = self.visible.iter().map(|&index| naturals[index]).collect();
        // Expand columns below their natural content width first, then share leftover room across flexible text columns.
        let total: f32 = self.fitted.iter().sum();
        if total < self.fit {
            let mut spare = self.fit - total;
            let gaps: Vec<f32> = self
                .fitted
                .iter()
                .zip(visible_naturals.iter())
                .map(|(w, nat)| (nat - w).max(0.))
                .collect();
            let gap_sum: f32 = gaps.iter().sum();
            if gap_sum > 0. {
                let take = spare.min(gap_sum);
                for (w, g) in self.fitted.iter_mut().zip(gaps.iter()) {
                    *w += take * (*g / gap_sum);
                }
                spare -= take;
            }
            if spare > 0.5 {
                let flex: Vec<usize> = self
                    .visible
                    .iter()
                    .enumerate()
                    .filter(|(_, index)| {
                        matches!(
                            columns[**index]["key"].as_str(),
                            Some(
                                "description"
                                    | "what"
                                    | "command"
                                    | "config"
                                    | "text"
                                    | "message"
                                    | "action"
                                    | "name"
                                    | "why"
                            )
                        )
                    })
                    .map(|(pos, _)| pos)
                    .collect();
                if flex.is_empty() {
                    if let Some(width) = self
                        .fitted
                        .last_mut()
                        .filter(|_| !self.pinned || self.visible.len() > 1)
                    {
                        *width += spare;
                    }
                } else {
                    let per = spare / flex.len() as f32;
                    for pos in flex {
                        if let Some(width) = self.fitted.get_mut(pos) {
                            *width += per;
                        }
                    }
                }
            }
        } else {
            fit_widths_above(&mut self.fitted, &visible_mins, self.fit);
        }
    }

    pub fn hidden_columns(&self) -> impl Iterator<Item = usize> + '_ {
        let columns = self.model["columns"].as_array();
        (0..columns.map_or(0, Vec::len)).filter(move |index| {
            columns.is_some_and(|cols| cols[*index]["hidden"] != true && !self.suppressed(&cols[*index]))
                && !self.visible.contains(index)
        })
    }

    fn source_column(&self, index: usize) -> usize {
        self.visible.get(index).copied().unwrap_or(index)
    }
    pub fn id(&self, row: usize) -> Option<&str> {
        self.model["rows"][self.item(row)?]["id"].as_str()
    }

    /// Opens the selected row's menu from the keyboard, under that row, with the same items as its
    /// right-click menu. Returns whether there was a row to open it for.
    pub fn open_key_menu(table: &Entity<TableState<Self>>, window: &mut Window, cx: &mut App) -> bool {
        let Some(row) = table.read(cx).selected_row() else {
            return false;
        };
        table.update(cx, |table, cx| {
            table.scroll_to_row(row, cx);
            let rows = table.delegate_mut();
            rows.key_row = Some(row);
            rows.key_menu
                .open(|menu, window, cx| rows.menu(row, menu, window, cx), window, cx);
            cx.notify();
        });
        true
    }
}
impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        self.visible.len()
    }
    fn rows_count(&self, _: &App) -> usize {
        self.count()
    }
    fn move_column(&mut self, from: usize, to: usize, _: &mut Window, _: &mut Context<TableState<Self>>) {
        self.reorder(from, to);
    }
    fn column(&self, index: usize, _: &App) -> Column {
        let column = &self.model["columns"][self.source_column(index)];
        let key = column["key"].as_str().unwrap_or_default();
        let mut built = Column::new(key.to_owned(), column["label"].as_str().unwrap_or_default().to_owned())
            .width(px(self.fitted.get(index).copied().unwrap_or(160.)))
            .resizable(false)
            .paddings(Edges {
                top: px(0.),
                right: px(crate::theme::SPACE_MD),
                bottom: px(0.),
                left: px(crate::theme::SPACE_MD),
            });
        built = if self.pinned && index == 0 {
            built.fixed_left().movable(false)
        } else {
            built.movable(self.movable)
        };
        // A sortable column shows the model's current sort; the core sorts, so it covers every row.
        if column["sortable"] == true {
            built = if self.model["sort"]["column"] != key {
                built.sortable()
            } else if self.model["sort"]["desc"] == true {
                built.descending()
            } else {
                built.ascending()
            };
        }
        built
    }
    fn render_header(&mut self, _: &mut Window, cx: &mut Context<TableState<Self>>) -> Stateful<Div> {
        // A quiet small header line above the box.
        div()
            .id("header")
            .text_size(px(crate::theme::FONT_CAPTION))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(crate::theme::quiet(cx))
    }
    fn render_th(&mut self, index: usize, window: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let on_page = super::tip::on_page(window, cx);
        // A quiet small label above the box.
        // The sorted column is the bright one with an arrow; a sortable one sorts on a click.
        let column = &self.model["columns"][self.source_column(index)];
        let key = column["key"].as_str().unwrap_or_default().to_owned();
        let sorted = self.model["sort"]["column"] == key.as_str();
        let desc_first = column["descFirst"] == true;
        let flip = if sorted {
            self.model["sort"]["desc"] != true
        } else {
            desc_first
        };
        let sort = self.sort.clone();
        let click_key = key.clone();
        let power = self.pinned && index == 0;
        let label = if power {
            SharedString::from(tr("lists.columns.enabled"))
        } else {
            self.column(index, cx).name.clone()
        };
        let ops = self.ops.clone();
        let moves = [
            ("lists.columns.left", index.saturating_sub(1)),
            ("lists.columns.right", index + 1),
        ]
        .map(|(key, to)| (key, self.moved(index, to).map(|order| self.keys(&order))));
        div()
            .id(("th", index))
            .size_full()
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(crate::theme::FONT_CAPTION))
            .font_weight(FontWeight::BOLD)
            .when(sorted, |th| th.text_color(crate::theme::strong(cx)))
            .when(column["sortable"] == true, |th| {
                th.cursor_pointer()
                    .on_click(move |_, window, cx| sort(click_key.clone(), flip, window, cx))
            })
            // A label longer than its column ends in an ellipsis (it was cut mid-word), whole on hover.
            .min_w_0()
            .overflow_hidden()
            .aria_label(label.clone())
            .tooltip(super::tip::tip(label.clone(), on_page))
            .when(power, |th| {
                th.justify_center()
                    .child(Icon::empty().path("icons/power.svg").size_4())
            })
            .when(!power, |th| th.child(div().min_w_0().truncate().child(label)))
            .when(sorted, |th| {
                th.child(
                    gpui_kit::component::Icon::empty()
                        .path(if self.model["sort"]["desc"] == true {
                            "icons/arrow-down.svg"
                        } else {
                            "icons/arrow-up.svg"
                        })
                        .size_3(),
                )
            })
            .context_menu(move |mut menu, _, _| {
                if ops.table.is_empty() {
                    return menu;
                }
                for (key, order) in moves.clone() {
                    let ops = ops.clone();
                    menu = menu.item(
                        PopupMenuItem::new(tr(key))
                            .disabled(order.is_none())
                            .on_click(move |_, _, _| ops.send(json!({"op":"layout","order":order}))),
                    );
                }
                let ops = ops.clone();
                menu.item(
                    PopupMenuItem::new(tr("lists.columns.reset"))
                        .on_click(move |_, _, _| ops.send(json!({"op":"resetColumns"}))),
                )
            })
    }
    fn perform_sort(&mut self, index: usize, _: ColumnSort, window: &mut Window, cx: &mut Context<TableState<Self>>) {
        let column = &self.model["columns"][self.source_column(index)];
        let key = column["key"].as_str().unwrap_or_default().to_owned();
        // The same column flips; another starts as the model asks (dates newest first, text A to Z).
        let desc = if self.model["sort"]["column"] == key.as_str() {
            self.model["sort"]["desc"] != true
        } else {
            column["descFirst"] == true
        };
        (self.sort)(key, desc, window, cx);
    }
    fn render_td(
        &mut self,
        row: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let on_page = super::tip::on_page(window, cx);
        let column = self.source_column(column);
        // Every cell is centred in its row.
        let content = (|| -> AnyElement {
            let Some(row) = self.item(row) else {
                return div().into_any_element();
            };
            let record = &self.model["rows"][row];
            let value = &record["cells"][column];
            if let Some(commands) = record["commands"].as_array() {
                let handler = self.action.clone();
                let label = value["text"].as_str().unwrap_or_default().to_owned();
                let tip = value["tip"].as_str().unwrap_or(&label).to_owned();
                let mut cell = div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .w_full()
                    .gap(px(crate::theme::SPACE_XS));
                if let Some(health) = value["health"].as_str() {
                    let (icon, tone) = super::health::appearance(health, cx);
                    cell = cell.child(Icon::empty().path(format!("icons/{icon}.svg")).small().text_color(tone));
                } else if let Some(icon) = value["icon"].as_str() {
                    cell = cell.child(Icon::empty().path(format!("icons/{icon}.svg")).small());
                }
                cell = cell.child(
                    div()
                        .id(("row-name", row))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .cursor_pointer()
                        .tooltip(super::tip::tip(tip, on_page))
                        .child(label)
                        // A link in the row: it opens, the row isn't also picked (or edited on a double click).
                        .keeps_presses()
                        .on_click(move |_, window, cx| handler(Action::Custom(0), row, window, cx)),
                );
                if let Some(mark) = value["mark"].as_str() {
                    cell = cell.child(
                        Icon::empty()
                            .path(format!("icons/{mark}.svg"))
                            .small()
                            .text_color(crate::theme::quiet(cx)),
                    );
                }
                for (index, cmd) in commands.iter().enumerate().filter(|(_, c)| c["inline"] == true) {
                    let handler = self.action.clone();
                    let label = cmd["label"].as_str().unwrap_or_default().to_owned();
                    let button = Button::new(SharedString::from(format!("row-action-{row}-{index}")))
                        .small()
                        .ghost()
                        .disabled(cmd["enabled"] == false)
                        .tooltip(label)
                        .keeps_presses()
                        .on_click(move |_, window, cx| handler(Action::Custom(index), row, window, cx));
                    cell = cell.child(super::body::with_body(button, cmd["icon"].as_str(), None, cx));
                }
                return cell.into_any_element();
            }
            if let Some(index) = value["button"].as_u64() {
                let action = Action::Custom(index as usize);
                let handler = self.action.clone();
                return gpui_kit::component::button::Button::new(("cell-action", row))
                    .small()
                    .label(action.row_label(&self.model, Some(row)))
                    .icon(action.row_icon(&self.model, Some(row)))
                    .tooltip(value["tip"].as_str().unwrap_or_default().to_owned())
                    .disabled(!action.enabled(&self.model, Some(row)))
                    .keeps_presses()
                    .on_click(move |_, window, cx| handler(action, row, window, cx))
                    .into_any_element();
            }
            if let Some(checked) = value.as_bool() {
                let action = self.action.clone();
                // Turned in place: the row isn't also picked, nor edited by a quick second turn.
                return div()
                    .flex()
                    .keeps_presses()
                    .child(
                        Switch::new(("row-switch", row))
                            .small()
                            .accessibility_label(record["name"].as_str().unwrap_or_default().to_owned())
                            .checked(checked)
                            .disabled(
                                self.model["switchToggle"] != true
                                    && !Action::base_actions(&self.model)
                                        .iter()
                                        .any(|action| matches!(action, Action::Toggle)),
                            )
                            .on_click(move |_, window, cx| action(Action::Toggle, row, window, cx)),
                    )
                    .into_any_element();
            }
            if let Some(platforms) = value["platforms"].as_array() {
                return div()
                    .flex()
                    .items_center()
                    .gap(px(crate::theme::SPACE_SM))
                    .children(platforms.iter().filter_map(Value::as_str).map(|platform| {
                        img(format!("brands/{platform}.svg"))
                            .id(SharedString::from(platform.to_owned()))
                            .size_4()
                            .flex_shrink_0()
                    }))
                    .into_any_element();
            }
            let text = value
                .as_str()
                .or_else(|| value["text"].as_str())
                .unwrap_or_default()
                .to_owned();
            // A cell that no longer fits ends in an ellipsis instead of running under its neighbour.
            let words = |text: String| {
                let tip = text.clone();
                div()
                    .id(SharedString::from(format!("cell-txt-{row}-{column}")))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(text)
                    .when(!tip.is_empty(), |el| el.tooltip(super::tip::tip(tip, on_page)))
            };
            let mut cell = div().flex().items_center().gap_2().min_w_0().overflow_hidden();
            if let Some(health) = value["health"].as_str() {
                let (icon, color) = super::health::appearance(health, cx);
                return cell
                    .text_color(color)
                    .child(Icon::empty().path(format!("icons/{icon}.svg")).small())
                    .child(words(text))
                    .into_any_element();
            }
            if value.is_object() || record["enabled"] == false {
                cell = cell.text_color(cx.theme().muted_foreground);
            }
            if !text.is_empty() || value["brand"].is_string() {
                if let Some(brand) = value["brand"].as_str() {
                    cell = cell.child(super::body::brand_logo("brand", brand, px(16.), cx));
                } else if let Some(icon) = value["icon"].as_str() {
                    cell = cell.child(Icon::empty().path(format!("icons/{icon}.svg")).small());
                } else if column == 1 && record["enabled"] == false {
                    cell = cell.child(Icon::empty().path("icons/power-off.svg").small());
                }
            }
            cell.child(words(text)).into_any_element()
        })();
        div().size_full().flex().items_center().child(content)
    }
    fn cell_label(&self, row: usize, column: usize, _: &App) -> Option<SharedString> {
        let cell = &self.model["rows"][self.item(row)?]["cells"][self.source_column(column)];
        cell.as_str()
            .or_else(|| cell["text"].as_str())
            .map(|text| text.to_owned().into())
    }
    fn render_tr(&mut self, row: usize, window: &mut Window, cx: &mut Context<TableState<Self>>) -> Stateful<Div> {
        let menu = (self.key_row == Some(row)).then(|| self.key_menu.element()).flatten();
        let base = div().id(("row", row)).relative().children(menu);
        let Some(Entry::Group(i, matches)) = self.entry(row) else {
            return base;
        };
        let group = &self.model["grouping"]["groups"][i];
        let ops = self.ops.clone();
        let id = ops.groups[i].clone();
        let closed = !ops.filtered && ops.collapsed.contains(&id);
        let total = group["total"].as_u64().unwrap_or_default();
        let on = group["on"].as_u64();
        let name = group["label"].as_str().unwrap_or_default();
        let count = if ops.filtered {
            trf(
                "lists.match_count",
                &[("matches", &matches.to_string()), ("total", &total.to_string())],
            )
        } else if let Some(on) = on {
            trf(
                "lists.enabled_count",
                &[("on", &on.to_string()), ("total", &total.to_string())],
            )
        } else {
            total.to_string()
        };
        let state = match on {
            None => "lists.group_state",
            Some(0) => "lists.group_state_off",
            Some(n) if n == total => "lists.group_state_on",
            _ => "lists.group_state_mixed",
        };
        let label = trf(
            state,
            &[
                ("name", name),
                ("count", &total.to_string()),
                ("on", &on.unwrap_or_default().to_string()),
            ],
        );
        let mut band = div()
            .id(("group", row))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .bg(crate::theme::row_surface(cx))
            .border_b_1()
            .border_color(crate::theme::row_border(cx))
            .child(
                div()
                    .id(("fold", row))
                    .aria_label(label.clone())
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(!ops.filtered, |b| {
                        let (ops, id) = (ops.clone(), id.clone());
                        b.cursor_pointer().on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            ops.fold(&id)
                        })
                    })
                    .child(
                        Icon::empty()
                            .path(if closed {
                                "icons/chevron-right.svg"
                            } else {
                                "icons/chevron-down.svg"
                            })
                            .size_3(),
                    )
                    // A group's own picture replaces the folder (as in the Actions tree).
                    .child(match group["image"].as_str() {
                        Some(file) => img(std::path::PathBuf::from(file))
                            .size_4()
                            .rounded_sm()
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element(),
                        None => Icon::empty()
                            .path(format!("icons/{}.svg", group["icon"].as_str().unwrap_or("folder")))
                            .size_4()
                            .into_any_element(),
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(name.to_owned()),
                    )
                    .child(super::list::pill(("group-count", row), None, Some(count), cx))
                    .when_some(group["pill"].as_str(), |b, text| {
                        b.child(super::list::pill(("group-pill", row), None, Some(text.to_owned()), cx))
                    })
                    .when_some(group["badge"]["tip"].as_str(), |b, tip| {
                        b.child(
                            super::list::pill(("group-link", row), Some("link"), None, cx)
                                .tooltip(super::tip::tip(tip.to_owned(), super::tip::on_page(window, cx))),
                        )
                    }),
            );
        for spec in group["buttons"].as_array().into_iter().flatten() {
            let action = spec["id"].as_str().unwrap_or_default();
            let tip = spec["label"].as_str().unwrap_or_default().to_owned();
            let (ops, id) = (ops.clone(), id.clone());
            let disabled = spec["enabled"] == false || ops.filtered && action != "add";
            let action = action.to_owned();
            if action == "add" {
                band = band.child(
                    Button::new(("group-add", row))
                        .ghost()
                        .small()
                        .icon(Icon::empty().path("icons/plus.svg"))
                        .tooltip(tip.clone())
                        .accessibility_label(tip)
                        .disabled(disabled)
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            ops.group(&id, "add")
                        }),
                );
            } else if action == if on == Some(total) { "disableAll" } else { "enableAll" } {
                if on == Some(total) || on == Some(0) {
                    band = band.child(
                        Switch::new(("group-switch", row))
                            .small()
                            .checked(on == Some(total))
                            .disabled(disabled)
                            .when(ops.filtered, |switch| switch.tooltip(tr("lists.group_filtered")))
                            .accessibility_label(label.clone())
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                ops.group(&id, &action)
                            }),
                    );
                } else {
                    band = band.child(
                        Button::new(("group-enable", row))
                            .small()
                            .label(tip)
                            .disabled(disabled)
                            .when(ops.filtered, |button| button.tooltip(tr("lists.group_filtered")))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                ops.group(&id, &action)
                            }),
                    );
                }
            }
        }
        let group = group.clone();
        base.child(
            band.child(
                Button::new(("group-more", row))
                    .small()
                    .ghost()
                    .icon(Icon::empty().path("icons/ellipsis.svg"))
                    .accessibility_label(tr("lists.groups_menu"))
                    .keeps_presses()
                    .dropdown_menu(move |menu, _, _| ops.menu(&group, menu)),
            ),
        )
    }
    fn context_menu(
        &mut self,
        row: usize,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        self.menu(row, menu, window, cx)
    }
    fn render_empty(&mut self, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let handler = self.action.clone();
        let model = self.model.clone();
        div()
            .id("empty-rows")
            .test_support()
            .aria_label(self.model["empty"].as_str().unwrap_or_default().to_owned())
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            // A long message wraps inside the table instead of running past both its sides.
            .child(
                div()
                    .min_w_0()
                    .max_w_full()
                    .px_4()
                    .text_center()
                    .child(self.model["empty"].as_str().unwrap_or_default().to_owned()),
            )
            .context_menu(move |menu, _, _| {
                Action::actions(&model).into_iter().fold(menu, |menu, action| {
                    let handler = handler.clone();
                    menu.item(
                        PopupMenuItem::new(action.row_label(&model, None))
                            .icon(action.row_icon(&model, None))
                            .disabled(!action.enabled(&model, None))
                            .on_click(move |_, window, cx| handler(action, usize::MAX, window, cx)),
                    )
                })
            })
    }
}

/// Keep identifying columns and remove the least important until the remaining ones are readable.
fn visible_columns(mins: &[f32], priorities: &[u64], hidden: &[bool], fit: f32) -> Vec<usize> {
    let mut visible: Vec<_> = (0..mins.len())
        .filter(|&index| !hidden.get(index).copied().unwrap_or(false))
        .collect();
    if fit <= 0. {
        return visible;
    }
    while visible.len() > 1 && visible.iter().map(|&index| mins[index]).sum::<f32>() > fit {
        let candidate = visible
            .iter()
            .enumerate()
            .filter(|(_, index)| priorities[**index] > 0)
            .max_by_key(|(_, index)| priorities[**index])
            .map(|(position, _)| position);
        let Some(position) = candidate else { break };
        visible.remove(position);
    }
    visible
}

/// The narrowest a column shrinks to.
const MIN_WIDTH: f32 = 48.;

/// Narrows `widths` to `fit` (each keeps a readable minimum), or widens the last one to fill it.
/// `fit` 0 means unknown: nothing changes.
#[cfg(test)]
pub fn fit_widths(widths: &mut [f32], fit: f32) {
    fit_widths_above(widths, &vec![MIN_WIDTH; widths.len()], fit);
}

/// [`fit_widths`], each column no narrower than its own minimum.
pub fn fit_widths_above(widths: &mut [f32], mins: &[f32], fit: f32) {
    let min = |index: usize| mins.get(index).copied().unwrap_or(MIN_WIDTH);
    for (index, width) in widths.iter_mut().enumerate() {
        *width = width.max(min(index));
    }
    let total: f32 = widths.iter().sum();
    if fit <= 0. || widths.is_empty() || total <= 0. {
        return;
    }
    if total <= fit {
        if let Some(last) = widths.last_mut() {
            *last += fit - total;
        }
        return;
    }
    // Shrink what is above the minimum in proportion until the sum fits (or all sit at the minimum).
    for _ in 0..4 {
        let total: f32 = widths.iter().sum();
        if total <= fit + 0.5 {
            break;
        }
        let spare: f32 = widths
            .iter()
            .enumerate()
            .map(|(i, width)| (width - min(i)).max(0.))
            .sum();
        if spare <= 0. {
            break;
        }
        let cut = ((total - fit) / spare).min(1.);
        for (index, width) in widths.iter_mut().enumerate() {
            *width -= (*width - min(index)).max(0.) * cut;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fit_widths, Action};
    use serde_json::json;

    #[test]
    fn column_moves_keep_hidden_slots_and_pinned_switch() {
        let mut rows = super::Rows::new(
            json!({"tableId":"commands.command","columns":[{"key":"enabled","role":"switch"},{"key":"a"},{"key":"b","hidden":true},{"key":"c"},{"key":"d"}],"rows":[{"cells":[true,"a","b","c","d"]}]}),
            std::rc::Rc::new(|_, _, _, _| {}),
            std::rc::Rc::new(|_, _, _, _| {}),
        );
        rows.reorder(1, 3);
        assert_eq!(rows.visible, [0, 3, 4, 1]);
        assert_eq!(rows.order, [0, 3, 2, 4, 1]);
        assert_eq!(rows.fitted[0], 52.);
        rows.reorder(0, 3);
        rows.reorder(2, 0);
        assert_eq!(rows.order, [0, 3, 2, 4, 1]);
        rows.reorder(3, 1);
        assert_eq!(rows.order, [0, 1, 2, 3, 4]);
    }
    #[test]
    fn filtered_groups_temporarily_expand_and_keep_item_identity() {
        let mut rows = super::Rows::new(
            json!({"layout":{"mode":"grouped","collapsed":["a"]},"grouping":{"groups":[{"id":"a"},{"id":"b"}]},"rows":[{"id":"b1","groupId":"b"},{"id":"a1","groupId":"a"}]}),
            std::rc::Rc::new(|_, _, _, _| {}),
            std::rc::Rc::new(|_, _, _, _| {}),
        );
        rows.project("", false);
        assert_eq!(rows.count(), 3);
        assert_eq!(rows.id(0), None);
        assert_eq!(rows.id(2), Some("b1"));
        rows.project("", true);
        assert_eq!(rows.id(1), Some("a1"));
        assert_eq!(rows.position(0), Some(3));
        rows.project("", false);
        assert_eq!(rows.position(1), None);
    }
    fn ids(model: &serde_json::Value) -> Vec<String> {
        Action::actions(model)
            .into_iter()
            .map(|action| action.id(model))
            .collect()
    }

    #[test]
    fn a_model_lists_its_buttons_and_the_defaults_fill_in() {
        assert_eq!(ids(&json!({})), ["add", "edit", "toggle", "delete"]);
        let model = json!({"actions": ["edit", "no-such", {"id": "test", "label": "Test", "icon": "play"}, 7]});
        assert_eq!(ids(&model), ["edit", "test"]);
        assert!(matches!(Action::actions(&model)[1], Action::Custom(2)));
        assert_eq!(Action::Custom(2).label(&model), "Test");
        // A switch column adds On/Off; connections add Connect, and all of them for two rows or more.
        let model = json!({"actions": ["add"], "switchToggle": true, "connection": {}, "rows": [{}, {}]});
        assert_eq!(
            ids(&model),
            ["add", "toggle", "connect", "connect-all", "disconnect-all"]
        );
        let one = json!({"actions": [], "connection": {}, "rows": [{}]});
        assert_eq!(ids(&one), ["connect"]);
    }

    #[test]
    fn row_buttons_follow_the_cores_can_flags() {
        let model = json!({
            "actions": ["edit", "delete", {"id": "test", "needs": "row"}, {"id": "off", "enabled": false}],
            "rows": [{"can": {"delete": false}}, {"can": {"test": false}}]
        });
        assert!(Action::Edit.enabled(&model, Some(0)));
        assert!(!Action::Delete.enabled(&model, Some(0)));
        assert!(Action::Delete.enabled(&model, Some(1)));
        assert!(!Action::Edit.enabled(&model, None), "a row action needs a row");
        assert!(
            !Action::Edit.enabled(&model, Some(usize::MAX)),
            "a row past the end is none"
        );
        assert!(Action::Add.enabled(&model, None));
        assert!(Action::Custom(2).enabled(&model, Some(0)));
        assert!(!Action::Custom(2).enabled(&model, Some(1)));
        assert!(!Action::Custom(2).enabled(&model, None));
        assert!(!Action::Custom(3).enabled(&model, Some(0)));
    }

    #[test]
    fn connect_says_what_it_will_do() {
        let model = json!({"connection": {"canConnect": true}, "rows": [{"connected": true}, {"connected": false}]});
        assert_eq!(Action::Connect.row_label(&model, Some(0)), "btn.disconnect");
        assert_eq!(Action::Connect.row_label(&model, Some(1)), "btn.connect");
        assert_eq!(Action::Connect.row_label(&model, None), "btn.connect_all");
        let all_up = json!({"connection": {"canConnect": false}, "rows": [{}, {}]});
        assert_eq!(Action::Connect.row_label(&all_up, None), "btn.disconnect_all");
        let empty = json!({"connection": {}, "rows": []});
        assert_eq!(Action::Connect.row_label(&empty, None), "btn.connect");
        assert!(!Action::Connect.enabled(&empty, None));
        assert!(Action::Connect.enabled(&model, None));
    }

    #[test]
    fn narrow_tables_drop_secondary_columns_without_hiding_identity() {
        let minimums = [48., 120., 120., 96., 99., 96., 96.];
        let priorities = [0, 0, 0, 4, 5, 6, 7];
        let hidden = [false; 7];
        assert_eq!(
            super::visible_columns(&minimums, &priorities, &hidden, 400.),
            vec![0, 1, 2, 3]
        );
        assert_eq!(
            super::visible_columns(&minimums, &priorities, &hidden, 900.),
            (0..7).collect::<Vec<_>>()
        );
        assert_eq!(
            super::visible_columns(&minimums, &priorities, &hidden, 0.),
            (0..7).collect::<Vec<_>>()
        );
    }

    #[test]
    fn hidden_columns_stay_out_of_visible_tables() {
        let minimums = [120., 280., 80.];
        let priorities = [0, 2, 3];
        let hidden = [false, true, false];
        assert_eq!(
            super::visible_columns(&minimums, &priorities, &hidden, 900.),
            vec![0, 2]
        );
        assert_eq!(super::visible_columns(&minimums, &priorities, &hidden, 0.), vec![0, 2]);
    }

    #[test]
    fn a_column_of_logos_keeps_room_for_all_of_them() {
        // Commands at 540 px: Sources once shrank until Kick's logo was a green bar and TikTok's gone.
        let mut widths = [72., 200., 160., 120., 130., 100., 140.];
        let mut mins = [48.; 7];
        mins[4] = 4. * 16. + 3. * 8. + 24.;
        super::fit_widths_above(&mut widths, &mins, 420.);
        assert!(widths[4] >= mins[4] - 0.01, "{widths:?}");
        assert!(widths.iter().all(|width| *width >= 48. - 0.01));
    }

    #[test]
    fn columns_shrink_to_a_narrow_table_and_the_last_fills_a_wide_one() {
        let mut widths = [72., 200., 320., 140.];
        fit_widths(&mut widths, 400.);
        assert!((widths.iter().sum::<f32>() - 400.).abs() < 1., "{widths:?}");
        assert!(widths.iter().all(|width| *width >= 48. - 0.01));
        let mut widths = [72., 200.];
        fit_widths(&mut widths, 600.);
        assert_eq!(widths, [72., 528.]);
        let mut widths = [72., 200.];
        fit_widths(&mut widths, 0.);
        assert_eq!(widths, [72., 200.]);
        let mut widths = [100., 100., 100.];
        fit_widths(&mut widths, 90.);
        assert!(
            widths.iter().all(|width| (*width - 48.).abs() < 0.01),
            "minimum holds: {widths:?}"
        );
    }

    #[cfg(feature = "test-support")]
    mod ui {
        use super::super::{Action, KeyMenu};
        use crate::controls::list::List;
        use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
        use gpui_kit::{
            div, px, size, AppContext, Bounds, Entity, IntoElement, Keystroke, ParentElement, Render, Styled,
            TestAppContext, Window, WindowBounds, WindowOptions,
        };
        use serde_json::json;

        struct Host(Entity<List>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
                div().w(px(700.)).h(px(500.)).child(self.0.clone())
            }
        }

        #[test]
        fn only_the_menu_key_and_shift_f10_open_a_rows_menu() {
            let wanted = |key: &'static str| KeyMenu::wanted(&Keystroke::parse(key).expect("keystroke"));
            assert!(wanted("menu") && wanted("shift-f10") && wanted("shift-menu"));
            assert!(!wanted("f10") && !wanted("ctrl-shift-f10") && !wanted("alt-menu") && !wanted("enter"));
        }

        #[gpui_kit::test]
        fn the_keyboard_opens_the_selected_rows_menu(cx: &mut TestAppContext) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let model = json!({
                "kind": "command",
                "title": "Command",
                "actions": ["edit", {"id": "test", "label": "Try it", "needs": "row"}, "delete"],
                "columns": [{"key": "name", "label": "Name", "width": 200}],
                "rows": [
                    {"id": "cmd-1", "cells": ["Shoutout"]},
                    {"id": "cmd-2", "cells": ["Lurk"]}
                ]
            });
            let labels: Vec<String> = Action::actions(&model)
                .into_iter()
                .map(|action| action.row_label(&model, Some(1)))
                .collect();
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
                    move |window, cx| {
                        let list = cx.new(|cx| List::new(model, "test:list".into(), window, cx));
                        cx.new(|_| Host(list))
                    },
                )
                .expect("open test window");
                window.downcast::<gpui_kit::base::Root>().expect("root window")
            });
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let row = window.find_by_label("Lurk").bounds();
                window.pointer_down(row.center(), gpui_kit::MouseButton::Left, cx);
                window.pointer_up(row.center(), gpui_kit::MouseButton::Left, cx);
            })
            .unwrap();
            cx.run_until_parked();
            for key in ["shift-f10", "menu"] {
                cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    assert!(window.try_find("popup-menu").is_none(), "no menu before {key}");
                    window.key_down(key, false, cx);
                    window.key_up(key, cx);
                })
                .unwrap();
                cx.run_until_parked();
                cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    let menu = window.find("popup-menu").bounds();
                    for label in &labels {
                        assert!(
                            window
                                .find_all_by_label(label)
                                .iter()
                                .any(|item| menu.contains(&item.bounds().center())),
                            "{label} is in the menu {key} opened"
                        );
                    }
                    // It hangs under the selected row, not the first one.
                    let row = window.find_by_label("Lurk").bounds();
                    assert!(menu.top() >= row.top(), "{menu:?} under {row:?}");
                    window.key_down("escape", false, cx);
                    window.key_up("escape", cx);
                })
                .unwrap();
                cx.run_until_parked();
            }
        }
    }
}
