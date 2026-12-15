//! The navigation at the left of the window: its own view, so the page's frames don't draw it again
//! (it changes only with the page chosen, the fold button and the window's width).
use crate::app::{Frontend, IS_DEV};
use crate::{i18n::tr, theme};
use gpui_kit::base::Selectable;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    scroll::ScrollableElement,
    ActiveTheme, Disableable, Icon, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

pub(crate) const ICON_SIZE: f32 = 16.;

pub struct Sidebar {
    pub owner: WeakEntity<Frontend>,
    pub navigation: Value,
    pub version: String,
    pub selected: String,
    pub folded: bool,
    /// The window is too narrow for the full navigation (told by the window: a cached view isn't drawn
    /// again for a width that doesn't change its own).
    pub small: bool,
    /// Page already selected on mouse-down, so the matching mouse-up `on_click` skips a duplicate read.
    pub pressed: Option<String>,
    /// The assistant is on: the Ask AI button shows above the footer (nothing of it otherwise).
    pub assistant: bool,
    /// Its drawer is open.
    pub drawer_open: bool,
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let small = self.small;
        let narrow = small || self.folded;
        let mut navigation = div()
            .id("navigation")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_0()
            .overflow_y_scrollbar();
        // Fixed above the list: it stays in view while the pages scroll.
        let fold_button = div().flex().flex_shrink_0().child(
            Button::new("fold")
                .text_color(theme::nav_foreground(cx))
                .small()
                .ghost()
                .w(px(theme::CONTROL_HEIGHT))
                .h(px(theme::CONTROL_HEIGHT))
                .px(px(0.))
                .child(
                    Icon::empty()
                        .path(if narrow {
                            "icons/panel-left-open.svg"
                        } else {
                            "icons/panel-left-close.svg"
                        })
                        .size(px(ICON_SIZE)),
                )
                .accessibility_label(if narrow { tr("nav.unfold") } else { tr("nav.fold") })
                .tooltip(if narrow { tr("nav.unfold") } else { tr("nav.fold") })
                .disabled(small)
                .on_click(cx.listener(|this: &mut Sidebar, _, _, cx| {
                    this.folded = !this.folded;
                    cx.notify();
                    let folded = this.folded;
                    if let Some(owner) = this.owner.upgrade() {
                        owner.update(cx, |owner, cx| {
                            owner.folded = folded;
                            cx.notify();
                        });
                    }
                })),
        );
        // The workspace: everything, or only what moderating a chat needs (it has no Actions page).
        let moderating = !self
            .navigation
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|section| section["pages"].as_array().into_iter().flatten())
            .any(|page| page["id"] == "Actions");
        let workspace_tip = if moderating {
            tr("nav.workspace.all")
        } else {
            tr("nav.workspace.moderation")
        };
        // Follow the page icons' centerline when folded, and their left icon column when open.
        let fold_button = fold_button.map(|row| {
            if narrow {
                row.flex_col().items_center()
            } else {
                let inset = theme::SPACE_MD - (theme::CONTROL_HEIGHT - ICON_SIZE) / 2.;
                row.pl(px(inset)).justify_between()
            }
        });
        let fold_button = fold_button.child(
            Button::new("workspace")
                .text_color(theme::nav_foreground(cx))
                .small()
                .ghost()
                .w(px(theme::CONTROL_HEIGHT))
                .h(px(theme::CONTROL_HEIGHT))
                .px(px(0.))
                .selected(moderating)
                .child(Icon::empty().path("icons/shield.svg").size(px(ICON_SIZE)))
                .accessibility_label(workspace_tip)
                .tooltip(workspace_tip)
                .on_click(move |_, _, _| {
                    crate::send(
                        serde_json::json!({"request": "StreamerzCoreSetting", "domain": "settings",
                            "key": "workspace", "value": u64::from(!moderating), "id": "workspace:set"}),
                    );
                }),
        );
        let selected_bg = theme::nav_selected_bg(cx);
        for (group, section) in self.navigation.as_array().into_iter().flatten().enumerate() {
            navigation = navigation.child(if narrow {
                // Folded: a line above each group in place of its label (the first one too).
                div()
                    .flex()
                    .justify_center()
                    .py(px(theme::SPACE_SM))
                    .child(div().w(px(24.)).h(px(1.)).bg(theme::nav_divider(cx)))
            } else {
                div()
                    .px(px(theme::SPACE_MD))
                    .pt(px(if group == 0 { theme::SPACE_XS } else { theme::SPACE_MD }))
                    .pb(px(theme::SPACE_XS))
                    .text_size(px(theme::FONT_MICRO))
                    .line_height(px(theme::LINE_MICRO))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::quiet(cx))
                    .child(section["label"].as_str().unwrap_or_default().to_uppercase())
            });
            for page in section["pages"].as_array().into_iter().flatten() {
                let id = page["id"].as_str().unwrap_or_default().to_owned();
                let selected = self.selected == id;
                let label = page["label"].as_str().unwrap_or_default().to_owned();
                let pressed = id.clone();
                navigation = navigation.child(
                    div()
                        .w_full()
                        // Chosen as the button goes down, like tabs: a click is held for a tenth of a second
                        // or more, and the page is read and shown meanwhile (the click itself, and the
                        // keyboard, choose it again, which does nothing).
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this: &mut Sidebar, _, window, cx| {
                                this.pressed = Some(pressed.clone());
                                if let Some(owner) = this.owner.upgrade() {
                                    owner.update(cx, |owner, cx| owner.select(&pressed, window, cx));
                                }
                            }),
                        )
                        .child(
                            Button::new(SharedString::from(id.clone()))
                                .small()
                                .h(px(theme::NAV_ITEM_HEIGHT))
                                .px(px(if narrow { 0. } else { theme::SPACE_MD }))
                                .w_full()
                                .ghost()
                                .when(selected, |button| button.bg(selected_bg).font_weight(FontWeight::BOLD))
                                .justify_start()
                                .accessibility_label(label.clone())
                                .tooltip(label.clone())
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .when(narrow, |row| row.justify_center())
                                        .gap(px(theme::SPACE_SM))
                                        .text_size(px(theme::FONT_BODY))
                                        .line_height(px(theme::LINE_BODY))
                                        .text_color(if selected {
                                            cx.theme().foreground
                                        } else {
                                            theme::nav_foreground(cx)
                                        })
                                        .when(selected, |row| row.font_weight(FontWeight::BOLD))
                                        .child(
                                            Icon::empty()
                                                .path(format!(
                                                    "icons/{}.svg",
                                                    page["icon"].as_str().unwrap_or_default()
                                                ))
                                                .size(px(ICON_SIZE)),
                                        )
                                        .when(!narrow, |row| {
                                            row.min_w_0().child(div().min_w_0().truncate().child(label))
                                        }),
                                )
                                .selected(selected)
                                .on_click(cx.listener(move |this: &mut Sidebar, _, window, cx| {
                                    if this.pressed.take().as_deref() == Some(id.as_str()) {
                                        return;
                                    }
                                    if let Some(owner) = this.owner.upgrade() {
                                        owner.update(cx, |owner, cx| owner.select(&id, window, cx));
                                    }
                                })),
                        ),
                );
            }
        }
        let ask = self.assistant.then(|| {
            let label = tr("ai.ask");
            div().flex_shrink_0().py(px(theme::SPACE_XS)).child(
                Button::new("ask-ai")
                    .small()
                    .h(px(theme::CONTROL_HEIGHT))
                    .w_full()
                    .ghost()
                    .selected(self.drawer_open)
                    .when(narrow, |button| button.px(px(0.)))
                    .accessibility_label(label)
                    .tooltip(tr("ai.ask_tooltip"))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .when(narrow, |row| row.justify_center())
                            .gap(px(theme::SPACE_SM))
                            .text_size(px(theme::FONT_BODY))
                            .text_color(theme::nav_foreground(cx))
                            .child(Icon::empty().path("icons/sparkles.svg").size(px(ICON_SIZE)))
                            .when(!narrow, |row| row.child(div().min_w_0().truncate().child(label))),
                    )
                    .on_click(cx.listener(|this: &mut Sidebar, _, window, cx| {
                        if let Some(owner) = this.owner.upgrade() {
                            owner.update(cx, |owner, cx| owner.toggle_assistant(window, cx));
                        }
                    })),
            )
        });
        let (name, version) = self.version.split_once(' ').unwrap_or((self.version.as_str(), ""));
        let footer = div()
            .id("about")
            .flex()
            .items_center()
            .gap(px(theme::SPACE_SM))
            .flex_shrink_0()
            .py(px(theme::SPACE_XS))
            .when(narrow, |footer| footer.justify_center())
            .border_t_1()
            .border_color(theme::nav_divider(cx))
            .child(
                // The logo of the look: the dark one on the dark theme; a development
                // build has its own (the tray's), so it is never taken for the installed app.
                img(if IS_DEV {
                    "brands/streamerz-dev.svg"
                } else if cx.theme().is_dark() {
                    "brands/streamerz-dark.svg"
                } else {
                    "brands/streamerz.svg"
                })
                .id("sidebar-logo")
                .size(px(24.))
                .flex_shrink_0(),
            )
            .when(!narrow, |footer| {
                footer.child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(theme::FONT_BODY))
                                .line_height(px(theme::LINE_BODY))
                                .child(name.to_owned()),
                        )
                        .child({
                            let ver = version.to_owned();
                            let ver_tip = ver.clone();
                            div()
                                .id("app-version")
                                .text_size(px(theme::FONT_CAPTION))
                                .line_height(px(theme::LINE_CAPTION))
                                .text_color(theme::quiet(cx))
                                .truncate()
                                .child(ver)
                                .when(!ver_tip.is_empty(), |el| {
                                    el.tooltip(move |window, cx| {
                                        gpui_kit::component::tooltip::Tooltip::new(ver_tip.clone()).build(window, cx)
                                    })
                                })
                        }),
                )
            });
        div()
            .flex()
            .flex_col()
            .w(px(crate::app::sidebar_width(
                f32::from(window.viewport_size().width),
                self.folded,
            )))
            .flex_shrink_0()
            .h_full()
            .px(px(theme::SPACE_SM))
            .pt(px(theme::SPACE_SM))
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(theme::sidebar_border(cx))
            .child(fold_button)
            .child(navigation)
            .children(ask)
            .child(footer)
    }
}
