//! A section of pictures to press (`"tiles"`): the looks of the face filters. Each one is a button with its name
//! under its picture, marked while it is on, with its actions in the right-click menu too.

use super::sections::Sections;
use crate::theme::{FONT_CAPTION, LINE_CAPTION, SPACE_SM, SPACE_XS};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    ActiveTheme as _, Icon, Selectable as _, WindowExt as _,
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::{json, Value};

const PICTURE: f32 = 88.;

impl Sections {
    pub(super) fn tiles(&self, tiles: &[Value], section: usize, cx: &mut Context<Self>) -> AnyElement {
        // Room for the ring around the one with the keyboard.
        let mut grid = div().flex().flex_wrap().gap(px(SPACE_SM)).w_full().px(px(3.));
        for (index, tile) in tiles.iter().enumerate() {
            let label = tile["label"].as_str().unwrap_or_default().to_owned();
            let path = tile["picture"].as_str().unwrap_or_default().to_owned();
            let on = tile["on"] == true;
            let tone = super::body::icon_tone(cx);
            let picture = if path.starts_with("faces/") {
                img(SharedString::from(path))
            } else {
                img(std::path::PathBuf::from(path))
            }
            .size(px(PICTURE))
            .rounded(px(6.))
            .object_fit(ObjectFit::Cover)
            .with_fallback(move || {
                div()
                    .size(px(PICTURE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::empty().path("icons/scan-face.svg").size(px(28.)).text_color(tone))
                    .into_any_element()
            });
            let spec = json!({"id": tile["id"]});
            let button = Button::new(("tile", (section << 16) + index))
                .ghost()
                .selected(on)
                .w(px(PICTURE + 2. * SPACE_SM))
                .h(px(PICTURE + LINE_CAPTION + 3. * SPACE_SM))
                .p(px(SPACE_SM))
                .border_1()
                .border_color(if on { cx.theme().primary } else { cx.theme().transparent })
                .accessibility_label(label.clone())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(SPACE_XS))
                        .w(px(PICTURE))
                        .child(picture)
                        .child(
                            div()
                                .w_full()
                                .text_center()
                                .truncate()
                                .text_size(px(FONT_CAPTION))
                                .line_height(px(LINE_CAPTION))
                                .child(label),
                        ),
                )
                .on_click(cx.listener(move |sections, _, window, cx| sections.press(spec.clone(), window, cx)));
            let name = format!("tile-{}", tile["id"].as_str().unwrap_or_default());
            let mut frame = div().id(SharedString::from(name.clone())).flex_shrink_0().child(button);
            if let Some(look) = tile["id"].as_str().and_then(|id| id.strip_prefix("try:")) {
                let look = look.to_owned();
                frame = frame.on_hover(cx.listener(move |s, over: &bool, window, cx| {
                    if !window.has_active_dialog(cx) {
                        s.hover_look(&look, *over, cx);
                    }
                }));
            }
            grid = grid.child(self.section_menu(frame, &name, tile, cx));
        }
        grid.into_any_element()
    }
}
