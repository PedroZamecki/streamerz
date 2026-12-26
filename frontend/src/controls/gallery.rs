//! Pick one item by its picture: a field that shows the chosen item (picture, name and a quiet detail, such as
//! a gift's price) and opens a searchable grid of them, with "any" first. The core sends the items
//! (`choices` with `picture`, `detail` and `tip`) and what the field says (`gallery`); the grid is
//! virtualised and asks the core for the pictures of the rows in view only. Ids stay out of sight.
use super::images::{Pictures, MAX_PENDING};
use crate::send;
use crate::theme::{CONTROL_HEIGHT, FONT_CAPTION, FONT_MICRO, LINE_CAPTION, LINE_MICRO, SPACE_MD, SPACE_SM, SPACE_XS};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    popover::Popover,
    tooltip::Tooltip,
    ActiveTheme, Disableable, Icon, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;
use std::ops::Range;

/// Cells per row (at most: fewer in a narrow window), a cell's size and its picture's.
const COLUMNS: usize = 6;
const CELL_W: f32 = 78.;
const CELL_H: f32 = 92.;
const PICTURE: f32 = 40.;
/// Pictures asked for in one request.
const BATCH: usize = 48;
/// Pictures remembered before stale entries are evicted.
const REMEMBERED: usize = 1000;
/// What the popover adds around the panel: its padding and border on both sides.
const FRAME: f32 = 2. * 12. + 2.;

/// Cells per row that fit a window this wide, the popover kept inside it like a dialog.
fn columns_for(window: &Window) -> usize {
    let room = super::dialog::fit_width(CELL_W * COLUMNS as f32 + 8. + FRAME, window) - FRAME - 8.;
    ((room / CELL_W).floor() as usize).clamp(1, COLUMNS)
}

struct Item {
    id: String,
    label: String,
    picture: String,
    detail: String,
    tip: String,
}

fn items_of(choices: &Value) -> Vec<Item> {
    let text = |choice: &Value, key: &str| choice[key].as_str().unwrap_or_default().to_owned();
    choices
        .as_array()
        .into_iter()
        .flatten()
        .map(|choice| Item {
            id: text(choice, "id"),
            label: text(choice, "label"),
            picture: text(choice, "picture"),
            detail: text(choice, "detail"),
            tip: text(choice, "tip"),
        })
        .collect()
}

pub struct Gallery {
    items: Vec<Item>,
    /// What the field says (`any`, `anyTip`, `search`, `empty`, `detailIcon`, `status`, `current`).
    spec: Value,
    /// The chosen id ("" for any).
    pub selected: String,
    open: bool,
    search: Entity<InputState>,
    /// The items the search keeps, by index.
    shown: Vec<usize>,
    images: Pictures,
    /// Reload, as the core described it (`request`, `label`), and whether it is on its way.
    refresh: Value,
    refresh_id: String,
    pub loading: bool,
    error: Option<crate::error::StreamerzError>,
    scroll: UniformListScrollHandle,
    /// Cells per row, as last drawn.
    columns: usize,
    /// The cell the arrow keys are on (Enter picks it); none while typing in the search.
    cursor: Option<usize>,
    id: SharedString,
    _subscription: Subscription,
}

