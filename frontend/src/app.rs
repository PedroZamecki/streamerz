//! Page composition. Reusable controls render models supplied by the core.
use crate::sidebar::Sidebar;
use crate::{
    controls::{
        actions::{ActionsPage, Opened},
        assistant::{AiDrawer, AiLauncher},
        chat::{ChatView, Go},
        list::{List, ViewChange},
        log::{Filter, LogView},
        overlay::{OverlayEvent, OverlayPage},
        overlay_generator::{OverlayGeneratorEvent, OverlayGeneratorPage},
        prompt::Prompt,
        sections::{Navigate, Sections},
    },
    i18n::{tr, trf},
    send, theme, CoreRedo, CoreSave, CoreUndo,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    scroll::ScrollableElement,
    ActiveTheme, Icon, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};
use std::{cell::Cell, collections::HashMap, rc::Rc};

fn workspace(page: &str) -> (&str, Value) {
    match page {
        "Donations" => ("Integrations", json!({"tab":"donations","query":""})),
        "Accounts" => (page, json!({"tab":"twitch"})),
        "Integrations" => (page, json!({"tab":"all","query":""})),
        "Quick Configure" => (page, json!({"tab":"guided"})),
        _ => (page, json!({})),
    }
}

pub struct Frontend {
    pub navigation: Value,
    /// "Streamerz vX": the app name and its version, for the sidebar footer.
    version: String,
    status: Value,
    pub(crate) folded: bool,
    status_error: Option<crate::error::StreamerzError>,
    pub selected: String,
    history: History,
    pub data: Value,
    lists: Vec<Entity<List>>,
    list_subscriptions: HashMap<String, [Subscription; 2]>,
    /// The page's view state sent with every read: the shown tab and each table's sort and filter.
    view: Value,
    workspace_views: HashMap<String, Value>,
    reading_workspace: Option<Value>,
    query_subscription: Option<Subscription>,
    log: Option<Entity<LogView>>,
    chat: Option<Entity<ChatView>>,
    chat_subscription: Option<Subscription>,
    actions: Option<Entity<ActionsPage>>,
    actions_subscription: Option<Subscription>,
    log_filter: Filter,
    log_subscription: Option<Subscription>,
    sections: Option<Entity<Sections>>,
    sections_subscription: Option<Subscription>,
    /// An overlay opened from the Overlays list, drawn in place of the list.
    overlay: Option<Entity<OverlayPage>>,
    overlay_subscription: Option<Subscription>,
    /// The three-step local overlay generator opened inside the Overlays page.
    overlay_generator: Option<Entity<OverlayGeneratorPage>>,
    overlay_generator_subscription: Option<Subscription>,
    active_errors: Vec<crate::error::ActiveError>,
    recovered_crash: Option<Value>,
    prompt: Option<Entity<Prompt>>,
    prompt_id: Option<u64>,
    generation: u64,
    /// The page shown is the one before `selected`, kept on screen until the next one's answer.
    leaving: bool,
    read_pending: bool,
    read_again: bool,
    /// When the page was last read for a change the core told of, and whether a read waits for its turn.
    changed_read: Option<std::time::Instant>,
    changed_waiting: bool,
    /// The same for the connection summary.
    status_read: Option<std::time::Instant>,
    status_waiting: bool,
    /// The window state last sent to the core.
    last_window: Option<Value>,
    window_save_task: Option<Task<()>>,
    /// The navigation, drawn again only when it changes (not on every frame of the page).
    sidebar: Option<Entity<Sidebar>>,
    /// The bottom status bar, drawn again only when status or window size changes.
    status_bar: Option<Entity<StatusBar>>,
    /// The last status update only touched the bottom bar: keep the active page cached for that frame.
    status_tick: bool,
    /// Last measured content room: a resize invalidates cached pages.
    last_room: Size<Pixels>,
    /// Only allocated while enabled. The launcher owns the chat while it is open.
    assistant: Option<Entity<AiLauncher>>,
    /// The embedded assistant workspace shown on AI & MCP -> Assistant while enabled.
    assistant_workspace: Option<Entity<AiDrawer>>,
    /// The row to pick once its table is read.
    find_row: Option<String>,
    /// The command dialog, only while open.
    palette: Option<WeakEntity<crate::controls::command_palette::CommandPalette>>,
    /// Root focus handle so window-wide shortcuts (Ctrl+K, Ctrl+Shift+A, Ctrl+S) fire on every page.
    focus: Option<FocusHandle>,
    /// The window itself has something new to show, not only a view in it (see `page_body`).
    news: bool,
    news_subscription: Option<Subscription>,
    /// A page as tall as its content tells of its own news too: its height may change with it.
    sections_news: Option<Subscription>,
    page_height: PageHeight,
}

/// A page's own view, filling the body. While the assistant writes over it, `kept` shows it as last drawn:
/// GPUI draws it again by itself when it or anything in it changes.
fn page_body<T: Render>(view: &Entity<T>, kept: bool) -> AnyElement {
    if kept {
        view.clone()
            .cached(StyleRefinement::default().size_full())
            .into_any_element()
    } else {
        view.clone().into_any_element()
    }
}

/// How tall a page was, and the room (the page's width, the window's height) it had then.
type PageHeight = Rc<Cell<Option<(Size<Pixels>, Pixels)>>>;

/// The same for a page as tall as what it shows: kept, it takes the height it last had in the same room.
fn tall_page<T: Render>(view: &Entity<T>, kept: bool, room: Size<Pixels>, height: &PageHeight) -> Div {
    let page = div().relative().w_full();
    if let Some((_, height)) = height.get().filter(|(had, _)| kept && *had == room) {
        return page.h(height).child(page_body(view, true));
    }
    let measured = height.clone();
    page.child(
        canvas(
            move |bounds, _, _| measured.set(Some((room, bounds.size.height))),
            |_, _, _, _| (),
        )
        .absolute()
        .size_full(),
    )
    .child(view.clone())
}

/// Reads for changes the core tells of come at most this often (see `page_changed` and `status_changed`).
const CHANGED_EVERY: std::time::Duration = std::time::Duration::from_millis(250);

/// How long a read for a change waits: none if the last one was long enough ago.
fn changed_wait(last: Option<std::time::Instant>, now: std::time::Instant) -> Option<std::time::Duration> {
    let since = now.saturating_duration_since(last?);
    (since < CHANGED_EVERY).then(|| CHANGED_EVERY - since)
}

impl Frontend {
    #[cfg(feature = "test-support")]
    pub fn camera_on(&self, cx: &App) -> bool {
        self.sections.as_ref().is_some_and(|s| s.read(cx).camera_on())
    }
    #[cfg(feature = "test-support")]
    pub fn page_ready(&self) -> bool {
        !self.read_pending
            && self.data["domain"].as_str() == Some(self.selected.to_lowercase().replace(' ', "_").as_str())
    }
    #[cfg(feature = "test-support")]
    pub fn inspect_form(&self, kind: &str) -> bool {
        if self.sections.is_none() {
            return false;
        }
        send(
            json!({"request": "StreamerzEntityForm", "kind": kind, "id": format!("sections:{}:form", self.generation)}),
        );
        true
    }
    pub fn new(
        navigation: Value,
        version: String,
        tab: String,
        recovered_crash: Option<Value>,
        active_errors: Vec<crate::error::ActiveError>,
    ) -> Self {
        let selected = if tab.is_empty() { "Chat".to_string() } else { tab };
        let (page, view) = workspace(&selected);
        let selected = page.to_owned();
        Self {
            navigation,
            version,
            status: Value::Null,
            folded: false,
            status_error: None,
            selected: selected.clone(),
            history: History::new(selected),
            data: Value::Null,
            lists: Vec::new(),
            list_subscriptions: HashMap::new(),
            view,
            workspace_views: HashMap::new(),
            reading_workspace: None,
            query_subscription: None,
            log: None,
            log_filter: Filter {
                level: 1,
                ..Default::default()
            },
            log_subscription: None,
            chat: None,
            chat_subscription: None,
            actions: None,
            actions_subscription: None,
            sections: None,
            sections_subscription: None,
            overlay: None,
            overlay_subscription: None,
            overlay_generator: None,
            overlay_generator_subscription: None,
            active_errors,
            recovered_crash,
            prompt: None,
            prompt_id: None,
            generation: 0,
            leaving: false,
            read_pending: false,
            read_again: false,
            changed_read: None,
            changed_waiting: false,
            status_read: None,
            status_waiting: false,
            last_window: None,
            window_save_task: None,
            sidebar: None,
            status_bar: None,
            status_tick: false,
            last_room: Default::default(),
            assistant: None,
            assistant_workspace: None,
            find_row: None,
            palette: None,
            focus: None,
            news: true,
            news_subscription: None,
            sections_news: None,
            page_height: Default::default(),
        }
    }
    pub fn set_assistant(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.assistant.is_some() {
            return;
        }
        self.assistant = on.then(|| cx.new(|_| AiLauncher::default()));
        if !on {
            self.assistant_workspace = None;
        }
        cx.notify();
    }

    /// Whether this window is the one in use: the assistant tells of its news outside it only when not.
    pub fn in_use(&self, window: &Window) {
        send(
            json!({"request": "StreamerzCoreAction", "domain": "ai_assistant", "action": "in_use",
            "value": {"on": window.is_window_active()}, "id": "in_use"}),
        );
    }

    pub fn assistant_status(&self, status: &Value, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.assistant {
            launcher.update(cx, |launcher, cx| launcher.set_status(status, cx));
        }
    }

    fn drawer(&self, cx: &App) -> Option<Entity<AiDrawer>> {
        self.assistant.as_ref()?.read(cx).drawer.clone()
    }

    /// The page the assistant talks about: its domain and the view the window reads it with.
    fn origin(&self) -> Value {
        json!({"domain": self.selected.to_lowercase().replace(' ', "_"), "view": self.view, "generation": self.generation})
    }
    fn close_assistant(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.assistant {
            launcher.update(cx, |launcher, cx| {
                launcher.close();
                cx.notify();
            });
        }
        if let Some(focus) = &self.focus {
            focus.focus(window, cx);
        }
    }

