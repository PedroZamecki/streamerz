//! Fixed space for the artwork and both lines, even before the service answers.
use crate::{
    i18n::tr,
    theme::{FONT_BODY, FONT_CAPTION, LINE_BODY, LINE_CAPTION, SPACE_SM, SPACE_XS},
};
use gpui_kit::component::{
    menu::{ContextMenuExt, PopupMenuItem},
    ActiveTheme, Icon,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;
use std::{collections::HashMap, path::PathBuf};

pub(super) fn cards<'a>(
    line: &'a Value,
    images: &'a HashMap<String, PathBuf>,
    at: usize,
    cx: &'a App,
) -> impl Iterator<Item = AnyElement> + 'a {
    line["links"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(move |(i, link)| {
            let theme = cx.theme();
            let value = |key: &str| link[key].as_str().unwrap_or_default();
            let url = SharedString::from(value("url").to_owned());
            let to_open = url.clone();
            let site = value("site");
            let title = value("title");
            let by = value("by");
            let name = value("siteName");
            let square = matches!(site, "spotify" | "soundcloud");
            let mut detail = if title.is_empty() {
                value("url").to_owned()
            } else if by.is_empty() {
                name.to_owned()
            } else {
                format!("{name} / {by}")
            };
            let seconds = link["duration"].as_u64().unwrap_or_default();
            if seconds > 0 {
                detail.push_str(&format!(" / {}:{:02}", seconds / 60, seconds % 60));
            }
            let mut artwork = div()
                .flex_shrink_0()
                .w(px(if square { 54. } else { 96. }))
                .h(px(54.))
                .rounded(theme.radius)
                .overflow_hidden()
                .bg(theme.muted)
                .when_some(
                    images.get(value("thumb")).filter(|file| !file.as_os_str().is_empty()),
                    |slot, file| slot.child(img(file.clone()).size_full().object_fit(ObjectFit::Cover)),
                );
            let logo = if site == "soundcloud" {
                Icon::empty().path("icons/music.svg").size_4().into_any_element()
            } else {
                img(format!("brands/{site}.svg"))
                    .size_4()
                    .flex_shrink_0()
                    .into_any_element()
            };
            let logo = if value("state") == "plain" {
                artwork = artwork.flex().items_center().justify_center().child(logo);
                None
            } else {
                Some(logo)
            };
            let hover = theme.muted;
            div()
                .id(("link-card", at * 2 + i))
                .aria_label(url.to_string())
                .test_support()
                .mt(px(SPACE_XS))
                .w_full()
                .max_w(px(420.))
                .min_w_0()
                .h(px(62.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .px(px(SPACE_XS))
                .rounded(theme.radius)
                .bg(theme.background)
                .hover(move |s| s.bg(hover))
                .cursor_pointer()
                .child(artwork)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_XS))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(FONT_BODY))
                                .line_height(px(LINE_BODY))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child(if title.is_empty() { name } else { title }.to_owned()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SPACE_XS))
                                .text_color(theme.muted_foreground)
                                .text_size(px(FONT_CAPTION))
                                .line_height(px(LINE_CAPTION))
                                .children(logo)
                                .child(div().min_w_0().truncate().child(detail)),
                        ),
                )
                .on_click(move |event, window, cx| super::markdown::open_link(&to_open, event, window, cx))
                .context_menu(move |menu, _, _| {
                    let open = url.clone();
                    let copy = url.clone();
                    menu.item(
                        PopupMenuItem::new(tr("chat.link_open"))
                            .icon(Icon::empty().path("icons/external-link.svg"))
                            .on_click(move |event, window, cx| super::markdown::open_link(&open, event, window, cx)),
                    )
                    .item(
                        PopupMenuItem::new(tr("chat.link_copy"))
                            .icon(Icon::empty().path("icons/copy.svg"))
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()))
                            }),
                    )
                })
                .into_any_element()
        })
}