impl Gallery {
    /// `route` names this field's replies (`<route>:images` and `<route>:choices`).
    pub fn new(field: &Value, route: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let spec = field["gallery"].clone();
        let hint = spec["search"].as_str().unwrap_or_default().to_owned();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let subscription = cx.subscribe(&search, |gallery, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                gallery.filter(cx);
                gallery.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        });
        let mut gallery = Self {
            items: items_of(&field["choices"]),
            spec,
            selected: field["value"].as_str().unwrap_or_default().trim().to_owned(),
            open: false,
            search,
            shown: Vec::new(),
            images: Pictures::new(format!("{route}:images"), BATCH, REMEMBERED, MAX_PENDING),
            refresh: field["refresh"].clone(),
            refresh_id: format!("{route}:choices"),
            loading: false,
            error: None,
            scroll: UniformListScrollHandle::new(),
            columns: COLUMNS,
            cursor: None,
            id: SharedString::from(route),
            _subscription: subscription,
        };
        gallery.filter(cx);
        gallery.want_selected();
        // No list yet: load it as the form opens.
        if gallery.refresh["auto"] == true {
            gallery.reload(cx);
        }
        gallery
    }

    fn filter(&mut self, cx: &App) {
        let query = self.search.read(cx).value().trim().to_lowercase();
        self.shown = (0..self.items.len())
            .filter(|at| query.is_empty() || self.items[*at].label.to_lowercase().contains(&query))
            .collect();
        self.cursor = None;
        self.images.clear_pending();
    }

    /// 1 when "any" leads the grid (no search narrowing it), else 0.
    fn any(&self, cx: &App) -> usize {
        usize::from(self.spec["required"] != true && self.search.read(cx).value().trim().is_empty())
    }

    /// Arrows move between the cells (Down from the search goes to the first, Up from the first row goes
    /// back), Enter picks the one they are on. Returns whether the key was used.
    fn key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let keys = &keystroke.modifiers;
        if keys.control || keys.alt || keys.platform || keys.shift {
            return false;
        }
        let any = self.any(cx);
        let last = (any + self.shown.len()).checked_sub(1);
        let (Some(last), columns) = (last, self.columns.max(1)) else {
            return false;
        };
        let next = match (keystroke.key.as_str(), self.cursor) {
            ("down", None) => Some(0),
            ("down", Some(at)) => Some((at + columns).min(last)),
            ("up", Some(at)) => at.checked_sub(columns),
            ("right", Some(at)) => Some((at + 1).min(last)),
            ("left", Some(at)) => Some(at.saturating_sub(1)),
            ("enter", Some(at)) => {
                let id = match at.checked_sub(any) {
                    None => String::new(),
                    Some(at) => match self.shown.get(at).and_then(|&index| self.items.get(index)) {
                        Some(item) => item.id.clone(),
                        None => return false,
                    },
                };
                self.pick(id, cx);
                return true;
            }
            _ => return false,
        };
        self.cursor = next;
        if let Some(at) = next {
            self.scroll.scroll_to_item(at / columns, ScrollStrategy::Nearest);
        }
        cx.notify();
        true
    }

    fn want_selected(&mut self) {
        if let Some(url) = self
            .items
            .iter()
            .find(|item| !self.selected.is_empty() && item.id == self.selected)
            .map(|item| item.picture.clone())
        {
            self.images.want(&url);
            self.images.ask();
        }
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let mut request = self.refresh["request"].clone();
        if !request.is_object() || self.loading {
            return;
        }
        request["id"] = self.refresh_id.clone().into();
        send(request);
        self.loading = true;
        self.error = None;
        cx.notify();
    }

    /// The core's reloaded list (`choices`, `status`), or why it failed.
    pub fn set_choices(&mut self, reply: &Value, cx: &mut Context<Self>) {
        self.loading = false;
        if let Some(err) = crate::error::StreamerzError::from_response(reply) {
            self.error = Some(err);
        } else {
            self.error = None;
            self.items = items_of(&reply["choices"]);
            self.spec["status"] = reply["status"].clone();
            // A trigger saved with a gift the old list didn't have may be named now.
            if self.items.iter().any(|item| item.id == self.selected) {
                self.spec["current"] = Value::Null;
            }
        }
        self.filter(cx);
        self.want_selected();
        cx.notify();
    }

    /// Pictures the grid asked for.
    pub fn images(&mut self, reply: &Value, cx: &mut Context<Self>) {
        let items = &self.items;
        self.images.apply(reply, || {
            items
                .iter()
                .filter(|item| !item.picture.is_empty())
                .map(|item| item.picture.clone())
                .collect()
        });
        cx.notify();
    }

    /// The core downloaded pictures: ask again for the ones still missing.
    pub fn images_arrived(&mut self) {
        self.images.arrived();
    }

    /// The icon drawn for "any" and for a picture not here yet (`gallery.icon`, else an image).
    fn icon(&self) -> String {
        format!("icons/{}.svg", self.spec["icon"].as_str().unwrap_or("image"))
    }

    fn pick(&mut self, id: String, cx: &mut Context<Self>) {
        self.selected = id;
        self.open = false;
        self.cursor = None;
        cx.notify();
    }

    fn picture(&self, url: &str, size: f32, cx: &App) -> AnyElement {
        if url.starts_with("faces/") {
            return img(SharedString::from(url.to_owned()))
                .size(px(size))
                .flex_shrink_0()
                .object_fit(ObjectFit::Contain)
                .into_any_element();
        }
        match self.images.get(url) {
            Some(file) => img(file.clone())
                .size(px(size))
                .flex_shrink_0()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => Icon::empty()
                .path(self.icon())
                .size(px(size * 0.6))
                .text_color(cx.theme().muted_foreground)
                .into_any_element(),
        }
    }

    /// The closed field: the chosen item's picture, name and detail, opening the grid.
    pub fn field(this: &Entity<Self>, label: String, disabled: bool, cx: &mut App) -> AnyElement {
        let gallery = this.read(cx);
        let theme = cx.theme();
        let chosen = gallery.items.iter().find(|item| item.id == gallery.selected);
        let mut line = div().flex().items_center().gap(px(SPACE_SM)).w_full().min_w_0();
        line = match chosen {
            Some(item) => {
                let url = item.picture.clone();
                line.child(gallery.picture(&url, 18., cx))
                    .child(div().min_w_0().truncate().child(item.label.clone()))
                    .when(!item.detail.is_empty(), |line| {
                        line.child(gallery.detail(&item.detail, false, cx))
                    })
            }
            None if gallery.selected.is_empty() => line
                .child(
                    Icon::empty()
                        .path(gallery.icon())
                        .size_4()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(gallery.spec["any"].as_str().unwrap_or_default().to_owned()),
                ),
            // Saved, but not in the list (yet): its saved name.
            None => line
                .child(
                    Icon::empty()
                        .path(gallery.icon())
                        .size_4()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(gallery.spec["current"].as_str().unwrap_or(&gallery.selected).to_owned()),
                ),
        };
        let line = line.child(div().flex_1()).child(
            Icon::empty()
                .path("icons/chevron-down.svg")
                .size_4()
                .text_color(theme.muted_foreground),
        );
        let (open, id) = (gallery.open, gallery.id.clone());
        let (owner, panel) = (this.downgrade(), this.clone());
        Popover::new(SharedString::from(format!("{id}-popover")))
            .open(open && !disabled)
            .trigger_style(StyleRefinement::default().w_full())
            .on_open_change(move |open, window, cx| {
                let _ = owner.update(cx, |gallery, cx| {
                    gallery.open = *open;
                    gallery.cursor = None;
                    if *open {
                        gallery.search.update(cx, |search, cx| search.focus(window, cx));
                    }
                    cx.notify();
                });
            })
            .trigger(
                Button::new(SharedString::from(format!("{id}-field")))
                    .small()
                    .outline()
                    .w_full()
                    .h(px(CONTROL_HEIGHT))
                    .accessibility_label(label)
                    .disabled(disabled)
                    .child(line),
            )
            .content(move |_, _, _| panel.clone())
            .into_any_element()
    }

    /// The quiet detail of an item: a caption in the field, a micro line in a grid cell.
    fn detail(&self, detail: &str, micro: bool, cx: &App) -> Div {
        let theme = cx.theme();
        let (size, height) = if micro {
            (FONT_MICRO, LINE_MICRO)
        } else {
            (FONT_CAPTION, LINE_CAPTION)
        };
        div()
            .flex()
            .items_center()
            .gap(px(SPACE_XS))
            .flex_shrink_0()
            .text_size(px(size))
            .line_height(px(height))
            .text_color(theme.muted_foreground)
            .when_some(self.spec["detailIcon"].as_str(), |row, icon| {
                row.child(Icon::empty().path(format!("icons/{icon}.svg")).size_3())
            })
            .child(detail.to_owned())
    }

    /// One cell of the grid: the picture, the name and the detail; the tip on hover.
    #[allow(clippy::too_many_arguments)]
    fn cell(
        &self,
        key: usize,
        id: String,
        picture: AnyElement,
        label: String,
        detail: Option<Div>,
        tip: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let chosen = id == self.selected;
        // The cell the arrow keys are on looks picked: Enter picks it.
        let marked = chosen || self.cursor == Some(key);
        let tip = SharedString::from(tip);
        div()
            .id(("gallery-cell", key))
            .test_support()
            .aria_label(label.clone())
            .w(px(CELL_W))
            .h(px(CELL_H))
            .p(px(SPACE_XS))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(SPACE_XS))
            .rounded(theme.radius)
            .border_1()
            .border_color(if marked { theme.ring } else { gpui::transparent_black() })
            .when(marked, |cell| cell.bg(theme.accent))
            .cursor_pointer()
            .hover(|style| style.bg(theme.accent))
            .when(!tip.is_empty(), |cell| {
                cell.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .on_click(cx.listener(move |gallery, _, _, cx| gallery.pick(id.clone(), cx)))
            .child(
                div()
                    .size(px(PICTURE))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(picture),
            )
            .child(
                div()
                    .w_full()
                    .h(px(LINE_CAPTION))
                    .flex_shrink_0()
                    .line_height(px(LINE_CAPTION))
                    .text_center()
                    .truncate()
                    .text_size(px(FONT_CAPTION))
                    .text_color(theme.foreground)
                    .child(label),
            )
            .children(detail.map(|detail| detail.h(px(LINE_MICRO)).flex_shrink_0()))
            .into_any_element()
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        self.columns = columns_for(window);
        let columns = self.columns;
        let tip = self.refresh["tip"]
            .as_str()
            .or(self.refresh["label"].as_str())
            .unwrap_or_default()
            .to_owned();
        let header = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.search)
                        .small()
                        .min_h(px(CONTROL_HEIGHT))
                        .prefix(
                            Icon::empty()
                                .path("icons/search.svg")
                                .small()
                                .text_color(theme.muted_foreground),
                        )
                        .aria_label(self.spec["search"].as_str().unwrap_or_default().to_owned()),
                ),
            )
            .when(self.refresh.is_object(), |header| {
                header.child(
                    Button::new("gallery-refresh")
                        .small()
                        .h(px(CONTROL_HEIGHT))
                        .w(px(CONTROL_HEIGHT))
                        .ghost()
                        .icon(Icon::empty().path(if self.loading {
                            "icons/loader-circle.svg"
                        } else {
                            "icons/refresh-cw.svg"
                        }))
                        .tooltip(tip.clone())
                        .accessibility_label(self.refresh["label"].as_str().unwrap_or_default().to_owned())
                        .disabled(self.loading)
                        .on_click(cx.listener(|gallery, _, _, cx| gallery.reload(cx))),
                )
            });
        let mut panel = div()
            .id("gallery")
            .test_support()
            .w(px(CELL_W * columns as f32 + 8.))
            .on_key_down(cx.listener(|gallery, event: &KeyDownEvent, _, cx| {
                if gallery.key(&event.keystroke, cx) {
                    cx.stop_propagation();
                }
            }))
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(header);
        if let Some(err) = &self.error {
            panel = panel.child(super::notice::error(err, cx));
            if self.items.is_empty() {
                return panel.into_any_element();
            }
        }
        // Loading, failed or empty, said in place of the grid (what is known still shows).
        let status = self.spec["status"].as_str().filter(|_| self.items.is_empty());
        if let Some(status) = status {
            panel = panel.child(
                div()
                    .h(px(CELL_H * 2.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(SPACE_MD))
                    .text_center()
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .text_color(theme.muted_foreground)
                    .child(status.to_owned()),
            );
            return panel.into_any_element();
        }
        // "Any" leads the grid, unless a search is narrowing it.
        let any = self.any(cx);
        let count = any + self.shown.len();
        if count == 0 {
            let empty_msg = self.spec["empty"].as_str().unwrap_or_default().to_owned();
            return panel
                .child(
                    div()
                        .id(SharedString::from(format!("{}-empty", self.id)))
                        .test_support()
                        .aria_label(empty_msg.clone())
                        .h(px(CELL_H * 2.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(FONT_CAPTION))
                        .line_height(px(LINE_CAPTION))
                        .text_color(theme.muted_foreground)
                        .child(empty_msg),
                )
                .into_any_element();
        }
        let rows = count.div_ceil(columns);
        let list = uniform_list(
            "gallery-rows",
            rows,
            cx.processor(move |gallery, range: Range<usize>, _, cx| {
                let live_count = any + gallery.shown.len();
                for at in range.clone().flat_map(|row| row * columns..(row + 1) * columns) {
                    if let Some(item) = at
                        .checked_sub(any)
                        .and_then(|at| gallery.shown.get(at))
                        .and_then(|&index| gallery.items.get(index))
                    {
                        let url = item.picture.clone();
                        gallery.images.want(&url);
                    }
                }
                gallery.images.ask();
                range
                    .map(|row| {
                        let mut line = div().h(px(CELL_H)).flex();
                        for at in row * columns..((row + 1) * columns).min(live_count) {
                            let cell = if at < any {
                                let icon = Icon::empty()
                                    .path(gallery.icon())
                                    .size(px(PICTURE * 0.6))
                                    .text_color(cx.theme().muted_foreground)
                                    .into_any_element();
                                gallery.cell(
                                    at,
                                    String::new(),
                                    icon,
                                    gallery.spec["any"].as_str().unwrap_or_default().to_owned(),
                                    None,
                                    gallery.spec["anyTip"].as_str().unwrap_or_default().to_owned(),
                                    cx,
                                )
                            } else {
                                let Some(item) = at
                                    .checked_sub(any)
                                    .and_then(|i| gallery.shown.get(i))
                                    .and_then(|&idx| gallery.items.get(idx))
                                else {
                                    continue;
                                };
                                let (id, label, tip) = (item.id.clone(), item.label.clone(), item.tip.clone());
                                let picture = gallery.picture(&item.picture, PICTURE, cx);
                                let detail = (!item.detail.is_empty()).then(|| gallery.detail(&item.detail, true, cx));
                                gallery.cell(at, id, picture, label, detail, tip, cx)
                            };
                            line = line.child(cell);
                        }
                        line.into_any_element()
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .h(px(CELL_H * (rows.min(4) as f32)));
        panel.child(list).into_any_element()
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::Gallery;
    use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
    use gpui_kit::{
        div, px, size, AppContext, Bounds, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext, Window,
        WindowBounds, WindowOptions,
    };
    use serde_json::json;

    struct GalleryHost(Entity<Gallery>);
    impl Render for GalleryHost {
        fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .p_4()
                .child(Gallery::field(&self.0, "Gift".into(), false, cx))
        }
    }

    #[gpui_kit::test]
    fn gallery_search_filters_items_hides_any_shows_empty_and_picks_filtered_id(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let field = json!({
            "key": "gift",
            "value": "",
            "gallery": {
                "any": "Any gift",
                "anyTip": "Match any gift",
                "search": "Search gifts",
                "empty": "No matching gifts."
            },
            "choices": [
                {"id": "g-heart", "label": "Heart", "detail": "1"},
                {"id": "g-rose", "label": "Rose", "detail": "5"},
                {"id": "g-panda", "label": "Panda", "detail": "10"}
            ]
        });
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<Gallery>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let s = slot.clone();
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(640.), px(640.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let gallery = cx.new(|cx| Gallery::new(&field, "gift".into(), window, cx));
                    *s.borrow_mut() = Some(gallery.clone());
                    cx.new(|_| GalleryHost(gallery))
                },
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let gallery = slot.borrow().clone().expect("gallery created");

        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let trigger = window.find_by_label("Gift").bounds();
            window.pointer_down(trigger.center(), gpui_kit::MouseButton::Left, cx);
            window.pointer_up(trigger.center(), gpui_kit::MouseButton::Left, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(gallery.read(cx).shown, vec![0, 1, 2]);
            assert!(window.try_find_by_label("Any gift").is_some());

            // Non-matching search displays the empty message and hides "Any gift".
            window.input("zzz", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(gallery.read(cx).shown.is_empty());
            assert!(window.try_find_by_label("Any gift").is_none());
            assert!(window.try_find_by_label("No matching gifts.").is_some());

            // Replace search with "rose" -> only Rose (index 1) remains and clicking it selects "g-rose".
            window.key_down("ctrl-a", false, cx);
            window.key_up("ctrl-a", cx);
            window.input("rose", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(gallery.read(cx).shown, vec![1]);
            assert!(window.try_find_by_label("Any gift").is_none());
            let rose = window.find_by_label("Rose").bounds();
            window.pointer_down(rose.center(), gpui_kit::MouseButton::Left, cx);
            window.pointer_up(rose.center(), gpui_kit::MouseButton::Left, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(gallery.read(cx).selected, "g-rose");

            // A failed reload keeps existing items and surfaces the error instead of swallowing it.
            gallery.update(cx, |gallery, cx| {
                gallery.set_choices(&json!({"status": "error", "error": "catalog offline"}), cx);
            });
            assert!(gallery.read(cx).error.is_some());
            assert_eq!(gallery.read(cx).items.len(), 3);

            // A successful reload clears the error and replaces choices.
            gallery.update(cx, |gallery, cx| {
                gallery.set_choices(
                    &json!({
                        "choices": [
                            {"id": "g-rose", "label": "Rose", "picture": "https://example.com/rose.png", "detail": "5"}
                        ]
                    }),
                    cx,
                );
            });
            assert!(gallery.read(cx).error.is_none());
            assert_eq!(gallery.read(cx).items.len(), 1);
            window.render_frame(cx);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn in_a_narrow_window_the_grid_fits_and_the_keys_pick_a_gift(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let field = json!({
            "key": "gift",
            "value": "",
            "gallery": {"any": "Any gift", "search": "Search gifts", "empty": "No matching gifts."},
            "choices": [
                {"id": "g-heart", "label": "Heart", "detail": "1"},
                {"id": "g-rose", "label": "Rose", "detail": "5"},
                {"id": "g-panda", "label": "Panda", "detail": "10"},
                {"id": "g-lion", "label": "Lion", "detail": "29999"},
                {"id": "g-star", "label": "Star", "detail": "99"},
                {"id": "g-cap", "label": "Cap", "detail": "99"},
                {"id": "g-galaxy", "label": "Galaxy", "detail": "1000"}
            ]
        });
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<Gallery>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let s = slot.clone();
        let width = 420.;
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(width), px(640.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let gallery = cx.new(|cx| Gallery::new(&field, "gift".into(), window, cx));
                    *s.borrow_mut() = Some(gallery.clone());
                    cx.new(|_| GalleryHost(gallery))
                },
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let gallery = slot.borrow().clone().expect("gallery created");
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let trigger = window.find_by_label("Gift").bounds();
            window.pointer_down(trigger.center(), gpui_kit::MouseButton::Left, cx);
            window.pointer_up(trigger.center(), gpui_kit::MouseButton::Left, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let panel = window.find("gallery").bounds();
            assert!(
                panel.left() >= px(0.) && panel.right() <= px(width),
                "{panel:?} inside a {width}px window"
            );
            assert!(gallery.read(cx).columns < super::COLUMNS);
            // Down from the search goes to the first cell ("any"), Right to the next gift.
            window.key_down("down", false, cx);
            window.key_down("right", false, cx);
            window.key_down("enter", false, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(gallery.read(cx).selected, "g-heart");
            let trigger = window.find_by_label("Gift").bounds();
            window.pointer_down(trigger.center(), gpui_kit::MouseButton::Left, cx);
            window.pointer_up(trigger.center(), gpui_kit::MouseButton::Left, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            window.input("rose", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(gallery.read(cx).shown, vec![1]);
            window.key_down("down", false, cx);
            window.key_down("enter", false, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| assert_eq!(gallery.read(cx).selected, "g-rose"));
    }
}