    fn toggle_assistant(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ws) = &self.assistant_workspace {
            ws.update(cx, |drawer, cx| drawer.focus(window, cx));
            return;
        }
        if self.assistant.is_none() {
            // Off: the core asks whether to turn it on, on this page.
            send(
                json!({"request": "StreamerzCoreAction", "domain": "ai_assistant", "action": "offer", "id": "assistant:offer"}),
            );
            return;
        }
        if self.drawer(cx).is_some() {
            self.close_assistant(window, cx);
        } else {
            self.open_assistant(window, cx);
        }
    }

    fn open_assistant(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<AiDrawer>> {
        if let Some(ws) = &self.assistant_workspace {
            ws.update(cx, |drawer, cx| drawer.focus(window, cx));
            return Some(ws.clone());
        }
        let launcher = self.assistant.as_ref()?;
        if let Some(drawer) = self.drawer(cx) {
            drawer.update(cx, |drawer, cx| drawer.focus(window, cx));
            return Some(drawer);
        }
        let drawer = cx.new(|cx| AiDrawer::new(self.origin(), window, cx));
        launcher.update(cx, |launcher, cx| {
            launcher.drawer = Some(drawer.clone());
            cx.notify();
        });
        Some(drawer)
    }

    /// The assistant's chat moved on: an open drawer or embedded workspace reads it again.
    pub fn assistant_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(drawer) = self.drawer(cx) {
            drawer.update(cx, |drawer, _| drawer.read());
        }
        if let Some(ws) = &self.assistant_workspace {
            ws.update(cx, |ws, _| ws.read());
        }
    }
    /// Ctrl+K: the command dialog.
    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.as_ref().is_some_and(|palette| palette.upgrade().is_some()) || window.has_active_dialog(cx) {
            return;
        }
        let owner = cx.entity().downgrade();
        let palette = crate::controls::command_palette::open(window, cx, move |event, window, cx| {
            let _ = owner.update(cx, |this, cx| this.follow_palette(event, window, cx));
        });
        self.palette = Some(palette.downgrade());
    }
    fn follow_palette(
        &mut self,
        event: &crate::controls::command_palette::PaletteEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::controls::command_palette::PaletteEvent;
        match event {
            PaletteEvent::Navigate { domain, item } => {
                if let Some(page) = self.page_of(domain) {
                    self.navigate_to(&page, true, window, cx);
                    if let Some(item) = item {
                        self.view["tab"] = item.as_str().into();
                        self.request_read();
                    }
                }
            }
            PaletteEvent::Ask(query) => {
                if let Some(drawer) = self.open_assistant(window, cx) {
                    drawer.update(cx, |drawer, cx| drawer.draft(query, window, cx));
                }
            }
        }
    }
    /// The page of a domain, when this window has it.
    fn page_of(&self, domain: &str) -> Option<String> {
        self.navigation
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|section| section["pages"].as_array().into_iter().flatten())
            .filter_map(|page| page["id"].as_str())
            .find(|id| id.to_lowercase().replace(' ', "_") == *domain)
            .map(str::to_owned)
    }

    /// Opens a page where the chat points: the chat stays open beside it.
    fn open_place(&mut self, place: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let domain = place["domain"].as_str().unwrap_or_default();
        let page = place["page"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| self.page_of(domain));
        let Some(page) = page else { return };
        let whole = self.assistant_workspace.is_some();
        self.navigate_to(&page, true, window, cx);
        if let Some(view) = place["view"].as_object() {
            self.close_overlay();
            for (key, value) in view {
                self.view[key] = value.clone();
            }
        }
        self.find_row = place["row"].as_str().map(str::to_owned);
        self.request_read();
        if whole {
            // The chat was the page: it goes on in its own window over the new one.
            self.assistant_workspace = None;
            self.open_assistant(window, cx);
        }
        cx.notify();
    }

    /// Something the page shows may have changed (the core said so): read now, but under a stream of
    /// changes (a flood of chat moving counters and lists) at most every `CHANGED_EVERY`, the last change
    /// always read.
    pub fn page_changed(&mut self, cx: &mut Context<Self>) {
        let now = std::time::Instant::now();
        match changed_wait(self.changed_read, now) {
            None => {
                self.changed_read = Some(now);
                self.request_read();
            }
            Some(_) if self.changed_waiting => {}
            Some(wait) => {
                self.changed_waiting = true;
                let generation = self.generation;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |this, _| {
                        // Another page was chosen meanwhile: it was read when it opened, and waits on its
                        // own changes.
                        if this.generation == generation {
                            this.changed_waiting = false;
                            this.changed_read = Some(std::time::Instant::now());
                            this.request_read();
                        }
                    });
                })
                .detach();
            }
        }
    }
    pub fn request_read(&mut self) {
        if self.read_pending {
            self.read_again = true;
            return;
        }
        self.read_pending = true;
        self.reading_workspace = matches!(self.selected.as_str(), "Accounts" | "Integrations" | "Quick Configure")
            .then(|| self.view.clone());
        let mut request = self.read_for(&self.selected, format!("page:{}", self.generation), self.view.clone());
        // What is already on screen isn't sent again. The chat has its own way.
        match self.selected.as_str() {
            "Chat" => {}
            "Log" if self.leaving => {}
            "Log" => {
                (request["look"], request["after"]) =
                    (self.data["log"]["look"].clone(), self.data["log"]["next"].clone())
            }
            _ => request["print"] = self.held_print().into(),
        }
        send(request);
    }
    /// The number the page on screen came with, 0 when it is not the one wanted, or when a row is still to be
    /// picked in it: "the same" would bring no rows to find it in.
    fn held_print(&self) -> u64 {
        let shown = self.data["domain"].as_str() == Some(self.selected.to_lowercase().replace(' ', "_").as_str());
        self.data["print"]
            .as_u64()
            .filter(|_| shown && !self.leaving && self.find_row.is_none())
            .unwrap_or(0)
    }
    /// The request that reads `page` (its model when the core has one).
    /// The page is read as a view model (the rest are plain reads, with nothing started on open).
    fn modelled(&self, page: &str) -> bool {
        self.navigation
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|section| section["pages"].as_array().into_iter().flatten())
            .any(|item| item["id"] == page && item["view"] == true)
    }
    fn read_for(&self, page: &str, id: String, view: Value) -> Value {
        let request = if self.modelled(page) {
            "StreamerzCoreView"
        } else {
            "StreamerzCoreRead"
        };
        json!({"request": request, "domain": page.to_lowercase().replace(' ', "_"), "id": id,
            "level": self.log_filter.level, "search": self.log_filter.search,
            "view": if page == "Log" { self.log_filter.view.clone() } else { view }})
    }
    /// Remembers a table's sort or hidden filter options, or the shown tab, for the next read.
    fn change_view(&mut self, change: &ViewChange) {
        match change {
            ViewChange::Sort { kind, column, desc } => {
                self.view[kind]["sort"] = json!({"column": column, "desc": desc});
            }
            ViewChange::Hidden { kind, hidden } => self.view[kind]["hidden"] = json!(hidden),
            ViewChange::Tab(kind) => self.view["tab"] = kind.as_str().into(),
            ViewChange::Open { key, id } => {
                // Each overlay comes back on the tab the core remembers for it.
                if let Some(view) = self.view.as_object_mut() {
                    view.remove("overlayTab");
                    view.remove("fileId");
                    if key == "overlay" {
                        view.remove("overlay_generator");
                    } else if key == "overlay_generator" {
                        view.remove("overlay");
                    }
                }
                self.view[key] = id.as_str().into();
            }
        }
    }
    /// Whether the page's header renders the tab strip (multi-table tabs, section pages, or inline settings).
    fn tabs_in_head(&self, visible: &[Entity<List>], cx: &App) -> bool {
        visible.len() != 1
            || self.sections.is_some()
            || visible.first().is_some_and(|list| list.read(cx).is_inline_settings())
    }
    /// The page's tabs go to the list that shows them as a "Show" combo before its search.
    fn show_tabs(&self, cx: &mut Context<Self>) {
        let page = self.selected.to_lowercase().replace(' ', "_");
        let mut tabs = self.data["tabs"].clone();
        if let Some(kind) = self.view["tab"].as_str() {
            tabs["selected"] = kind.into();
        }
        let visible = self.visible_lists(cx);
        let shown =
            tabs.is_object() && self.data["domain"].as_str() == Some(page.as_str()) && !self.tabs_in_head(&visible, cx);
        for list in &self.lists {
            list.update(cx, |list, cx| list.set_show(shown.then(|| tabs.clone()), cx));
        }
    }
    /// The tables of the page now: with tabs, only the one selected.
    pub(crate) fn visible_lists(&self, cx: &App) -> Vec<Entity<List>> {
        let page = self.selected.to_lowercase().replace(' ', "_");
        let tabs = &self.data["tabs"];
        let shown = (self.data["domain"].as_str() == Some(page.as_str()) && tabs.is_object())
            .then(|| super::controls::tabs::kinds(tabs).0)
            .and_then(|kinds| {
                let wanted = self.view["tab"]
                    .as_str()
                    .or(tabs["selected"].as_str())
                    .map(str::to_owned);
                wanted.filter(|kind| kinds.contains(kind))
            });
        let shown_lists: Vec<Entity<List>> = self
            .lists
            .iter()
            .filter(|list| shown.as_deref().is_none_or(|kind| list.read(cx).tab() == kind))
            .cloned()
            .collect();
        // While a newly picked tab's table is still in flight, keep the previous tab on screen so there
        // is no blank flash between tabs.
        if shown_lists.is_empty() && !self.lists.is_empty() {
            return self.lists.clone();
        }
        shown_lists
    }
    /// Pictures the core downloaded reach an open card, form picture picker or channel finder (no
    /// page read).
    pub fn images_for_forms(&mut self, topics: Option<&Vec<Value>>, cx: &mut Context<Self>) {
        if topics.is_some_and(|topics| topics.iter().any(|topic| topic == "images")) {
            crate::controls::chat::picture_tip_images_arrived(cx);
            if let Some(actions) = self.actions.clone() {
                actions.update(cx, |actions, cx| actions.images_arrived(cx));
            }
            if let Some(overlay) = self.overlay.clone() {
                overlay.update(cx, |overlay, cx| overlay.images_arrived(cx));
            }
            if let Some(sections) = self.sections.clone() {
                sections.update(cx, |sections, cx| sections.images_arrived(cx));
            }
            for list in &self.lists {
                list.update(cx, |list, cx| list.images_arrived(cx));
            }
        }
    }
    /// The chat streams: its view asks the core for what is new, with no full page read. Returns
    /// whether the change was handled.
    pub fn chat_changed(&mut self, topics: Option<&Vec<Value>>, cx: &mut Context<Self>) -> bool {
        let (Some(chat), Some(topics)) = (self.chat.clone(), topics) else {
            return false;
        };
        if self.selected != "Chat" {
            return false;
        }
        for topic in topics {
            match topic.as_str() {
                Some("chat" | "config") => chat.update(cx, |chat, _| chat.refresh()),
                Some("images") => chat.update(cx, |chat, cx| chat.images_arrived(cx)),
                _ => {}
            }
        }
        true
    }
    pub fn request_status(&self) {
        let print = self.status["print"].as_u64().unwrap_or(0);
        send(json!({"request": "StreamerzCoreStatus", "id": "status", "print": print}));
    }
    /// The connection summary may have changed (a log line, an action that ran): asked for now, and at most
    /// every `CHANGED_EVERY` while more come, the last one always.
    pub fn status_changed(&mut self, cx: &mut Context<Self>) {
        let now = std::time::Instant::now();
        let Some(wait) = changed_wait(self.status_read, now) else {
            self.status_read = Some(now);
            return self.request_status();
        };
        if std::mem::replace(&mut self.status_waiting, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, _| {
                this.status_waiting = false;
                this.status_read = Some(std::time::Instant::now());
                this.request_status();
            });
        })
        .detach();
    }
    fn show_connections(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, window, cx| {
            let max_h = crate::controls::dialog::fit_height(180., 140., 480., window);
            let mut list = div()
                .id("connections-list")
                .w_full()
                .max_h(px(max_h))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(theme::SPACE_XS));
            // Read on every frame: the dialog follows the status while it is open.
            let frontend = owner.upgrade();
            let items = frontend
                .as_ref()
                .and_then(|frontend| frontend.read(cx).status["connections"].as_array())
                .map(Vec::as_slice)
                .unwrap_or_default();
            if items.is_empty() {
                list = list.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr("conns.empty_hint")),
                );
            }
            for (index, item) in items.iter().enumerate() {
                let target=item["key"].as_str().unwrap_or_default().to_owned();
                let page = item["page"].as_str().unwrap_or_default().to_owned();
                let owner = owner.clone();
                let key = item["key"].as_str().unwrap_or_default().to_owned();
                // Its state as an icon in its colour, a short word, and the rest on hover.
                let (icon, color) = crate::controls::health::appearance(item["health"].as_str().unwrap_or("off"), cx);
                let tip = item["tip"].as_str().unwrap_or_default().to_owned();
                let action = item["button"].as_str().unwrap_or_default().to_owned();
                let settings = tr("btn.settings");
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::SPACE_SM))
                        .h(px(theme::CONTROL_HEIGHT))
                        .child(
                            crate::controls::body::brand_logo(
                                ("conn-logo", index),
                                item["brand"].as_str().unwrap_or_default(),
                                px(16.),
                                cx,
                            ),
                        )
                        .child({
                            let name = item["name"].as_str().unwrap_or_default().to_owned();
                            let name_tip = name.clone();
                            div()
                                .id(("conn-name", index))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(name)
                                .when(!name_tip.is_empty(), |el| {
                                    el.tooltip(move |window, cx| {
                                        gpui_kit::component::tooltip::Tooltip::new(name_tip.clone()).build(window, cx)
                                    })
                                })
                        })
                        .child({
                            let state = item["state"].as_str().unwrap_or_default().to_owned();
                            div()
                                .id(("conn-state", index))
                                .test_support()
                                .role(Role::Status)
                                .aria_label(state.clone())
                                .flex()
                                .items_center()
                                .gap(px(theme::SPACE_XS))
                                .flex_shrink_0()
                                .text_color(color)
                                .child(Icon::empty().path(format!("icons/{icon}.svg")).size_3p5())
                                .child(state)
                                .when(!tip.is_empty(), |state| {
                                    state.tooltip(move |window, cx| {
                                        gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                                    })
                                })
                        })
                        // A fixed slot, so the buttons line up whether or not a row has this one.
                        .child(div().w(px(theme::CONTROL_HEIGHT)).flex_shrink_0().when(!action.is_empty(), |slot| {
                            let icon = if item["standby"] == true { "refresh-cw" } else { "plug" };
                            slot.child(
                                Button::new(("conn-retry", index))
                                    .small()
                                    .w(px(theme::CONTROL_HEIGHT))
                                    .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                                    .tooltip(action.clone())
                                    .accessibility_label(action.clone())
                                    .on_click(move |_, _, _| {
                                        send(json!({"request": "StreamerzCoreAction", "domain": "connections", "action": "retry", "itemId": key, "id": "retry"}));
                                    }),
                            )
                        }))
                        .child(
                            Button::new(("conn-settings", index))
                                .small()
                                .w(px(theme::CONTROL_HEIGHT))
                                .icon(Icon::empty().path("icons/settings.svg"))
                                .tooltip(settings)
                                .accessibility_label(settings)
                                .on_click(move |_, window, cx| {
                                    let page = page.clone();
                                    let _ = owner.update(cx, |this, cx| {
                                        this.select(&page, window, cx);
                                        if page=="Accounts" && matches!(target.as_str(),"twitch"|"youtube"|"kick"|"tiktok"){
                                            this.view["tab"]=target.clone().into();
                                            this.request_read();
                                        }
                                    });
                                    window.close_dialog(cx);
                                }),
                        ),
                );
            }
            let close = Button::new("conns-close")
                .label(tr("dialogs.close"))
                .on_click(|_, window, cx| crate::controls::dialog::dismiss(window, cx));
            let footer = crate::controls::dialog::footer(None, close, cx);
            crate::controls::dialog::shell(dialog, tr("conns.title"), 460., window, cx)
                .child(crate::controls::dialog::body(list))
                .footer(footer)
        });
    }
    /// The navigation view, told the chosen page and fold (it draws again only when they change).
    fn sidebar(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let owner = cx.entity().downgrade();
        let sidebar = self.sidebar.get_or_insert_with(|| {
            cx.new(|_| Sidebar {
                owner,
                navigation: self.navigation.clone(),
                version: self.version.clone(),
                selected: self.selected.clone(),
                folded: self.folded,
                small: false,
                pressed: None,
                scroll: Default::default(),
                shown: String::new(),
            })
        });
        let small = sidebar_small(f32::from(window.viewport_size().width));
        if sidebar.read(cx).small != small {
            sidebar.update(cx, |sidebar, cx| {
                sidebar.small = small;
                cx.notify();
            });
        }
        // A cached view is laid out from this style alone: it carries the sidebar's width.
        let width = sidebar_width(f32::from(window.viewport_size().width), self.folded);
        sidebar
            .clone()
            .cached(StyleRefinement::default().w(px(width)).flex_shrink_0().h_full())
            .into_any_element()
    }
    /// Copies the latest status/error into the bottom bar view, redrawing only the bar.
    fn sync_status_bar(&self, cx: &mut Context<Self>) {
        if let Some(bar) = &self.status_bar {
            let health = self.status["health"].as_str().unwrap_or("off").to_owned();
            let text = self.status["text"].as_str().unwrap_or_default().to_owned();
            let error = self.status_error.clone();
            bar.update(cx, |bar, cx| {
                if bar.health != health || bar.text != text || bar.error != error {
                    bar.health = health;
                    bar.text = text;
                    bar.error = error;
                    cx.notify();
                }
            });
        }
    }
    /// The bottom status bar as its own cached view so status ticks leave pages untouched.
    fn status_bar(&mut self, small: bool, ask_room: bool, cx: &mut Context<Self>) -> AnyElement {
        let owner = cx.entity().downgrade();
        let bar = self.status_bar.get_or_insert_with(|| {
            cx.new(|_| StatusBar {
                owner,
                health: self.status["health"].as_str().unwrap_or("off").to_owned(),
                text: self.status["text"].as_str().unwrap_or_default().to_owned(),
                error: self.status_error.clone(),
                small,
                ask_room,
            })
        });
        if bar.read(cx).small != small || bar.read(cx).ask_room != ask_room {
            bar.update(cx, |bar, cx| {
                bar.small = small;
                bar.ask_room = ask_room;
                cx.notify();
            });
        }
        bar.clone()
            .cached(
                StyleRefinement::default()
                    .w_full()
                    .h(px(theme::CONTROL_HEIGHT + 2. * theme::SPACE_SM))
                    .flex_shrink_0(),
            )
            .into_any_element()
    }
    pub fn select(&mut self, page: &str, window: &mut Window, cx: &mut Context<Self>) {
        // "back": the page before this one (Done in Quick Configure), else the chat.
        if page == "back" {
            match self.history.back() {
                Some(target) => self.navigate_to(&target, false, window, cx),
                None => self.navigate_to("Chat", true, window, cx),
            }
            return;
        }
        self.navigate_to(page, true, window, cx);
    }
    /// The workspace changed: its pages take the navigation's place, and a page no longer in it gives way
    /// to the chat. Back and Forward start over (they could lead to a page that's gone).
    pub fn set_navigation(&mut self, navigation: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.navigation = navigation.clone();
        if let Some(sidebar) = self.sidebar.clone() {
            sidebar.update(cx, |sidebar, cx| {
                sidebar.navigation = navigation;
                cx.notify();
            });
        }
        if page_title(&self.navigation, &self.selected).1.is_none() {
            self.navigate_to("Chat", false, window, cx);
        }
        self.history = History::new(self.selected.clone());
        cx.notify();
    }
    fn navigate_to(&mut self, page: &str, record_history: bool, window: &mut Window, cx: &mut Context<Self>) {
        let legacy = page == "Donations";
        let (page, initial) = workspace(page);
        if page != self.selected || legacy {
            if matches!(self.selected.as_str(), "Accounts" | "Integrations" | "Quick Configure") {
                self.workspace_views.insert(self.selected.clone(), self.view.clone());
            }
            self.selected = page.to_owned();
            // Deferred: the click that chose the page may come from the sidebar itself.
            if let Some(sidebar) = self.sidebar.clone() {
                let page = page.to_owned();
                cx.defer(move |cx| {
                    sidebar.update(cx, |sidebar, cx| {
                        if sidebar.selected != page {
                            sidebar.selected = page;
                            cx.notify();
                        }
                    })
                });
            }
            crate::diag::fact("UI page", &self.selected);
            crate::diag::step(format!("navigated to {}", self.selected));
            send(json!({
                "request": "StreamerzSelectPage",
                "page": self.selected,
            }));
            if record_history {
                self.history.push(page);
            }
            self.view = if legacy {
                initial
            } else {
                self.workspace_views.remove(page).unwrap_or(initial)
            };
            self.generation += 1;
            self.read_pending = false;
            self.read_again = false;
            // The old page's spaced read is left to lapse: this page spaces its own.
            self.changed_waiting = false;
            window.close_dialog(cx);
            // The page on screen stays until the next one is ready: no empty frame in between. Only a
            // slow answer shows the empty page first, so the click is seen to have done something.
            self.leaving = true;
            let generation = self.generation;
            self.request_read();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LEAVE_AFTER).await;
                let _ = this.update(cx, |this, cx| {
                    if this.leaving && this.generation == generation {
                        this.drop_page();
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        self.request_read();
        cx.notify();
    }
    /// Lets go of the page shown, before the next one is built.
    fn drop_page(&mut self) {
        self.leaving = false;
        // Nothing is shown: the next answer comes whole, whatever it says.
        (self.data["print"], self.data["log"]) = Default::default();
        crate::controls::picture::page_left();
        self.lists.clear();
        self.list_subscriptions.clear();
        self.sections = None;
        self.sections_subscription = None;
        self.sections_news = None;
        self.query_subscription = None;
        self.overlay = None;
        self.overlay_subscription = None;
        self.overlay_generator = None;
        self.overlay_generator_subscription = None;
        self.log = None;
        self.log_subscription = None;
        self.chat = None;
        self.chat_subscription = None;
        self.actions = None;
        self.actions_subscription = None;
    }
    pub fn window_bounds_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = window_state(window.window_bounds()) else {
            return;
        };
        if self.last_window.as_ref() == Some(&state) {
            return;
        }
        self.last_window = Some(state.clone());
        self.window_save_task = Some(cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            send(state);
        }));
    }
    /// Hide closes the window (the core stays in the tray): where it is now is kept first, also when
    /// it was moved a moment ago and the delayed save has not gone yet.
    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window_save_task = None;
        if let Some(state) = window_state(window.window_bounds()) {
            send(state);
        }
        cx.quit();
    }
    /// A new picture of the overlay preview is ready.
    pub fn preview_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(overlay) = &self.overlay {
            overlay.update(cx, |overlay, _| overlay.want_frame());
        }
    }
    /// Back from an overlay's page or generator to the Overlays list.
    fn close_overlay(&mut self) {
        if let Some(view) = self.view.as_object_mut() {
            view.remove("overlay");
            view.remove("overlayTab");
            view.remove("fileId");
            view.remove("overlay_generator");
        }
    }
    /// The core prepared a draft. An existing chat needs a fresh read to pick it up.
    pub fn ask_with_context(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drawer) = self.drawer(cx) {
            drawer.update(cx, |drawer, cx| {
                drawer.focus(window, cx);
                drawer.read();
            });
        } else {
            self.open_assistant(window, cx);
        }
    }
    pub fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The generator or an overlay's page steps back to its list first (asking when dirty).
        if let Some(generator) = self.overlay_generator.clone() {
            generator.update(cx, |generator, cx| generator.leave(window, cx));
            return;
        }
        if let Some(overlay) = self.overlay.clone() {
            overlay.update(cx, |overlay, cx| overlay.leave(window, cx));
            return;
        }
        if let Some(sections) = self.sections.clone().filter(|s| s.read(cx).making()) {
            sections.update(cx, |sections, cx| sections.leave_maker(window, cx));
            return;
        }
        if let Some(target) = self.history.back() {
            self.navigate_to(&target, false, window, cx);
        }
    }
    pub fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.history.forward() {
            self.navigate_to(&target, false, window, cx);
        }
    }
    /// Keep a changed status without redrawing when the core returns the one already shown.
    fn take_status(&mut self, value: Value) -> bool {
        if value["same"] == true || self.status == value {
            return false;
        }
        self.active_errors = crate::error::ActiveError::list_from_value(&value["activeErrors"]);
        self.status = value;
        true
    }
    pub fn apply(&mut self, mut value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let id = value["id"].as_str().unwrap_or_default().to_owned();
        if id.starts_with("palette") {
            if let Some(palette) = self.palette.as_ref().and_then(WeakEntity::upgrade) {
                palette.update(cx, |palette, cx| palette.apply(&id, value, window, cx));
            }
            return;
        }
        if self.assistant.is_some() && value["intent"]["op"] == "ask" && !id.starts_with("overlay_generator:") {
            self.ask_with_context(window, cx);
        }
        if id.starts_with("assistant") {
            let chat = if id.starts_with("assistant-ws") {
                self.assistant_workspace.clone()
            } else {
                self.drawer(cx)
            };
            if let Some(drawer) = chat {
                drawer.update(cx, |drawer, cx| drawer.apply(&id, value, window, cx));
                if id.starts_with("assistant:") {
                    if let Some(launcher) = &self.assistant {
                        launcher.update(cx, |launcher, cx| launcher.sync_panel(&drawer, cx));
                    }
                }
            } else if let Some(err) = crate::error::StreamerzError::from_response(&value) {
                window.push_notification(err.summary_line(), cx);
            }
            return;
        }
        if crate::controls::chat::picture_tip_reply(&id, &value, cx) {
            return;
        }
        if id == "status" {
            let had_errors: Vec<_> = self
                .active_errors
                .iter()
                .map(|e| (e.key.clone(), e.timestamp))
                .collect();
            let prev_errors = self.status["activeErrors"].clone();
            if self.take_status(value) {
                let now_errors: Vec<_> = self
                    .active_errors
                    .iter()
                    .map(|e| (e.key.clone(), e.timestamp))
                    .collect();
                let banners_changed = had_errors != now_errors || self.status["activeErrors"] != prev_errors;
                self.sync_status_bar(cx);
                if banners_changed || window.has_active_dialog(cx) {
                    cx.notify();
                } else {
                    self.status_tick = true;
                }
            }
            return;
        }
        if id == "save" {
            if let Some(err) = crate::error::StreamerzError::from_response(&value) {
                self.status_error = Some(err);
            } else {
                self.status_error = None;
                window.push_notification(tr("ui.saved"), cx);
            }
            self.sync_status_bar(cx);
            self.status_tick = true;
            return;
        }
        // A button of a settings form (a `button` setting, Play) or of the Log page: what it did, or why it didn't.
        if matches!(id.as_str(), "overlay:press" | "log:save" | "log:open_folder") {
            if let Some(err) = crate::error::StreamerzError::from_response(&value) {
                window.push_notification(err.summary_line(), cx);
            } else if let Some(message) = value["message"].as_str() {
                window.push_notification(message.to_owned(), cx);
            }
            return;
        }
        // Requests with nowhere of their own to show an answer: a failure is told, the rest follows
        // from the core's events.
        if matches!(
            id.as_str(),
            "retry" | "retry-server" | "dismiss-error" | "undo" | "redo" | "in_use"
        ) {
            if let Some(err) = crate::error::StreamerzError::from_response(&value) {
                window.push_notification(err.summary_line(), cx);
            }
            return;
        }
        if id == "prompts" {
            let prompts = value["prompts"].as_array();
            if let Some(id) = self.prompt_id {
                if prompts.is_some_and(|prompts| prompts.iter().any(|prompt| prompt["id"] == id)) {
                    return;
                }
                self.prompt = None;
                self.prompt_id = None;
                window.close_dialog(cx);
            }
            // An assistant review is answered on its card. Keep other private reviews in their dialogs.
            if let Some(model) = prompts.and_then(|prompts| {
                prompts
                    .iter()
                    .find(|prompt| self.assistant.is_none() || !AiDrawer::inline_review(prompt))
            }) {
                // A plain question (an update's) has no title of its own: it says whose it is.
                let title = model["title"]
                    .as_str()
                    .filter(|t| !t.is_empty())
                    .unwrap_or("Streamerz")
                    .to_owned();
                self.prompt_id = model["id"].as_u64();
                let prompt = cx.new(|cx| Prompt::new(model.clone(), window, cx));
                self.prompt = Some(prompt.clone());
                Prompt::open(&prompt, title, window, cx);
            }
            cx.notify();
            return;
        }
        if id.strip_prefix("prompt:").and_then(|id| id.parse().ok()) == self.prompt_id && self.prompt_id.is_some() {
            if let Some(err) = crate::error::StreamerzError::from_response(&value) {
                if let Some(prompt) = &self.prompt {
                    prompt.update(cx, |prompt, cx| {
                        prompt.pending = false;
                        prompt.error = Some(err);
                        cx.notify();
                    });
                }
            } else {
                self.prompt = None;
                self.prompt_id = None;
                window.close_dialog(cx);
                send(json!({"request":"StreamerzPrompts", "id":"prompts"}));
            }
            return;
        }
        if let Some(operation) = id.strip_prefix(&format!("actions:{}:", self.generation)) {
            if let Some(actions) = self.actions.clone() {
                if actions.update(cx, |actions, cx| actions.apply(operation, value, window, cx)) {
                    self.request_read();
                }
            }
            return;
        }
        if let Some(operation) = id.strip_prefix(&format!("sections:{}:", self.generation)) {
            if let Some(sections) = self.sections.clone() {
                if sections.update(cx, |sections, cx| sections.apply(operation, value, window, cx)) {
                    self.request_read();
                }
            }
            return;
        }
        if let Some(operation) = id.strip_prefix(&format!("overlay_generator:{}:", self.generation)) {
            if let Some(generator) = self.overlay_generator.clone() {
                if generator.update(cx, |generator, cx| generator.apply(operation, value, window, cx)) {
                    self.request_read();
                }
            }
            return;
        }
        if let Some(operation) = id.strip_prefix(&format!("overlay:{}:", self.generation)) {
            if let Some(overlay) = self.overlay.clone() {
                if overlay.update(cx, |overlay, cx| overlay.apply(operation, value, window, cx)) {
                    self.request_read();
                }
            }
            return;
        }
        if let Some(route) = id.strip_prefix(&format!("list:{}:", self.generation)) {
            if let Some((kind, operation)) = route.split_once(':') {
                if let Some(list) = self.lists.iter().find(|list| list.read(cx).kind() == kind) {
                    if list.update(cx, |list, cx| list.apply(operation, value, window, cx)) {
                        self.request_read();
                    }
                }
            }
            return;
        }
        if let Some(operation) = id.strip_prefix("chat:").filter(|_| self.chat.is_some()) {
            if let Some(chat) = self.chat.clone() {
                chat.update(cx, |chat, cx| chat.apply(operation, value, window, cx));
            }
            return;
        }
        if id != format!("page:{}", self.generation) {
            return;
        }
        self.read_pending = false;
        if self.reading_workspace.take().is_some_and(|view| view != self.view) {
            self.read_again = false;
            self.request_read();
            return;
        }
        let same = value["same"] == true;
        if let Some(kind) = answered_tab(
            &self.view["tab"],
            if same { &self.data["tabs"] } else { &value["tabs"] },
        ) {
            self.view["tab"] = kind.into();
        }
        // The same answer again (a change somewhere the page doesn't show): nothing to draw.
        if same {
            if std::mem::take(&mut self.read_again) {
                self.request_read();
            }
            return;
        }
        if self.leaving {
            self.drop_page();
        }
        if let Some(err) = crate::error::StreamerzError::from_response(&value) {
            crate::controls::notice::raise(&err, window, cx);
        } else if value["domain"].as_str() == Some(self.selected.to_lowercase().replace(' ', "_").as_str()) {
            if value["log"].is_object() {
                // What the next read asks from stays here; the page keeps the lines.
                let model = value["log"].take();
                value["log"] = json!({"look": model["look"], "next": model["next"]});
                match &self.log {
                    Some(log) => log.update(cx, |log, cx| log.update_model(model, window, cx)),
                    None => {
                        let log = cx.new(|cx| LogView::new(model, window, cx));
                        self.log_subscription = Some(cx.subscribe(&log, |this, _, filter: &Filter, cx| {
                            this.log_filter = filter.clone();
                            this.request_read();
                            cx.notify();
                        }));
                        self.log = Some(log);
                    }
                }
            }
            if value["actions"].is_object() {
                let model = json!({"actions": value["actions"].take()});
                match &self.actions {
                    Some(actions) => actions.update(cx, |actions, cx| actions.update_model(model, window, cx)),
                    None => {
                        let route = format!("actions:{}", self.generation);
                        let actions = cx.new(|cx| ActionsPage::new(model, route, window, cx));
                        self.actions_subscription =
                            Some(cx.subscribe_in(&actions, window, |this, _, opened: &Opened, _, _| {
                                this.view["actionId"] = opened.0.clone().into();
                                this.request_read();
                            }));
                        cx.subscribe_in(&actions, window, |this, _, go: &Navigate, window, cx| {
                            this.select(&go.0, window, cx);
                        })
                        .detach();
                        self.actions = Some(actions);
                    }
                }
            }
            if value["chat"].is_object() {
                let model = json!({"chat": value["chat"].take()});
                match &self.chat {
                    Some(chat) => chat.update(cx, |chat, cx| chat.update_model(model, window, cx)),
                    None => {
                        let chat = cx.new(|cx| ChatView::new(model, window, cx));
                        self.chat_subscription =
                            Some(cx.subscribe_in(&chat, window, |this, _, go: &Go, window, cx| {
                                this.select(&go.0, window, cx);
                            }));
                        self.chat = Some(chat);
                    }
                }
            }
            if value["overlayGenerator"].is_object() {
                let model = value["overlayGenerator"].take();
                if let Some(draft_id) = model["draftId"].as_str().filter(|s| !s.is_empty()) {
                    self.view["overlay_generator"] = draft_id.into();
                }
                match &self.overlay_generator {
                    Some(generator) => generator.update(cx, |g, cx| g.update_model(model, window, cx)),
                    None => {
                        let route = format!("overlay_generator:{}", self.generation);
                        let generator = cx.new(|cx| OverlayGeneratorPage::new(model, route, window, cx));
                        generator.update(cx, |g, cx| g.focus(window, cx));
                        self.overlay_generator_subscription = Some(cx.subscribe_in(
                            &generator,
                            window,
                            |this, _, event: &OverlayGeneratorEvent, window, cx| {
                                match event {
                                    OverlayGeneratorEvent::Back => {
                                        this.close_overlay();
                                        this.request_read();
                                    }
                                    OverlayGeneratorEvent::OpenOverlay(row_id) => {
                                        this.close_overlay();
                                        this.view["overlay"] = row_id.as_str().into();
                                        this.request_read();
                                    }
                                    OverlayGeneratorEvent::CustomizeWithAi {
                                        id: _id,
                                        brief: _brief,
                                        prompt: _prompt,
                                    } => {
                                        this.ask_with_context(window, cx);
                                    }
                                }
                                cx.notify();
                            },
                        ));
                        self.overlay_generator = Some(generator);
                    }
                }
            } else {
                self.overlay_generator = None;
                self.overlay_generator_subscription = None;
            }
            if value["overlay"].is_object() {
                let model = value["overlay"].take();
                match &self.overlay {
                    Some(overlay) => overlay.update(cx, |overlay, cx| overlay.update_model(model, window, cx)),
                    None => {
                        let route = format!("overlay:{}", self.generation);
                        let overlay = cx.new(|cx| OverlayPage::new(model, route, window, cx));
                        overlay.update(cx, |overlay, cx| overlay.focus(window, cx));
                        self.overlay_subscription =
                            Some(cx.subscribe(&overlay, |this, _, event: &OverlayEvent, cx| {
                                match event {
                                    OverlayEvent::Back => this.close_overlay(),
                                    OverlayEvent::Tab(tab) => {
                                        this.view["overlayTab"] = tab.as_str().into();
                                        if tab != "code" {
                                            if let Some(view) = this.view.as_object_mut() {
                                                view.remove("fileId");
                                            }
                                        }
                                    }
                                    OverlayEvent::CodeFile(file_id) => {
                                        this.view["overlayTab"] = "code".into();
                                        this.view["fileId"] = file_id.as_str().into();
                                    }
                                    OverlayEvent::Open(row_id) => {
                                        this.close_overlay();
                                        this.view["overlay"] = row_id.as_str().into();
                                    }
                                }
                                this.request_read();
                                cx.notify();
                            }));
                        self.overlay = Some(overlay);
                    }
                }
            } else {
                self.overlay = None;
                self.overlay_subscription = None;
            }
            // The page keeps what its own frame shows; the rest goes to what draws it.
            let mut tables = value["tables"].take();
            let mut frame = json!({});
            for key in ["domain", "print", "tabs", "query", "banner", "guide", "log"] {
                frame[key] = value[key].clone();
            }
            if value["sections"].is_array() {
                if value["appearance"].is_object() {
                    crate::theme::follow(&value["appearance"], cx);
                }
                let core_search = value["coreSearch"] == true;
                match &self.sections {
                    Some(sections) => sections.update(cx, |sections, cx| sections.update_model(value, window, cx)),
                    None => {
                        let route = format!("sections:{}", self.generation);
                        let sections = cx.new(|cx| Sections::new(value, route, window, cx));
                        self.sections_subscription =
                            Some(
                                cx.subscribe_in(&sections, window, |this, _, event: &Navigate, window, cx| {
                                    this.select(&event.0, window, cx);
                                }),
                            );
                        if core_search {
                            self.query_subscription = Some(cx.subscribe(
                                &sections,
                                |this, _, query: &crate::controls::sections::Query, cx| {
                                    if this.view["query"] != query.0 {
                                        this.view["query"] = query.0.clone().into();
                                        this.request_read();
                                        cx.notify();
                                    }
                                },
                            ));
                        }
                        self.sections_news = Some(cx.observe(&sections, |this, _, _| this.news = true));
                        self.sections = Some(sections);
                    }
                }
            }
            let content_width = self.content_width(window);
            // A table the answer no longer has goes (a tabbed page sends only its shown tab's).
            if let Some(tables) = tables.as_array() {
                self.lists
                    .retain(|list| tables.iter().any(|table| table["kind"] == list.read(cx).kind()));
                self.list_subscriptions
                    .retain(|kind, _| tables.iter().any(|table| table["kind"] == kind.as_str()));
            }
            for model in tables.as_array_mut().into_iter().flatten().map(Value::take) {
                let kind = model["kind"].as_str().unwrap_or_default().to_owned();
                let wanted = self.find_row.take_if(|id| {
                    let rows = model["rows"].as_array();
                    rows.is_some_and(|rows| rows.iter().any(|row| row["id"] == id.as_str()))
                });
                if let Some(list) = self.lists.iter().find(|list| list.read(cx).kind() == kind) {
                    list.update(cx, |list, cx| {
                        if let Some(id) = wanted {
                            list.pick(id, window, cx);
                        }
                        list.update_model(model, window, cx);
                        list.set_fit(content_width, cx);
                    });
                } else {
                    let route = format!("list:{}:{kind}", self.generation);
                    let list = cx.new(|cx| {
                        let mut list = List::new(model, route, window, cx);
                        if let Some(id) = wanted {
                            list.pick(id, window, cx);
                        }
                        list.set_fit(content_width, cx);
                        list
                    });
                    let nav_sub = cx.subscribe_in(&list, window, |this, _, event: &Navigate, window, cx| {
                        this.select(&event.0, window, cx);
                    });
                    let view_sub = cx.subscribe(&list, |this, _, change: &ViewChange, cx| {
                        this.change_view(change);
                        // The tab chosen shows at once (its answer may be the same as before).
                        if matches!(change, ViewChange::Tab(_)) {
                            this.show_tabs(cx);
                        }
                        this.request_read();
                        cx.notify();
                    });
                    self.list_subscriptions.insert(kind, [nav_sub, view_sub]);
                    self.lists.push(list);
                }
            }
            self.data = frame;
            self.show_tabs(cx);
        }
        if std::mem::take(&mut self.read_again) {
            self.request_read();
        }
        cx.notify();
    }
    fn content_width(&self, window: &Window) -> f32 {
        let viewport = f32::from(window.viewport_size().width);
        content_width_for(viewport, self.folded)
    }
}

