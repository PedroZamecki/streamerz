//! The Ctrl+K command dialog: type, pick with Up and Down, Enter to run. The core finds, ranks and runs
//! the commands (`command_palette`); this only shows them. Everything here goes when the dialog closes.
use crate::i18n::tr;
use crate::send;
use crate::theme::{CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, LINE_CAPTION, SPACE_SM, SPACE_XS};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    ActiveTheme, Disableable, Icon, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};

/// What a pick asks the window to do.
pub enum PaletteEvent {
    /// Open a page (by domain), on an item when it names one.
    Navigate { domain: String, item: Option<String> },
    /// Put the query in the assistant's message box (never sent by itself).
    Ask(String),
}
impl EventEmitter<PaletteEvent> for CommandPalette {}

/// Rows shown at once before the list scrolls.
const VISIBLE: usize = 12;
const ROW: f32 = 28.;

pub struct CommandPalette {
    search: Entity<InputState>,
    model: Value,
    generation: u64,
    selected: Option<String>,
    /// A pick is being done: Enter waits for it.
    pending: bool,
    error: Option<String>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl CommandPalette {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("palette.search")));
        let mut subscriptions =
            vec![cx.subscribe_in(
                &search,
                window,
                |palette, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => palette.read(cx),
                    InputEvent::PressEnter { .. } => palette.commit(window, cx),
                    _ => {}
                },
            )];
        let owner = cx.entity().downgrade();
        // The input takes keys first: Up, Down, Home and End move the selection.
        subscriptions.push(cx.intercept_keystrokes(move |event, _window, cx| {
            if !matches!(event.keystroke.key.as_str(), "up" | "down" | "pageup" | "pagedown") {
                return;
            }
            let key = event.keystroke.key.clone();
            if let Some(palette) = owner.upgrade() {
                palette.update(cx, |palette, cx| palette.step(&key, cx));
            }
        }));
        search.update(cx, |input, cx| input.focus(window, cx));
        let mut palette = Self {
            search,
            model: Value::Null,
            generation: 0,
            selected: None,
            pending: false,
            error: None,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        palette.read(cx);
        palette
    }

    /// The dialog's width: 640, inside the window.
    pub fn width(window: &Window) -> f32 {
        super::dialog::fit_width(640., window)
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().to_string()
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let query = self.query(cx);
        send(
            json!({"request": "StreamerzCoreView", "domain": "command_palette", "peek": true,
            "view": {"query": query, "generation": self.generation, "selectedId": self.selected},
            "id": format!("palette:{}", self.generation)}),
        );
    }

    /// An answer for the palette (`palette:` and `palette-run:` ids). Late answers are dropped.
    pub fn apply(&mut self, id: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(generation) = id.strip_prefix("palette:") {
            if generation.parse() != Ok(self.generation) {
                return;
            }
            if let Some(error) = crate::error::StreamerzError::from_response(&value) {
                self.error = Some(error.summary_line());
            } else {
                self.selected = value["selectedId"].as_str().map(str::to_owned);
                self.model = value;
                self.error = None;
            }
            cx.notify();
            return;
        }
        self.pending = false;
        if let Some(error) = crate::error::StreamerzError::from_response(&value) {
            self.error = Some(error.summary_line());
            cx.notify();
            return;
        }
        match value["state"].as_str().unwrap_or_default() {
            "done" => {
                let intent = &value["intent"];
                match intent["op"].as_str() {
                    Some("navigate") => cx.emit(PaletteEvent::Navigate {
                        domain: intent["domain"].as_str().unwrap_or_default().to_owned(),
                        item: intent["itemId"].as_str().map(str::to_owned),
                    }),
                    Some("ask") => cx.emit(PaletteEvent::Ask(self.query(cx))),
                    _ => {}
                }
                window.close_dialog(cx);
            }
            // The core asks first: its question takes the dialog's place.
            "pending" => window.close_dialog(cx),
            _ => {
                self.error = value["error"]["message"].as_str().map(str::to_owned);
                self.read(cx);
                cx.notify();
            }
        }
    }

    fn results(&self) -> &[Value] {
        self.model["results"].as_array().map(Vec::as_slice).unwrap_or_default()
    }

    fn selected_index(&self) -> Option<usize> {
        let id = self.selected.as_deref()?;
        self.results().iter().position(|result| result["id"] == id)
    }

    /// Up and Down go through the rows that can run, stopping at the ends.
    fn step(&mut self, key: &str, cx: &mut Context<Self>) {
        let results = self.results();
        let enabled: Vec<usize> = (0..results.len()).filter(|&i| results[i]["enabled"] != false).collect();
        if enabled.is_empty() {
            return;
        }
        let at = self.selected_index().and_then(|i| enabled.iter().position(|&e| e == i));
        let next = match (key, at) {
            ("up", Some(at)) => at.saturating_sub(1),
            ("down", Some(at)) => (at + 1).min(enabled.len() - 1),
            ("pageup", Some(at)) => at.saturating_sub(VISIBLE),
            ("pagedown", Some(at)) => (at + VISIBLE).min(enabled.len() - 1),
            _ => 0,
        };
        let index = enabled[next];
        self.selected = results[index]["id"].as_str().map(str::to_owned);
        self.scroll.scroll_to_item(index);
        cx.notify();
    }

    fn commit(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let Some(index) = self.selected_index() else { return };
        let pick = self.results()[index].clone();
        if pick["enabled"] == false {
            return;
        }
        self.pending = true;
        let expected = pick["intent"]["itemRev"].clone();
        send(
            json!({"request": "StreamerzCoreAction", "domain": "command_palette", "action": "execute",
            "value": {"resultId": pick["id"], "query": self.query(cx), "generation": self.generation,
                "expectedRev": expected},
            "id": format!("palette-run:{}", self.generation)}),
        );
        cx.notify();
    }

    /// The footer: Cancel, and the verb of what is picked.
    pub fn buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pick = self.selected_index().map(|index| self.results()[index].clone());
        let verb = pick
            .as_ref()
            .map(|pick| match pick["category"].as_str() {
                Some("page" | "template" | "account") => tr("palette.go"),
                Some("ai") => tr("palette.ask_button"),
                _ => tr("palette.do"),
            })
            .unwrap_or(tr("palette.do"));
        super::dialog::footer(
            Some(
                div()
                    .text_size(px(FONT_CAPTION))
                    .text_color(crate::theme::quiet(cx))
                    .child(tr("palette.hint"))
                    .into_any_element(),
            ),
            div()
                .flex()
                .gap(px(SPACE_SM))
                .child(
                    Button::new("palette-cancel")
                        .h(px(CONTROL_HEIGHT))
                        .label(tr("dialogs.cancel"))
                        .on_click(|_, window, cx| super::dialog::dismiss(window, cx)),
                )
                .child(
                    Button::new("palette-run")
                        .h(px(CONTROL_HEIGHT))
                        .primary()
                        .label(verb)
                        .disabled(self.pending || pick.as_ref().is_none_or(|pick| pick["enabled"] == false))
                        .on_click(cx.listener(|palette, _, window, cx| palette.commit(window, cx))),
                ),
            cx,
        )
    }

    fn row(&self, index: usize, result: &Value, cx: &mut Context<Self>) -> AnyElement {
        let id = result["id"].as_str().unwrap_or_default().to_owned();
        let selected = self.selected.as_deref() == Some(id.as_str());
        let enabled = result["enabled"] != false;
        let label = result["label"].as_str().unwrap_or_default().to_owned();
        let detail = if enabled {
            result["detail"].as_str().unwrap_or_default().to_owned()
        } else {
            result["reason"].as_str().unwrap_or_default().to_owned()
        };
        let icon = result["icon"].as_str().unwrap_or("circle").to_owned();
        let badge = result["badge"].as_str().unwrap_or_default().to_owned();
        let pick_id = id.clone();
        div()
            .id(ElementId::Name(format!("palette-row-{index}").into()))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(label.clone())
            .h(px(ROW))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .px(px(SPACE_SM))
            .rounded(cx.theme().radius)
            .when(selected, |row| row.bg(crate::theme::nav_selected_bg(cx)))
            .when(!enabled, |row| row.opacity(0.55))
            .cursor_pointer()
            .hover(|row| row.bg(crate::theme::row_surface_hover(cx)))
            .child(
                Icon::empty()
                    .path(format!("icons/{icon}.svg"))
                    .text_color(crate::theme::icon_tone(cx)),
            )
            .child(div().flex_shrink_0().max_w(px(320.)).truncate().child(label))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(FONT_CAPTION))
                    .text_color(crate::theme::quiet(cx))
                    .child(detail),
            )
            .when(result["recent"] == true, |row| {
                row.child(
                    Icon::empty()
                        .path("icons/history.svg")
                        .text_color(crate::theme::quiet(cx)),
                )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(SPACE_XS + 2.))
                    .rounded(cx.theme().radius)
                    .bg(crate::theme::badge_bg(cx))
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .child(badge),
            )
            .on_click(cx.listener(move |palette, event: &ClickEvent, window, cx| {
                palette.selected = Some(pick_id.clone());
                if event.click_count() > 1 {
                    palette.commit(window, cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let results = self.results().to_vec();
        let height = super::dialog::fit_height(220., ROW * 3., ROW * VISIBLE as f32, window);
        let mut list = div()
            .id("palette-results")
            .test_support()
            .role(Role::ListBox)
            .aria_label(tr("palette.title"))
            .flex()
            .flex_col()
            .max_h(px(height))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        if self.query(cx).trim().is_empty() && results.iter().any(|result| result["recent"] == true) {
            list = list.child(
                div()
                    .px(px(SPACE_SM))
                    .text_size(px(FONT_CAPTION))
                    .text_color(crate::theme::quiet(cx))
                    .child(tr("palette.recent")),
            );
        }
        for (index, result) in results.iter().enumerate() {
            list = list.child(self.row(index, result, cx));
        }
        if results.is_empty() && self.model.is_object() {
            list = list.child(
                div()
                    .px(px(SPACE_SM))
                    .text_color(crate::theme::quiet(cx))
                    .child(tr("palette.empty")),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .text_size(px(FONT_BODY))
            .child(Input::new(&self.search).h(px(CONTROL_HEIGHT)))
            .when_some(self.error.clone(), |el, error| {
                el.child(super::notice::warn("palette-error", &error, cx))
            })
            .child(list)
    }
}

/// Opens the command dialog. The window keeps the entity only while it is open.
pub fn open(
    window: &mut Window,
    cx: &mut App,
    on_event: impl Fn(&PaletteEvent, &mut Window, &mut App) + 'static,
) -> Entity<CommandPalette> {
    let palette = cx.new(|cx| CommandPalette::new(window, cx));
    let subscription = window.subscribe(&palette, cx, move |_, event, window, cx| on_event(event, window, cx));
    let shown = palette.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        let _keep = &subscription;
        let width = CommandPalette::width(window);
        let buttons = shown.update(cx, |palette, cx| palette.buttons(cx).into_any_element());
        super::dialog::shell(dialog, tr("palette.title"), width, window, cx)
            .child(super::dialog::body(shown.clone()))
            .footer(buttons)
    });
    palette
}