/// The pages visited, for Back and Forward (the mouse's side buttons), the oldest dropped past a cap.
#[derive(Debug)]
struct History {
    pages: Vec<String>,
    index: usize,
}
const HISTORY_MAX: usize = 50;
/// How long a page change keeps the old page on screen while it waits for the next one.
const LEAVE_AFTER: std::time::Duration = std::time::Duration::from_millis(150);
impl History {
    fn new(page: String) -> Self {
        Self {
            pages: vec![page],
            index: 0,
        }
    }
    /// A page opened: the pages ahead of the current one are gone.
    fn push(&mut self, page: &str) {
        self.pages.truncate(self.index + 1);
        self.pages.push(page.to_owned());
        let extra = self.pages.len().saturating_sub(HISTORY_MAX);
        self.pages.drain(..extra);
        self.index = self.pages.len() - 1;
    }
    fn back(&mut self) -> Option<String> {
        self.index = self.index.checked_sub(1)?;
        Some(self.pages[self.index].clone())
    }
    fn forward(&mut self) -> Option<String> {
        let next = self.pages.get(self.index + 1)?.clone();
        self.index += 1;
        Some(next)
    }
}

/// The window's place and size for the core to remember, or nothing while it is smaller than any
/// window it would open (a minimized window reports a tiny size).
pub(crate) fn window_state(bounds: WindowBounds) -> Option<Value> {
    let (bounds, maximized) = match bounds {
        WindowBounds::Maximized(bounds) => (bounds, true),
        WindowBounds::Windowed(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, false),
    };
    let (x, y, w, h) = (
        f32::from(bounds.origin.x) as i32,
        f32::from(bounds.origin.y) as i32,
        f32::from(bounds.size.width) as i32,
        f32::from(bounds.size.height) as i32,
    );
    (w >= 400 && h >= 300)
        .then(|| json!({"request": "StreamerzWindowState", "x": x, "y": y, "w": w, "h": h, "maximized": maximized}))
}

fn content_width_for(viewport_width: f32, folded: bool) -> f32 {
    (viewport_width - sidebar_width(viewport_width, folded) - 2. * theme::PAGE_PAD_X).max(1.)
}
/// A window this narrow shows the navigation folded, whatever the user chose.
pub(crate) fn sidebar_small(viewport_width: f32) -> bool {
    viewport_width < 700.
}
/// The navigation's width: folded to its icons in a narrow window or when the user folded it.
pub(crate) fn sidebar_width(viewport_width: f32, folded: bool) -> f32 {
    if sidebar_small(viewport_width) || folded {
        theme::SIDEBAR_FOLDED_WIDTH
    } else {
        theme::SIDEBAR_WIDTH
    }
}
/// A development build (as `src/brand.rs` decides it: debug, or built without a release version).
pub(crate) const IS_DEV: bool = cfg!(debug_assertions) || option_env!("STREAMERZ_VERSION").is_none();
/// The chosen page's name and icon, from the navigation.
fn page_title(navigation: &Value, selected: &str) -> (String, Option<String>) {
    navigation
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|section| section["pages"].as_array().into_iter().flatten())
        .find(|page| page["id"] == selected)
        .map(|page| {
            (
                page["label"].as_str().unwrap_or_default().to_owned(),
                page["icon"].as_str().map(str::to_owned),
            )
        })
        .unwrap_or_else(|| (selected.to_owned(), None))
}

/// The bottom bar (Save, connection summary, Hide, Quit): its own view so status updates don't
/// redraw the active page or the navigation sidebar.
struct StatusBar {
    owner: WeakEntity<Frontend>,
    health: String,
    text: String,
    error: Option<crate::error::StreamerzError>,
    small: bool,
    ask_room: bool,
}

impl Render for StatusBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (icon, color) = crate::controls::health::appearance(&self.health, cx);
        let (status_text, status_tip) = if let Some(err) = &self.error {
            (err.summary_line(), err.full_label())
        } else {
            (self.text.clone(), self.text.clone())
        };
        let small = self.small;
        let show_owner = self.owner.clone();
        let hide_owner = self.owner.clone();
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(theme::SPACE_SM))
            .px(px(theme::PAGE_PAD_X))
            .py(px(theme::SPACE_SM))
            .child(
                Button::new("save")
                    .h(px(theme::CONTROL_HEIGHT))
                    .map(|button| bar_content(button, "save", tr("btn.save"), true, cx))
                    .accessibility_label(tr("btn.save"))
                    .tooltip(tr("ui.save_tooltip"))
                    .on_click(|_, _, _| send(json!({"request": "StreamerzCoreSave", "id": "save"}))),
            )
            .child(
                div()
                    .id("connections-status")
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_SM))
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .text_color(if self.error.is_none() { color } else { cx.theme().danger })
                    .child(Icon::empty().path(format!("icons/{icon}.svg")).small())
                    .child({
                        div()
                            .id("status-text")
                            .truncate()
                            .child(status_text)
                            .when(!status_tip.is_empty(), |el| {
                                el.tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(status_tip.clone()).build(window, cx)
                                })
                            })
                    })
                    .on_click(move |_, window, cx| {
                        let _ = show_owner.update(cx, |this, cx| this.show_connections(window, cx));
                    }),
            )
            .child(
                Button::new("hide")
                    .h(px(theme::CONTROL_HEIGHT))
                    .when(!small, |button| button.min_w(px(110.)))
                    .map(|button| bar_content(button, "eye-off", tr("btn.hide"), small, cx))
                    .accessibility_label(tr("btn.hide"))
                    .on_click(move |_, window, cx| {
                        let _ = hide_owner.update(cx, |this, cx| this.hide(window, cx));
                    }),
            )
            .child(
                Button::new("quit")
                    .h(px(theme::CONTROL_HEIGHT))
                    .when(!small, |button| button.min_w(px(110.)))
                    .map(|button| bar_content(button, "log-out", tr("btn.quit"), small, cx))
                    .accessibility_label(tr("btn.quit"))
                    .on_click(|_, _, _| send(json!({"request": "StreamerzCoreQuit", "id": "quit"}))),
            )
            // Room for the Ask AI button, which is drawn over the page so it can be dragged out.
            .when(self.ask_room, |bar| {
                let button = crate::controls::assistant::DOCKED;
                bar.child(div().id("ask-ai-room").test_support().w(px(button)).flex_shrink_0())
            })
    }
}

/// The inside of a bottom bar button: a 14px icon and its label (the label hides when the window is small).
fn bar_content(button: Button, icon: &'static str, label: &'static str, small: bool, cx: &App) -> Button {
    crate::controls::body::with_body(button, Some(icon), (!small).then(|| label.to_owned()), cx)
}
/// How many times the window was drawn (`frames` of the inspection commands): a page at rest adds none.
#[cfg(feature = "test-support")]
pub(crate) static DRAWN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Render for Frontend {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "test-support")]
        DRAWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // The toolkit sets the rem to the 13px text size; sizes are designed for 16px.
        window.set_rem_size(px(16.));
        self.news_subscription
            .get_or_insert_with(|| cx.observe_self(|this, _| this.news = true));
        let small = f32::from(window.viewport_size().width) < 700.;
        let room = size(px(self.content_width(window)), window.viewport_size().height);
        let resized = room != self.last_room;
        self.last_room = room;
        let status_tick = std::mem::take(&mut self.status_tick);
        let kept = !std::mem::take(&mut self.news)
            && !resized
            && (status_tick
                || self.drawer(cx).is_some()
                || self.assistant.as_ref().is_some_and(|a| a.read(cx).moves())
                || self.sections.as_ref().is_some_and(|s| s.read(cx).is_live()));
        crate::controls::picture::keep_page(kept, cx);
        crate::controls::picture::trim_after_page_left(window, cx);
        let (title, page_icon) = page_title(&self.navigation, &self.selected);
        let navigation = self.sidebar(window, cx);
        if let Some(drawer) = self.drawer(cx) {
            // The drawer follows the page that is open.
            let origin = self.origin();
            drawer.update(cx, |drawer, cx| drawer.set_origin(origin, cx));
        }
        // The page frame (docs/UI.md): 16 left, 16 top, 12 bottom, 12 between its parts. It has no
        // right padding: the parts above the body take it themselves (`head`) and the body takes it
        // inside its own box, so a scrollbar sits within the 16px right gutter.
        let mut content = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .pl(px(theme::PAGE_PAD_X))
            .pt(px(theme::PAGE_PAD_TOP))
            .pb(px(theme::PAGE_PAD_BOTTOM))
            .gap(px(theme::SPACE_MD));
        // The header, banners and tabs, above the body.
        let mut head = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(theme::SPACE_MD))
            .pr(px(theme::PAGE_PAD_X));
        let mut head_parts = 0;
        let visible = self.visible_lists(cx);
        let page = self.selected.to_lowercase().replace(' ', "_");
        // Sections and lists that follow the page's title and sections: a heading shows only when the
        // page has more than one section, and never repeats the page's title.
        if let Some(sections) = &self.sections {
            sections.update(cx, |sections, _| sections.set_page(title.clone()));
        }
        let list_sections = visible.len();
        // A list that stands for the page hands its page-wide buttons (Add, Pause all) to the header.
        let mut header_actions = None;
        let content_width = self.content_width(window);
        if let Some(overlay) = &self.overlay {
            overlay.update(cx, |overlay, cx| overlay.set_fit(content_width, cx));
        }
        if let Some(generator) = &self.overlay_generator {
            generator.update(cx, |generator, cx| generator.set_fit(content_width, cx));
        }
        for (index, list) in visible.iter().enumerate() {
            let page_title = title.clone();
            let single = list_sections == 1 && self.sections.is_none();
            let host = list.update(cx, |list, cx| {
                list.set_page(page_title, single, index == 0);
                list.set_fit(content_width, cx);
                list.hosts_actions(cx)
            });
            if host
                && header_actions.is_none()
                && self.sections.is_none()
                && self.log.is_none()
                && self.actions.is_none()
            {
                header_actions = Some(list.read(cx).header_actions_view().into_any_element());
            }
        }
        if let Some(actions) = &self.actions {
            header_actions = Some(actions.read(cx).header_actions_view(cx).into_any_element());
        }
        if let Some(sections) = self.sections.clone().filter(|_| header_actions.is_none()) {
            header_actions = sections.update(cx, |sections, cx| sections.page_buttons(false, cx));
        }
        let making = self.sections.as_ref().is_some_and(|s| s.read(cx).making());
        if self.chat.is_none() && self.overlay.is_none() && self.overlay_generator.is_none() && !making {
            head = head.child(crate::controls::page::header(
                page_icon.as_deref(),
                title,
                header_actions,
                cx,
            ));
            head_parts += 1;
        }
        if let Some(crash) = &self.recovered_crash {
            let summary = crash["summary"].as_str().unwrap_or("unknown error");
            let banner_text = trf("crash.ui_restored_banner", &[("summary", summary)]);
            head_parts += 1;
            head = head.child(
                div()
                    .id("ui-recovery-banner")
                    .test_support()
                    .role(Role::Alert)
                    .aria_label(banner_text.clone())
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(px(theme::SPACE_SM))
                    .px(px(theme::SPACE_MD))
                    .py(px(theme::SPACE_SM))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(cx.theme().warning.opacity(0.35))
                    .bg(cx.theme().warning.opacity(0.12))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(theme::SPACE_SM))
                            .child(
                                div()
                                    .h(px(theme::LINE_CAPTION))
                                    .flex()
                                    .items_center()
                                    .flex_shrink_0()
                                    .text_color(cx.theme().warning)
                                    .child(Icon::empty().path("icons/triangle-alert.svg").size_3p5()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(theme::FONT_CAPTION))
                                    .line_height(px(theme::LINE_CAPTION))
                                    .child(banner_text),
                            )
                            .child(
                                Button::new("dismiss-crash-banner")
                                    .small()
                                    .ghost()
                                    .icon(Icon::empty().path("icons/x.svg"))
                                    .accessibility_label(tr("dialogs.close"))
                                    .tooltip(tr("dialogs.close"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.recovered_crash = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(theme::SPACE_SM))
                            .child(
                                Button::new("crash-banner-crashes")
                                    .small()
                                    .label(tr("crash.ui_view_crashes"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.select("Crashes", window, cx);
                                    })),
                            )
                            .child(
                                Button::new("crash-banner-log")
                                    .small()
                                    .label(tr("crash.ui_view_log"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.select("Log", window, cx);
                                    })),
                            ),
                    ),
            );
        }
        for (index, active) in self.active_errors.iter().enumerate() {
            let action_btn = active.error.action.as_ref().map(|action| {
                let kind = action.kind.clone();
                let target = action.target.clone();
                let label = action.label.clone();
                let btn_id = if action.id.is_empty() {
                    format!("active-error-action-{index}")
                } else {
                    action.id.clone()
                };
                Button::new(SharedString::from(btn_id))
                    .small()
                    .label(label.clone())
                    .accessibility_label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if kind == "navigate" {
                            this.select(&target, window, cx);
                        } else if kind == "retry_server" {
                            send(json!({
                                "request": "StreamerzRetryServer",
                                "server": target,
                                "id": "retry-server"
                            }));
                        }
                    }))
                    .into_any_element()
            });
            let dismiss_key = active.key.clone();
            let dismiss_btn = Button::new(("dismiss-active-error", index))
                .small()
                .ghost()
                .icon(Icon::empty().path("icons/x.svg"))
                .accessibility_label(tr("dialogs.close"))
                .tooltip(tr("dialogs.close"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let key = dismiss_key.clone();
                    this.active_errors.retain(|item| item.key != key);
                    send(json!({"request": "StreamerzDismissError", "key": key, "id": "dismiss-error"}));
                    cx.notify();
                }))
                .into_any_element();
            head_parts += 1;
            head = head.child(crate::controls::notice::active_banner(
                index,
                active,
                action_btn,
                dismiss_btn,
                cx,
            ));
        }
        if let Some(sections) = &self.sections {
            sections.update(cx, |sections, cx| sections.set_fit(content_width, cx));
            if let Some(camera) = sections.update(cx, |s, cx| s.camera_slot(cx)) {
                head = head.child(camera);
                head_parts += 1;
            }
        }
        if self.tabs_in_head(&visible, cx)
            && self.data["tabs"].is_object()
            && self.data["domain"].as_str() == Some(page.as_str())
        {
            if self.data["banner"].is_object() {
                if let Some(sections) = &self.sections {
                    head = head
                        .child(sections.update(cx, |s, cx| s.workspace_block(&self.data["banner"], usize::MAX, cx)));
                    head_parts += 1;
                }
            }
            let mut tabs = self.data["tabs"].clone();
            tabs["availableWidth"] = json!(content_width);
            if let Some(kind) = self.view["tab"].as_str() {
                tabs["selected"] = kind.into();
            }
            let owner = cx.entity().downgrade();
            head_parts += 1;
            let bar = crate::controls::tabs::bar(&tabs, window, cx, move |kind, _, cx| {
                let _ = owner.update(cx, |this, cx| {
                    this.view["tab"] = kind.into();
                    this.show_tabs(cx);
                    this.request_read();
                    cx.notify();
                });
            });
            let search = self.sections.as_ref().and_then(|s| s.read(cx).toolbar_search());
            let toolbar = self
                .sections
                .clone()
                .and_then(|s| s.update(cx, |s, cx| s.page_buttons(true, cx)));
            // The page's guide goes above its tabs.
            if let Some(guide) = self.data["guide"].as_str().filter(|g| !g.is_empty()) {
                head = head.child(crate::controls::page::guide(guide, cx));
                head_parts += 1;
            }
            head = head.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_SM))
                    .w_full()
                    .when(
                        search.is_some() && content_width < crate::controls::tabs::inline_width(&tabs) + 208.,
                        |row| row.flex_col().items_start(),
                    )
                    .child(bar)
                    .when_some(search, |row, input| {
                        row.child(div().flex_1().min_w(px(200.)).w_full().child(input))
                    })
                    .when_some(toolbar, |row, buttons| {
                        row.flex_wrap().child(div().ml_auto().child(buttons))
                    }),
            );
        }
        // The body takes the frame's right padding inside its own box, so a scrollbar draws within it.
        let body = || div().flex_1().min_h_0().pr(px(theme::PAGE_PAD_X));
        let want_assistant_ws = self.assistant.is_some()
            && self.data["domain"] == "mcp"
            && self.data["tabs"]["selected"] == "assistant"
            && visible.len() == 1
            && visible[0].read(cx).kind() == "ai_assistant_settings";
        if want_assistant_ws {
            if self.assistant_workspace.is_none() {
                let origin = self.origin();
                self.assistant_workspace = Some(cx.new(|cx| AiDrawer::workspace(origin, window, cx)));
            }
        } else if self.assistant_workspace.is_some() {
            self.assistant_workspace = None;
        }
        let mut body_view = None;
        if let Some(generator) = &self.overlay_generator {
            body_view = Some(body().child(page_body(generator, kept)).into_any_element());
        } else if let Some(overlay) = &self.overlay {
            body_view = Some(body().child(page_body(overlay, kept)).into_any_element());
        } else if let Some(log) = &self.log {
            body_view = Some(body().child(page_body(log, kept)).into_any_element());
        } else if let Some(chat) = &self.chat {
            body_view = Some(body().child(page_body(chat, kept)).into_any_element());
        } else if let Some(actions) = &self.actions {
            body_view = Some(body().child(page_body(actions, kept)).into_any_element());
        } else if let Some(sections) = self.sections.as_ref().filter(|_| making) {
            body_view = Some(body().child(sections.clone()).into_any_element());
        } else if let Some(sections) = &self.sections {
            let shown = !self.data["tabs"].is_object()
                || (self.view["tab"] == self.data["tabs"]["selected"] && self.view["query"] == self.data["query"]);
            let layers = sections.update(cx, |sections, cx| sections.layers(cx));
            let (scroll, layers) = match layers {
                // The layers take the body's place and the page scrolls between them.
                Some(layers) => (div().size_full().pr(px(theme::PAGE_PAD_X)), Some(layers)),
                None => (body(), None),
            };
            let scroll = scroll
                .id(SharedString::from(format!(
                    "page-scroll-{}",
                    self.data["tabs"]["selected"].as_str().unwrap_or_default()
                )))
                .overflow_y_scrollbar()
                .when(shown, |body| {
                    body.child(tall_page(sections, kept, room, &self.page_height))
                });
            body_view = Some(match layers {
                Some([under, over]) => div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(under)
                    .child(scroll)
                    .child(over)
                    .into_any_element(),
                None => scroll.into_any_element(),
            });
        } else if let Some(ws) = &self.assistant_workspace {
            body_view = Some(
                body()
                    .id("assistant-tab-layout")
                    .test_support()
                    .child(AiDrawer::surface(ws, room, cx))
                    .into_any_element(),
            );
        } else if visible.len() == 1 {
            body_view = Some(body().child(page_body(&visible[0], kept)).into_any_element());
        } else if !visible.is_empty() {
            let mut sections = body()
                .id("page-sections")
                .flex()
                .flex_col()
                .gap(px(theme::SECTION_GAP))
                .overflow_y_scroll();
            // The first table's introduction sits above the sections, so they share the height evenly.
            let lead = visible.first().and_then(|list| {
                list.update(cx, |list, _| list.draw_intro_outside());
                list.read(cx).intro_block(cx)
            });
            if let Some(lead) = lead {
                head_parts += 1;
                head = head.child(lead);
            }
            for list in &visible {
                let section = if list.read(cx).has_inline()
                    || list.read(cx).is_settings()
                    || list.read(cx).is_connections()
                    || list.read(cx).is_cards()
                    || list.read(cx).hugs()
                {
                    div().flex_shrink_0()
                } else if list.read(cx).has_connection() {
                    // Connection sections share the page evenly.
                    div().min_h(px(260.)).flex_grow(1.).flex_shrink(1.).flex_basis(px(0.))
                } else {
                    div()
                        .min_h(px(list.read(cx).section_min_height()))
                        .flex_grow(1.)
                        .flex_shrink(1.)
                        .flex_basis(px(0.))
                        .overflow_hidden()
                };
                sections = sections.child(section.child(list.clone()));
            }
            // A list whose buttons come last on the page (MCP) draws them under the sections.
            for list in visible.iter().filter(|list| list.read(cx).buttons_last()) {
                sections = sections.child(list.read(cx).buttons_view());
            }
            body_view = Some(sections.into_any_element());
        }
        if head_parts > 0 {
            content = content.child(head);
        }
        content = content.child(body_view.unwrap_or_else(|| div().flex_1().into_any_element()));
        let ask_room = self.assistant_workspace.is_none()
            && self
                .assistant
                .as_ref()
                .is_some_and(|launcher| launcher.read(cx).docked());
        let bar = self.status_bar(small, ask_room, cx);
        // Every downloaded picture in the window comes from one cache with a budget.
        let pictures = crate::controls::picture::cache(cx);
        let focus = self.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        if window.focused(cx).is_none() {
            focus.focus(window, cx);
        }
        div()
            .track_focus(&focus)
            .image_cache(pictures)
            .size_full()
            .flex()
            .flex_col()
            .font_family(cx.theme().font_family.clone())
            .text_size(cx.theme().font_size)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .capture_any_mouse_down(
                cx.listener(|this, event: &MouseDownEvent, window, cx| match event.button {
                    MouseButton::Navigate(NavigationDirection::Back) => {
                        cx.stop_propagation();
                        this.go_back(window, cx);
                    }
                    MouseButton::Navigate(NavigationDirection::Forward) => {
                        cx.stop_propagation();
                        this.go_forward(window, cx);
                    }
                    _ => {}
                }),
            )
            .capture_any_mouse_up(|event, _, cx| {
                if matches!(event.button, MouseButton::Navigate(_)) {
                    cx.stop_propagation();
                }
            })
            .on_action(cx.listener(|_this, _: &CoreSave, _window, _cx| {
                send(json!({"request": "StreamerzCoreSave", "id": "save"}));
            }))
            .on_action(cx.listener(|_this, _: &CoreUndo, _window, _cx| {
                send(json!({"request": "StreamerzCoreAction", "domain": "actions", "action": "undo", "id": "undo"}));
            }))
            .on_action(cx.listener(|_this, _: &CoreRedo, _window, _cx| {
                send(json!({"request": "StreamerzCoreAction", "domain": "actions", "action": "redo", "id": "redo"}));
            }))
            .on_action(cx.listener(|this, _: &crate::OpenPalette, window, cx| this.open_palette(window, cx)))
            .on_action(cx.listener(|this, place: &crate::OpenPage, window, cx| this.open_place(&place.0, window, cx)))
            .on_action(cx.listener(|this, _: &crate::ToggleAssistant, window, cx| this.toggle_assistant(window, cx)))
            .when(self.assistant.is_some(), |root| {
                root.on_action(cx.listener(|this, _: &crate::OpenAiSettings, window, cx| {
                    this.close_assistant(window, cx);
                    this.navigate_to("MCP", true, window, cx);
                    this.view["tab"] = "assistant".into();
                    this.request_read();
                }))
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .relative()
                    .child(navigation)
                    .child(content),
            )
            .child(bar)
            .when_some(
                self.assistant.as_ref().filter(|_| self.assistant_workspace.is_none()),
                |root, launcher| root.child(launcher.clone().cached(StyleRefinement::default().absolute().inset_0())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::Frontend;
    use serde_json::json;

    // Under a flood of chat every counter and list change read the open page again, about a hundred
    // times a second, and kept the program and the window busy.
    #[test]
    fn a_stream_of_changes_reads_the_page_a_few_times_a_second() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        assert_eq!(super::changed_wait(None, now), None);
        assert_eq!(
            super::changed_wait(Some(now - Duration::from_millis(100)), now),
            Some(super::CHANGED_EVERY - Duration::from_millis(100))
        );
        assert_eq!(super::changed_wait(Some(now - super::CHANGED_EVERY), now), None);
    }

    #[test]
    fn history_goes_back_and_forward_and_a_new_page_drops_what_was_ahead() {
        let frontend = Frontend::new(json!([]), "Streamerz".into(), String::new(), None, vec![]);
        assert_eq!(frontend.selected, "Chat");
        let mut history = super::History::new("Chat".into());
        assert_eq!(history.back(), None);
        assert_eq!(history.forward(), None);
        history.push("Actions");
        history.push("Servers");
        assert_eq!(history.back().as_deref(), Some("Actions"));
        assert_eq!(history.back().as_deref(), Some("Chat"));
        assert_eq!(history.back(), None);
        assert_eq!(history.forward().as_deref(), Some("Actions"));
        history.push("Settings");
        assert_eq!(history.pages, ["Chat", "Actions", "Settings"]);
        assert_eq!(history.forward(), None);
        assert_eq!(history.back().as_deref(), Some("Actions"));
    }

    #[test]
    fn history_keeps_only_the_newest_pages() {
        let mut history = super::History::new("Chat".into());
        for page in 0..super::HISTORY_MAX * 3 {
            history.push(&format!("page {page}"));
        }
        assert_eq!(history.pages.len(), super::HISTORY_MAX);
        assert_eq!(history.index, super::HISTORY_MAX - 1);
        assert_eq!(history.pages.last().map(String::as_str), Some("page 149"));
        assert_eq!(history.back().as_deref(), Some("page 148"));
    }

    #[test]
    fn the_same_status_again_does_not_redraw_the_window() {
        let mut frontend = Frontend::new(json!([]), "Streamerz".into(), "Chat".into(), None, vec![]);
        let status = json!({"id": "status", "health": "up", "text": "2 of 2 connected", "activeErrors": [
            {"key": "server.http", "title": "HTTP server start error", "description": "Port 7474 is in use"}
        ]});
        assert!(frontend.take_status(status.clone()));
        assert_eq!(frontend.active_errors.len(), 1);
        // A banner closed by hand stays closed until the core's status changes.
        frontend.active_errors.clear();
        assert!(!frontend.take_status(status.clone()));
        assert!(frontend.active_errors.is_empty());
        let mut changed = status;
        changed["activeErrors"] = json!([]);
        changed["text"] = "1 of 2 connected".into();
        assert!(frontend.take_status(changed));
        assert_eq!(frontend.status["text"], "1 of 2 connected");
    }

    #[test]
    fn window_state_keeps_real_sizes_and_skips_a_minimized_window() {
        use gpui_kit::{point, px, size, Bounds, WindowBounds};
        let bounds = Bounds::new(point(px(-1200.5), px(40.)), size(px(1100.), px(800.)));
        let state = super::window_state(WindowBounds::Maximized(bounds)).expect("kept");
        assert_eq!(
            state,
            json!({"request": "StreamerzWindowState", "x": -1200, "y": 40, "w": 1100, "h": 800, "maximized": true})
        );
        let windowed = super::window_state(WindowBounds::Windowed(bounds)).expect("kept");
        assert_eq!(windowed["maximized"], false);
        let tiny = Bounds::new(point(px(0.), px(0.)), size(px(160.), px(28.)));
        assert_eq!(super::window_state(WindowBounds::Windowed(tiny)), None);
    }

    #[test]
    fn recovered_crash_banner_state_is_preserved_until_dismissed() {
        let crash = json!({"summary": "simulated panic", "path": "/tmp/crash-ui.txt"});
        let frontend = Frontend::new(
            json!([]),
            "Streamerz".into(),
            "Chat".into(),
            Some(crash.clone()),
            vec![],
        );
        assert_eq!(frontend.recovered_crash, Some(crash));
    }

    /// A window with the whole frontend in it, under the toolkit's root (dialogs, notifications).
    #[cfg(feature = "test-support")]
    fn open(cx: &mut gpui_kit::TestAppContext) -> (gpui_kit::AnyWindowHandle, gpui_kit::Entity<Frontend>) {
        open_wide(cx, 800.)
    }

    /// `open`, `width` pixels wide (under 700 the bottom bar's buttons are their icons only).
    #[cfg(feature = "test-support")]
    fn open_wide(
        cx: &mut gpui_kit::TestAppContext,
        width: f32,
    ) -> (gpui_kit::AnyWindowHandle, gpui_kit::Entity<Frontend>) {
        open_with(cx, width, json!([]))
    }

    #[cfg(feature = "test-support")]
    fn open_with(
        cx: &mut gpui_kit::TestAppContext,
        width: f32,
        navigation: serde_json::Value,
    ) -> (gpui_kit::AnyWindowHandle, gpui_kit::Entity<Frontend>) {
        use gpui_kit::{px, size, AppContext, Bounds, WindowBounds, WindowOptions};
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let keep = slot.clone();
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(width), px(600.)),
            };
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            };
            let (window, _) = gpui_kit::open_window(options, cx, move |_, cx| {
                let frontend = cx.new(|_| Frontend::new(navigation, "Streamerz".into(), "Chat".into(), None, vec![]));
                *keep.borrow_mut() = Some(frontend.clone());
                frontend
            })
            .expect("open test window");
            window
        });
        let frontend = slot.borrow().clone().expect("frontend created");
        (window, frontend)
    }

    /// Words arriving in the chat drew the whole page behind it again each time.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_page_behind_the_chat_is_drawn_again_only_when_it_changes(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{div, prelude::*, test::TestWindowExt, AnyWindowHandle, Context, Entity, Window, WindowOptions};
        struct Page(usize);
        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.0 += 1;
                div().size_full()
            }
        }
        struct Host(Entity<Page>, bool);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(super::page_body(&self.0, self.1))
            }
        }
        cx.update(gpui_kit::init);
        let page = cx.update(|cx| cx.new(|_| Page(0)));
        let host = cx.update(|cx| cx.new(|_| Host(page.clone(), true)));
        let shown = host.clone();
        let window: AnyWindowHandle = cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |_, _| shown)
                .expect("open test window")
                .0
        });
        let mut drawn = |change: &dyn Fn(&mut gpui_kit::App)| {
            let before = page.read_with(cx, |page, _| page.0);
            cx.update(|cx| change(cx));
            // Not `render_frame`: it draws everything again.
            cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            page.read_with(cx, |page, _| page.0) > before
        };
        drawn(&|_| {});
        assert!(
            !drawn(&|cx| host.update(cx, |_, cx| cx.notify())),
            "something else changed"
        );
        assert!(drawn(&|cx| page.update(cx, |_, cx| cx.notify())), "the page changed");
        assert!(
            drawn(&|cx| host.update(cx, |host, cx| {
                host.1 = false;
                cx.notify();
            })),
            "the window has news"
        );
        // The window's own news is told apart from a view's.
        let (window, frontend) = open_wide(cx, 1280.);
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        assert!(!frontend.read_with(cx, |app, _| app.news));
        let told = std::rc::Rc::new(std::cell::Cell::new(false));
        let seen = told.clone();
        let _watch = cx.update(|cx| cx.observe(&frontend, move |app, cx| seen.set(app.read(cx).news)));
        frontend.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(told.get(), "its next frame draws the page");
    }

    /// A larger window left the page scrolled past its end: it was as tall as in the smaller one.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_kept_page_takes_its_new_height_when_the_window_is_resized(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{div, prelude::*, px, size, AnyWindowHandle, Context, Entity, Window, WindowOptions};
        struct Page;
        impl Render for Page {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w_full().h(window.viewport_size().width / 2.)
            }
        }
        struct Host(Entity<Page>, super::PageHeight);
        impl Render for Host {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                super::tall_page(&self.0, self.1.get().is_some(), window.viewport_size(), &self.1)
            }
        }
        cx.update(gpui_kit::init);
        let height = super::PageHeight::default();
        let shown = height.clone();
        let window: AnyWindowHandle = cx.update(|cx| {
            let host = cx.new(|cx| Host(cx.new(|_| Page), shown));
            gpui_kit::open_window(WindowOptions::default(), cx, move |_, _| host)
                .expect("open test window")
                .0
        });
        let mut at = |width: f32| {
            cx.simulate_window_resize(window, size(px(width), px(600.)));
            cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            height.get().unwrap().1
        };
        assert_eq!([at(800.), at(400.), at(400.)], [px(400.), px(200.), px(200.)]);
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn the_launcher_is_opt_in_and_only_a_click_creates_the_floating_chat(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{point, px, test::TestWindowExt, AppContext, Modifiers, MouseButton, VisualTestContext};
        let (window, frontend) = open_wide(cx, 1280.);
        let at = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                assert!(frontend.read(cx).assistant.is_none());
                assert!(window.try_find("ask-ai").is_none());
                assert!(window.try_find("ai-drawer").is_none());
                frontend.update(cx, |app, cx| app.set_assistant(true, cx));
                window.render_frame(cx);
                assert!(frontend.read(cx).drawer(cx).is_none());
                // At rest it is in the bottom bar and covers no button of the page or the bar.
                let button = window.find("ask-ai").bounds();
                assert_eq!(button.left(), window.find("ask-ai-room").bounds().left());
                assert!(window.find("quit").bounds().right() < button.left());
                button.center()
            })
            .unwrap();
        let mut visual = VisualTestContext::from_window(window, cx);
        let left = MouseButton::Left;
        let modifiers = Modifiers::default();
        let target = point(px(40.), px(40.));
        visual.simulate_mouse_down(at, left, modifiers);
        visual.simulate_mouse_move(target, left, modifiers);
        visual.simulate_mouse_up(target, left, modifiers);
        visual.run_until_parked();
        let width = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(window.find("ask-ai").bounds().center(), target);
                assert!(window.try_find("ask-ai-room").is_none());
                assert!(frontend.read(cx).drawer(cx).is_none());
                frontend.read(cx).content_width(window)
            })
            .unwrap();
        visual.simulate_mouse_down(target, left, modifiers);
        visual.simulate_mouse_up(target, left, modifiers);
        visual.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("ai-drawer").is_some());
            assert_eq!(frontend.read(cx).content_width(window), width);
        })
        .unwrap();
        visual.simulate_keystrokes("escape");
        visual.run_until_parked();
        assert!(frontend.read_with(cx, |app, cx| app.drawer(cx).is_none()));
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |app, cx| {
                app.toggle_assistant(window, cx);
                assert!(app.drawer(cx).is_some());
                app.set_assistant(false, cx);
                assert!(app.assistant.is_none() && app.drawer(cx).is_none() && app.assistant_workspace.is_none());
            });
            window.render_frame(cx);
            assert!(window.try_find("ask-ai").is_none());
            assert!(window.try_find("ai-drawer").is_none());
        })
        .unwrap();
        cx.update_window(window, |_, window, cx| {
            // The closed chat had the keys; the page takes them back.
            window.render_frame(cx);
            crate::SENT.with_borrow_mut(Vec::clear);
            window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
        })
        .unwrap();
        visual.run_until_parked();
        // Off, its shortcut asks whether to turn it on.
        assert!(crate::SENT.with_borrow(|sent| sent.iter().any(|r| r["action"] == "offer")));
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn the_floating_launcher_hides_while_the_assistant_workspace_is_open(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{px, size, test::TestWindowExt, AppContext};
        let (window, frontend) = open_wide(cx, 1280.);
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |app, cx| {
                app.set_assistant(true, cx);
                app.selected = "MCP".into();
                let gen = app.generation;
                app.apply(
                    json!({
                        "id": format!("page:{gen}"),
                        "status": "ok",
                        "domain": "mcp",
                        "tabs": {
                            "selected": "assistant",
                            "options": [{"id": "assistant", "label": "Assistant"}]
                        },
                        "tables": [{
                            "kind": "ai_assistant_settings",
                            "domain": "mcp",
                            "tab": "assistant",
                            "presentation": "settings",
                            "columns": [],
                            "rows": [],
                            "actions": []
                        }]
                    }),
                    window,
                    cx,
                );
            });
            window.render_frame(cx);
            assert!(
                frontend.read(cx).assistant_workspace.is_some(),
                "AI & MCP Assistant tab should open the embedded workspace"
            );
            let workspace = window.find("ai-workspace").bounds();
            let body = window.find("assistant-tab-layout").bounds();
            assert_eq!(workspace.origin.y, body.origin.y);
            assert_eq!(workspace.size.height, body.size.height);
            assert!(
                window.try_find("ask-ai").is_none(),
                "floating Ask AI button must hide when the full Assistant workspace is on screen"
            );
            let ws = frontend.read(cx).assistant_workspace.clone().unwrap();
            ws.update(cx, |ws, cx| {
                ws.apply(
                    "assistant-ws:1",
                    json!({"sessionId":"a","timeline":[
                        {"kind":"assistant","turnId":"one","id":"answer","markdown":"A line of text. ".repeat(120)},
                        {"kind":"user","turnId":"two","text":"The last question"}
                    ]}),
                    window,
                    cx,
                );
            });
            window.render_frame(cx);
        })
        .unwrap();
        cx.simulate_window_resize(window, size(px(620.), px(600.)));
        cx.update_window(window, |_, window, cx| {
            crate::theme::apply(false, cx);
            window.render_frame(cx);
            let workspace = window.find("ai-workspace").bounds();
            assert_eq!(
                workspace.size.height,
                window.find("assistant-tab-layout").bounds().size.height
            );
            let last = window.find(("ai-msg", 1usize)).bounds();
            let model = window.find("ai-model").bounds();
            assert!(
                last.bottom() < model.top() && last.top() >= workspace.top(),
                "{workspace:?} {last:?} {model:?}"
            );
        })
        .unwrap();
    }

    /// An icon-only button shows its whole icon: the toolkit's label padding in a fixed-width button
    /// once cut Save, and Hide and Quit in a narrow window, down to a sliver of their icons.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn an_icon_only_button_shows_its_whole_icon(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{test::TestWindowExt, AppContext};
        let (window, _) = open_wide(cx, 600.);
        cx.update_window(window, |_, window, cx| {
            crate::controls::body::clipped_bodies();
            window.render_frame(cx);
            for id in ["save", "hide", "quit"] {
                let button = window.find(id).bounds();
                assert_eq!(button.size.width, gpui_kit::px(crate::theme::CONTROL_HEIGHT), "{id}");
            }
            assert_eq!(crate::controls::body::clipped_bodies(), vec![]);
        })
        .unwrap();
    }

    // The navigation is a cached view, laid out from the style it's given: given no width it took none,
    // and the page was drawn under it from the window's edge.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn the_navigation_keeps_its_width_beside_the_page(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{test::TestWindowExt, AppContext};
        let navigation = json!([{"label": "Live", "pages": [
            {"id": "Chat", "label": "Chat", "icon": "message-square"}]}]);
        for (width, expected) in [
            (1100., crate::theme::SIDEBAR_WIDTH),
            (540., crate::theme::SIDEBAR_FOLDED_WIDTH),
        ] {
            let (window, _) = open_with(cx, width, navigation.clone());
            let shown = cx
                .update_window(window, |_, window, cx| {
                    window.render_frame(cx);
                    f32::from(window.find("page-title").bounds().origin.x)
                })
                .unwrap();
            assert!(
                shown >= expected,
                "at {width} the page starts at {shown}, under the navigation"
            );
        }
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn sidebar_controls_follow_the_page_icon_column(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{px, test::TestWindowExt, AppContext};
        let navigation = json!([{"label": "Live", "pages": [
            {"id": "Chat", "label": "Chat", "icon": "message-square"},
            {"id": "Stream", "label": "Stream", "icon": "radio"}
        ]}]);
        for width in [1100., 540.] {
            let (window, _) = open_with(cx, width, navigation.clone());
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                if !super::sidebar_small(width) {
                    let item = window.find("Stream").bounds();
                    let icon_x = item.origin.x + px(crate::theme::SPACE_MD + crate::sidebar::ICON_SIZE / 2.);
                    assert_eq!(window.find("fold").bounds().center().x, icon_x);
                    window.click("fold", cx);
                    window.render_frame(cx);
                }
                let center = window.find("Stream").bounds().center().x;
                for id in ["fold", "workspace", "Chat"] {
                    assert_eq!(window.find(id).bounds().center().x, center, "{id} at {width}px");
                }
            })
            .unwrap();
        }
    }

    // The assistant (or a link) opened a page that a short window's navigation didn't show.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn the_sidebar_scrolls_to_the_page_opened_from_elsewhere(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{px, test::TestWindowExt, AppContext};
        let pages: Vec<_> = (0..40)
            .map(|n| json!({"id": format!("P{n}"), "label": format!("Page {n}"), "icon": "radio"}))
            .collect();
        let (window, frontend) = open_with(cx, 1100., json!([{"label": "Live", "pages": pages}]));
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("P30").bounds().bottom() > px(600.));
            frontend.update(cx, |frontend, cx| frontend.select("P30", window, cx));
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let item = window.find("P30").bounds();
            assert!(item.top() > px(0.) && item.bottom() < px(600.), "{item:?}");
        })
        .unwrap();
    }

    // A change spaced out on the page left behind kept the next page from reading its own changes.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_change_spaced_on_the_old_page_doesnt_hold_the_new_ones(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext;
        let navigation = json!([{"label": "Live", "pages": [
            {"id": "Chat", "label": "Chat", "icon": "message-square"},
            {"id": "Commands", "label": "Commands", "icon": "terminal", "view": true}]}]);
        let (window, frontend) = open_with(cx, 900., navigation);
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |frontend, cx| {
                frontend.page_changed(cx);
                frontend.read_pending = false;
                frontend.page_changed(cx);
                assert!(frontend.changed_waiting, "the second change waits its turn");
                frontend.select("Commands", window, cx);
                assert!(!frontend.changed_waiting, "the new page spaces its own");
            })
        })
        .unwrap();
    }

    // A page nothing changed on came whole up to four times a second, and the connections with every log line.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn what_is_on_screen_is_asked_for_by_its_number(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext;
        let (window, frontend) = open_wide(cx, 900.);
        let asked = || crate::SENT.with_borrow_mut(std::mem::take);
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |frontend, cx| {
                frontend.select("Commands", window, cx);
                let id = format!("page:{}", frontend.generation);
                asked();
                let page = |print: u64| json!({"id": id, "domain": "commands", "print": print, "tables": [
                    {"kind": "command", "columns": [{"key": "name", "label": "Name"}], "rows": [{"id": "a", "cells": ["Hi"]}]}]});
                frontend.apply(page(7), window, cx);
                frontend.request_read();
                assert_eq!(asked()[0]["print"], 7);
                frontend.apply(json!({"id": id, "same": true}), window, cx);
                assert!(!frontend.read_pending && frontend.lists.len() == 1);
                assert_eq!(frontend.data["domain"], "commands");
                // Another page: it comes whole, and so does this one when it is opened again.
                frontend.select("Timers", window, cx);
                assert_eq!(asked().iter().find(|sent| sent["domain"] == "timers").unwrap()["print"], 0);
                frontend.select("Commands", window, cx);
                assert_eq!(asked().iter().find(|sent| sent["domain"] == "commands").unwrap()["print"], 0);
                // The connections: at once, then one more for however many changes come right after.
                for _ in 0..5 {
                    frontend.status_changed(cx);
                }
                assert_eq!(asked().iter().filter(|sent| sent["id"] == "status").count(), 1);
                assert!(frontend.status_waiting);
                assert!(frontend.take_status(json!({"id": "status", "text": "2 of 2", "print": 9})));
                assert!(!frontend.take_status(json!({"id": "status", "same": true})));
                assert_eq!(frontend.status["text"], "2 of 2");
                frontend.request_status();
                assert_eq!(asked()[0]["print"], 9);
            })
        })
        .unwrap();
    }

    // A tab whose answer came back the same as before showed its table under the old tab's name.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_tab_chosen_shows_at_once_whatever_its_answer(cx: &mut gpui_kit::TestAppContext) {
        use crate::controls::list::ViewChange;
        use gpui_kit::AppContext;
        let navigation = json!([{"label": "Live", "pages": [
            {"id": "Chat", "label": "Chat", "icon": "message-square"},
            {"id": "Moderation", "label": "Moderation", "icon": "shield", "view": true}]}]);
        let (window, frontend) = open_with(cx, 900., navigation);
        let answer = |generation: u64| {
            let table = |kind: &str| json!({"kind": kind, "columns": [{"key": "name", "label": "Name"}], "rows": []});
            json!({"id": format!("page:{generation}"), "domain": "moderation",
                "tabs": {"options": [{"id": "bans", "label": "Bans"}, {"id": "rules", "label": "Rules"}], "selected": "bans"},
                "tables": [table("bans"), table("rules")]})
        };
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |frontend, cx| {
                frontend.select("Moderation", window, cx);
                let generation = frontend.generation;
                frontend.apply(answer(generation), window, cx);
            })
        })
        .unwrap();
        let list = frontend.read_with(cx, |frontend, _| frontend.lists[0].clone());
        list.update(cx, |_, cx| cx.emit(ViewChange::Tab("rules".into())));
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |frontend, cx| {
                let generation = frontend.generation;
                frontend.apply(answer(generation), window, cx);
            })
        })
        .unwrap();
        let selected = list.read_with(cx, |list, _| list.shown_tabs().map(|tabs| tabs["selected"].clone()));
        assert_eq!(selected, Some(json!("rules")));
    }

    // Five timers a second changed a counter: every page was read again and drawn again, unchanged
    // (a quarter of a core on a software renderer).
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_page_read_again_the_same_is_not_drawn_again(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext;
        use std::{cell::Cell, rc::Rc};
        let navigation = json!([{"label": "Live", "pages": [
            {"id": "Chat", "label": "Chat", "icon": "message-square"},
            {"id": "Commands", "label": "Commands", "icon": "terminal", "view": true}]}]);
        let (window, frontend) = open_with(cx, 900., navigation);
        let drawn = Rc::new(Cell::new(0));
        let count = drawn.clone();
        cx.update(|cx| cx.observe(&frontend, move |_, _| count.set(count.get() + 1)).detach());
        let answer = |generation: u64, name: &str| {
            json!({"id": format!("page:{generation}"), "domain": "commands", "tables": [{"kind": "commands",
                "columns": [{"key": "name", "label": "Name"}], "rows": [{"id": "a", "cells": [name]}]}]})
        };
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |frontend, cx| {
                frontend.select("Commands", window, cx);
                let generation = frontend.generation;
                frontend.apply(answer(generation, "hello"), window, cx);
                frontend.request_read();
                frontend.apply(answer(generation, "hello"), window, cx);
            })
        })
        .unwrap();
        cx.run_until_parked();
        let first = drawn.get();
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |frontend, cx| {
                frontend.request_read();
                let id = format!("page:{}", frontend.generation);
                frontend.apply(json!({"id": id, "same": true}), window, cx);
                assert!(!frontend.read_pending);
            })
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(drawn.get(), first, "the same answer isn't drawn again");
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |frontend, cx| {
                frontend.request_read();
                let generation = frontend.generation;
                frontend.apply(answer(generation, "changed"), window, cx);
            })
        })
        .unwrap();
        cx.run_until_parked();
        assert!(drawn.get() > first, "a new answer is");
    }

    // A click in the navigation once updated the navigation from inside its own click and closed the
    // window; now the page is chosen and the old page stays until the new one comes.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn choosing_a_page_in_the_navigation_shows_it(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{test::TestWindowExt, AppContext, Modifiers, VisualTestContext};
        let navigation = json!([{"label": "Live", "pages": [
            {"id": "Chat", "label": "Chat", "icon": "message-square"},
            {"id": "Actions", "label": "Actions", "icon": "zap"}]}]);
        let (window, frontend) = open_with(cx, 900., navigation);
        let at = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.find("Actions").bounds().center()
            })
            .unwrap();
        let mut visual = VisualTestContext::from_window(window, cx);
        visual.simulate_click(at, Modifiers::default());
        visual.run_until_parked();
        assert_eq!(
            frontend.read_with(cx, |frontend, _| frontend.selected.clone()),
            "Actions"
        );
        let shown = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.find("Actions").bounds().size.width
            })
            .unwrap();
        assert!(shown > gpui_kit::px(0.));
    }

    // A page showed only once the button came up: a click is held a tenth of a second or more.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_page_is_chosen_as_the_mouse_button_goes_down(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{test::TestWindowExt, AppContext, Modifiers, MouseButton, VisualTestContext};
        let navigation = json!([{"label": "Live", "pages": [
            {"id": "Chat", "label": "Chat", "icon": "message-square"},
            {"id": "Actions", "label": "Actions", "icon": "zap"}]}]);
        let (window, frontend) = open_with(cx, 900., navigation);
        let at = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.find("Actions").bounds().center()
            })
            .unwrap();
        let mut visual = VisualTestContext::from_window(window, cx);
        visual.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        visual.run_until_parked();
        assert_eq!(
            frontend.read_with(cx, |frontend, _| frontend.selected.clone()),
            "Actions"
        );
        // Completing the click on mouse-up must not queue a duplicate page read.
        visual.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        visual.run_until_parked();
        assert!(
            frontend.read_with(cx, |frontend, _| !frontend.read_again),
            "mouse-up after mouse-down must not trigger a second read"
        );
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn switching_single_table_tabs_prunes_old_subscriptions_and_avoids_blank_flash(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext;
        let (window, frontend) = open(cx);
        let page = |selected: &str, kind: &str| {
            json!({
                "id": "read:1",
                "domain": "moderation",
                "tabs": {
                    "selected": selected,
                    "items": [
                        {"kind": "moderation_ban", "label": "Bans"},
                        {"kind": "moderation_rule", "label": "Rules"}
                    ]
                },
                "tables": [{
                    "kind": kind,
                    "title": selected,
                    "columns": [],
                    "rows": []
                }]
            })
        };
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |this, cx| {
                this.select("Moderation", window, cx);
                let gen = this.generation;
                let mut first = page("moderation_ban", "moderation_ban");
                first["id"] = format!("page:{gen}").into();
                this.apply(first, window, cx);
                assert_eq!(this.list_subscriptions.len(), 1);
                assert_eq!(this.visible_lists(cx).len(), 1);

                // While the Rules tab's table is still in flight, the previous list stays visible (no blank flash).
                this.change_view(&crate::controls::list::ViewChange::Tab("moderation_rule".into()));
                assert_eq!(
                    this.visible_lists(cx).len(),
                    1,
                    "previous tab must stay visible until the new tab arrives"
                );

                // Once Rules arrives, the dropped Bans subscription is pruned instead of leaking.
                let mut second = page("moderation_rule", "moderation_rule");
                second["id"] = format!("page:{gen}").into();
                this.apply(second, window, cx);
                assert_eq!(this.lists.len(), 1);
                assert_eq!(this.list_subscriptions.len(), 1);
                assert!(this.list_subscriptions.contains_key("moderation_rule"));
            });
        })
        .unwrap();
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn multi_table_tab_keeps_tabs_out_of_child_lists(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext;
        let (window, frontend) = open(cx);
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |this, cx| {
                this.select("MCP", window, cx);
                let gen = this.generation;
                this.apply(
                    json!({
                        "id": format!("page:{gen}"),
                        "domain": "mcp",
                        "tabs": {
                            "label": "Show",
                            "selected": "server",
                            "options": [
                                {"id": "assistant", "label": "Assistant"},
                                {"id": "agents", "label": "Agents"},
                                {"id": "server", "label": "MCP Server"}
                            ]
                        },
                        "tables": [
                            {"kind": "mcp_connection", "tab": "server", "title": "MCP connection", "columns": [], "rows": []},
                            {"kind": "mcp_tools", "tab": "server", "title": "Tools", "columns": [], "rows": []}
                        ]
                    }),
                    window,
                    cx,
                );
                let visible = this.visible_lists(cx);
                assert_eq!(visible.len(), 2);
                assert!(this.tabs_in_head(&visible, cx));
                assert!(
                    visible.iter().all(|l| l.read(cx).shown_tabs().is_none()),
                    "child tables must not repeat the page-level tab bar"
                );
            });
        })
        .unwrap();
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn the_open_connections_dialog_follows_the_status(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{test::TestWindowExt, AppContext};
        let (window, frontend) = open(cx);
        let status = |health: &str, state: &str| {
            json!({"id": "status", "health": health, "text": state, "activeErrors": [], "connections": [
                {"name": "Twitch", "brand": "twitch", "page": "Accounts", "key": "twitch", "health": health, "state": state}
            ]})
        };
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |this, cx| {
                this.apply(status("down", "Off"), window, cx);
                this.show_connections(window, cx);
            });
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find(("conn-state", 0usize)).label(), Some("Off"));
            frontend.update(cx, |this, cx| this.apply(status("up", "Connected"), window, cx));
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find(("conn-state", 0usize)).label(), Some("Connected"));
        })
        .unwrap();
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_failed_request_with_no_page_of_its_own_is_notified(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{component::WindowExt, AppContext};
        let (window, frontend) = open(cx);
        for (count, id) in ["retry", "retry-server", "dismiss-error", "undo", "redo"]
            .into_iter()
            .enumerate()
        {
            cx.update_window(window, |_, window, cx| {
                frontend.update(cx, |this, cx| {
                    this.apply(json!({"id": id, "status": "ok"}), window, cx);
                    this.apply(
                        json!({"id": id, "status": "error", "error": "no connection"}),
                        window,
                        cx,
                    );
                });
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window, |_, window, cx| {
                assert_eq!(window.notifications(cx).len(), count + 1, "{id}");
            })
            .unwrap();
        }
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn status_updates_leave_the_active_page_cached(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext;
        let navigation = json!([{"label": "Live", "pages": [
            {"id": "Chat", "label": "Chat", "icon": "message-square"},
            {"id": "Commands", "label": "Commands", "icon": "terminal", "view": true}]}]);
        let (window, frontend) = open_with(cx, 1000., navigation);
        cx.update_window(window, |_, window, cx| {
            frontend.update(cx, |this, cx| {
                this.select("Commands", window, cx);
                let gen = this.generation;
                this.apply(
                    json!({
                        "id": format!("page:{gen}"),
                        "domain": "commands",
                        "tables": [{
                            "kind": "command",
                            "columns": [{"key": "name", "label": "Name"}],
                            "rows": [{"id": "c1", "cells": ["!hello"]}]
                        }]
                    }),
                    window,
                    cx,
                );
                // The first status brings the list of errors, so the page is drawn with it once.
                this.apply(
                    json!({"id": "status", "health": "up", "text": "0 of 10 connected", "activeErrors": []}),
                    window,
                    cx,
                );
            });
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.run_until_parked();
        let list = frontend.read_with(cx, |this, _| this.lists[0].clone());
        let list_notified = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let count = list_notified.clone();
        let _watch_list = cx.update(|cx| cx.observe(&list, move |_, _| count.set(count.get() + 1)));
        let page_news = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let pcount = page_news.clone();
        let _watch_app = cx.update(|cx| cx.observe(&frontend, move |_, _| pcount.set(pcount.get() + 1)));
        cx.update_window(window, |_, window, cx| {
            for i in 1..=10 {
                frontend.update(cx, |this, cx| {
                    this.apply(
                        json!({"id": "status", "health": "up", "text": format!("{i} of 10 connected"), "activeErrors": []}),
                        window,
                        cx,
                    );
                });
                window.draw(cx).clear(cx);
            }
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(page_news.get(), 0, "status text changes must not notify Frontend");
        assert_eq!(
            list_notified.get(),
            0,
            "status text changes must not notify the active page"
        );
        assert_eq!(
            frontend.read_with(cx, |this, cx| this.status_bar.as_ref().unwrap().read(cx).text.clone()),
            "10 of 10 connected"
        );
    }

    #[test]
    fn content_width_tracks_viewport_and_sidebar_folding() {
        assert_eq!(super::content_width_for(1512., false), 1304.);
        assert_eq!(super::content_width_for(1100., false), 892.);
        assert_eq!(super::content_width_for(1100., true), 1016.);
        assert_eq!(super::content_width_for(540., false), 456.);
    }
}

/// The tab the core picked when the one asked for isn't there (its platform is turned off).
fn answered_tab(asked: &Value, tabs: &Value) -> Option<String> {
    let asked = asked.as_str()?;
    let (kinds, selected) = super::controls::tabs::kinds(tabs);
    (!kinds.iter().any(|kind| kind == asked))
        .then(|| kinds.into_iter().nth(selected))
        .flatten()
}

#[cfg(test)]
mod workspace_tests {
    use serde_json::{json, Value};

    #[test]
    fn a_page_moves_to_the_tab_the_core_answers_with() {
        let tabs = json!({"selected": "kick", "options": [{"id": "kick"}, {"id": "cloud"}]});
        assert_eq!(super::answered_tab(&json!("twitch"), &tabs).as_deref(), Some("kick"));
        assert_eq!(super::answered_tab(&json!("cloud"), &tabs), None);
        assert_eq!(super::answered_tab(&Value::Null, &tabs), None);
        assert_eq!(super::answered_tab(&json!("twitch"), &Value::Null), None);
    }

    #[test]
    fn old_donations_page_selects_the_catalog_tab() {
        let (page, view) = super::workspace("Donations");
        assert_eq!(page, "Integrations");
        assert_eq!(view["tab"], "donations");
        assert_eq!(view["query"], "");
    }
}
