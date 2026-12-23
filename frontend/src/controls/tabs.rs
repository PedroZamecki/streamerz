//! A page's "Show" selector: the core lists the tables a page can show (`tabs`), one is drawn at a time.
use crate::theme;
use gpui_kit::component::{
    tab::{Tab, TabBar},
    ActiveTheme, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

/// The kinds of the tabs, in order (one for each option, empty for an option without an id, so the
/// n-th kind is the n-th tab's), and the one selected.
pub fn kinds(tabs: &Value) -> (Vec<String>, usize) {
    let kinds: Vec<String> = tabs["options"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|option| option["id"].as_str().unwrap_or_default().to_owned())
        .collect();
    let selected = kinds
        .iter()
        .position(|kind| !kind.is_empty() && tabs["selected"] == kind.as_str())
        .unwrap_or(0);
    (kinds, selected)
}

/// About how wide the label and the segmented bar are on one line: a page puts the bar in its toolbar
/// when this and the rest of the toolbar fit.
pub fn inline_width(tabs: &Value) -> f32 {
    if tabs["groups"].is_array() {
        return f32::MAX;
    }
    let bar: f32 = tabs["options"].as_array().into_iter().flatten().map(option_width).sum();
    label_width(tabs) + bar
}

/// The "Show:" label and the gap after it.
fn label_width(tabs: &Value) -> f32 {
    tabs["label"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map_or(0., |s| s.chars().count() as f32 * 7.4 + theme::SPACE_SM)
}

fn option_width(option: &Value) -> f32 {
    28. + option["label"].as_str().unwrap_or_default().chars().count() as f32 * 7.4
}

/// Options in groups (a platform and its sections): the groups as one bar, and the sections of the
/// chosen group as another. Picking a group picks its first section.
fn grouped(tabs: &Value) -> Option<(Value, Value)> {
    let options = tabs["options"].as_array()?;
    let (kinds, selected) = kinds(tabs);
    let chosen = &options.get(selected)?["group"];
    let mut groups = Vec::new();
    let mut current = Value::Null;
    for group in tabs["groups"].as_array()? {
        let Some(first) = options.iter().find(|option| option["group"] == group["id"]) else {
            continue;
        };
        let mut head = group.clone();
        head["id"] = first["id"].clone();
        if group["id"] == *chosen {
            // Pressing the group already open keeps the section open in it.
            head["id"] = kinds[selected].as_str().into();
            current = head["id"].clone();
        }
        groups.push(head);
    }
    let mut top = tabs.clone();
    top["groups"] = Value::Null;
    top["options"] = groups.into();
    top["selected"] = current;
    let mut sections = tabs.clone();
    sections["groups"] = Value::Null;
    sections["label"] = "".into();
    sections["options"] = options
        .iter()
        .filter(|option| option["group"] == *chosen)
        .cloned()
        .collect::<Vec<_>>()
        .into();
    sections["selected"] = kinds[selected].as_str().into();
    Some((top, sections))
}

/// A page's tabs: one bar, or two when the options are in groups.
pub fn bar(
    tabs: &Value,
    window: &Window,
    cx: &App,
    select: impl Fn(String, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let Some((groups, sections)) = grouped(tabs) else {
        return row(tabs, window, cx, select).into_any_element();
    };
    let select = std::rc::Rc::new(select);
    let pick = select.clone();
    let several = sections["options"].as_array().is_some_and(|options| options.len() > 1);
    div()
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_SM))
        .w_full()
        .min_w_0()
        .child(
            div()
                .id("page-tab-groups")
                .child(row(&groups, window, cx, move |kind, window, cx| pick(kind, window, cx))),
        )
        .when(several, |el| {
            el.child(
                div()
                    .id("page-tab-sections")
                    .child(row(&sections, window, cx, move |kind, window, cx| {
                        select(kind, window, cx)
                    })),
            )
        })
        .into_any_element()
}

/// The label and a segmented bar (or unified wrapping tray when many options wrap); `select` gets the kind that was picked.
fn row(
    tabs: &Value,
    window: &Window,
    cx: &App,
    select: impl Fn(String, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (kinds, selected) = kinds(tabs);
    let options = tabs["options"].as_array().map_or(&[][..], Vec::as_slice);
    let select = std::rc::Rc::new(select);
    // Reserve the sidebar, page insets and the inline "Show:" label beside the segmented bar.
    let viewport = f32::from(window.viewport_size().width);
    let label_w = label_width(tabs);
    let room = (viewport - if viewport < 700. { 96. } else { 230. } - label_w).max(150.);
    let workspace = label_w == 0. && tabs["availableWidth"].is_number();
    let room = tabs["availableWidth"]
        .as_f64()
        .map_or(room, |width| width as f32 - label_w - 6.);
    let mut widths: Vec<_> = options
        .iter()
        .map(|o| {
            if !workspace {
                return option_width(o);
            }
            let text = SharedString::from(o["label"].as_str().unwrap_or_default().to_owned());
            let run = window.text_style().to_run(text.len());
            let measured = window
                .text_system()
                .shape_line(text, px(theme::FONT_CAPTION), &[run], None);
            f32::from(measured.width).ceil() + 24. + if o["state"].is_object() { 20. } else { 0. }
        })
        .collect();
    let brands = options
        .iter()
        .filter(|o| o["brand"].is_string() || o["icon"].is_string())
        .count();
    let logos = widths.iter().sum::<f32>() + 20. * brands as f32 <= room;
    if logos {
        for (o, width) in options.iter().zip(&mut widths) {
            if o["brand"].is_string() || o["icon"].is_string() {
                *width += 20.
            }
        }
    }
    let ranges = wrap_ranges(&widths, room);
    let control = if ranges.len() <= 1 && !workspace && brands == 0 {
        let callback = select.clone();
        let kinds = kinds.clone();
        div()
            .h(px(theme::CONTROL_HEIGHT))
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(
                TabBar::new("page-tabs-0")
                    .segmented()
                    .small()
                    .selected_index(if selected < options.len() { selected } else { usize::MAX })
                    .children(options.iter().map(|option| {
                        let label = option["label"].as_str().unwrap_or_default().to_owned();
                        Tab::new().aria_label(label.clone()).label(label)
                    }))
                    .on_click(move |index, window, cx| {
                        if let Some(kind) = kinds.get(*index).filter(|kind| !kind.is_empty()) {
                            callback(kind.clone(), window, cx);
                        }
                    }),
            )
            .into_any_element()
    } else {
        let mut tray = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(theme::SPACE_XS))
            // A segmented control's own inner padding: its height is the 28 of a button when on one line.
            .p(px(2.))
            .when(ranges.len() > 1, |tray| tray.w_full())
            .min_w_0()
            .rounded(px(8.))
            .bg(cx.theme().sidebar)
            .border_1()
            .border_color(cx.theme().border);
        for range in &ranges {
            let mut row = div().flex().items_center().gap(px(theme::SPACE_XS));
            for index in range.clone() {
                let option = &options[index];
                let label = option["label"].as_str().unwrap_or_default().to_owned();
                let active = index == selected;
                let callback = select.clone();
                let kind = kinds.get(index).cloned().unwrap_or_default();
                let state = &option["state"];
                let tip = state["text"]
                    .as_str()
                    .map_or_else(|| label.clone(), |text| format!("{label}, {text}"));
                let keys = select.clone();
                let destinations = kinds.clone();
                row = row.child(
                    div()
                        .id(("page-tab", index))
                        .test_support()
                        .role(Role::Tab)
                        .aria_label(tip.clone())
                        .tooltip(super::tip::tip(tip, true))
                        .tab_index(0)
                        .gap(px(theme::SPACE_XS))
                        .on_key_down(move |event, window, cx| {
                            let next = match event.keystroke.key.as_str() {
                                "right" | "down" => (index + 1) % destinations.len(),
                                "left" | "up" => (index + destinations.len() - 1) % destinations.len(),
                                "home" => 0,
                                "end" => destinations.len() - 1,
                                "enter" | "space" => index,
                                _ => return,
                            };
                            keys(destinations[next].clone(), window, cx);
                            cx.stop_propagation();
                        })
                        .cursor_pointer()
                        .h(px(theme::CONTROL_HEIGHT - 6.))
                        .flex()
                        .items_center()
                        .px(px(theme::SPACE_SM))
                        .rounded(px(6.))
                        .text_size(px(theme::FONT_CAPTION))
                        .line_height(px(theme::LINE_CAPTION))
                        .when(active, |pill| {
                            pill.bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::strong(cx))
                        })
                        .when(!active, |pill| {
                            pill.border_1()
                                .border_color(gpui_kit::transparent_black())
                                .text_color(theme::quiet(cx))
                                .hover(|el| el.bg(cx.theme().muted).text_color(cx.theme().foreground))
                        })
                        .when_some(option["brand"].as_str().filter(|_| logos), |pill, brand| {
                            pill.child(super::body::brand_logo(("tab-brand", index), brand, px(16.), cx))
                        })
                        .when_some(option["icon"].as_str().filter(|_| logos), |pill, icon| {
                            pill.child(
                                gpui_kit::component::Icon::empty()
                                    .path(format!("icons/{icon}.svg"))
                                    .size(px(16.)),
                            )
                        })
                        .child(label)
                        .when_some(state["health"].as_str(), |pill, health| {
                            let (icon, color) = super::health::appearance(health, cx);
                            pill.child(
                                div().flex().text_color(color).child(
                                    gpui_kit::component::Icon::empty()
                                        .path(format!("icons/{icon}.svg"))
                                        .size(px(16.)),
                                ),
                            )
                        })
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            if !kind.is_empty() {
                                callback(kind.clone(), window, cx);
                            }
                        }),
                );
            }
            tray = tray.child(row);
        }
        tray.flex_col().items_start().into_any_element()
    };
    let label = div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(px(theme::FONT_CAPTION))
        .line_height(px(theme::LINE_CAPTION))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::quiet(cx))
        .child(tabs["label"].as_str().unwrap_or_default().to_owned());
    // One line: the label then the bar, a toolbar's height. Many options wrap in a tray under the label.
    if ranges.len() <= 1 {
        div()
            .flex()
            .items_center()
            .gap(px(theme::SPACE_SM))
            .min_w_0()
            .flex_shrink_0()
            .when(label_w > 0., |line| line.child(label))
            .child(control)
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(theme::SPACE_XS))
            .min_w_0()
            .w_full()
            .when(label_w > 0., |line| line.child(label))
            .child(control)
    }
}

fn wrap_ranges(widths: &[f32], room: f32) -> Vec<std::ops::Range<usize>> {
    let mut chunks = Vec::new();
    let mut start = 0;
    let mut used = 0.;
    for (index, width) in widths.iter().enumerate() {
        if index > start && used + width > room {
            chunks.push(start..index);
            start = index;
            used = 0.;
        }
        used += width;
    }
    if start < widths.len() {
        chunks.push(start..widths.len());
    }
    if chunks.len() == 2 && chunks[0].len() > chunks[1].len() + 1 {
        let mid = widths.len().div_ceil(2);
        if widths[mid..].iter().sum::<f32>() <= room {
            return vec![0..mid, mid..widths.len()];
        }
    }
    chunks
}

#[cfg(test)]
mod tests {
    // Moderation showed its seventeen sections as one wall of tabs.
    #[test]
    fn grouped_tabs_show_the_platforms_and_only_the_chosen_ones_sections() {
        let tabs = serde_json::json!({"label": "Show:", "selected": "k2",
            "groups": [{"id": "twitch", "label": "Twitch"}, {"id": "kick", "label": "Kick"}, {"id": "none", "label": "None"}],
            "options": [{"id": "t1", "group": "twitch", "label": "Bans"}, {"id": "k1", "group": "kick", "label": "Bans"},
                {"id": "t2", "group": "twitch", "label": "Terms"}, {"id": "k2", "group": "kick", "label": "Activity"}]});
        let (groups, sections) = super::grouped(&tabs).unwrap();
        assert_eq!(super::kinds(&groups), (vec!["t1".into(), "k2".into()], 1));
        assert_eq!(super::kinds(&sections), (vec!["k1".into(), "k2".into()], 1));
        assert!(super::grouped(&serde_json::json!({"options": [{"id": "a"}]})).is_none());
    }

    #[test]
    fn long_translated_tabs_wrap_without_hiding_the_last_view() {
        assert_eq!(super::wrap_ranges(&[95., 160., 120.], 280.), vec![0..2, 2..3]);
        assert_eq!(super::wrap_ranges(&[500., 100.], 200.), vec![0..1, 1..2]);
        assert!(super::wrap_ranges(&[], 200.).is_empty());
    }

    #[test]
    fn each_tab_keeps_its_own_kind_when_one_has_no_id() {
        let tabs = serde_json::json!({"selected": "b", "options": [
            {"id": "a", "label": "A"}, {"label": "Broken"}, {"id": "b", "label": "B"}
        ]});
        assert_eq!(super::kinds(&tabs), (vec!["a".into(), String::new(), "b".into()], 2));
        let none = serde_json::json!({"selected": "", "options": [{"label": "Broken"}, {"id": "a"}]});
        assert_eq!(super::kinds(&none).1, 0);
        assert_eq!(super::kinds(&serde_json::json!({})), (Vec::new(), 0));
    }

    #[test]
    fn the_inline_width_counts_the_label_and_every_option() {
        let tabs = serde_json::json!({"label": "Show:", "options": [{"label": "Playing"}, {"label": "Board"}]});
        let expected = 5. * 7.4 + crate::theme::SPACE_SM + (28. + 7. * 7.4) + (28. + 5. * 7.4);
        assert!((super::inline_width(&tabs) - expected).abs() < 0.01);
    }

    #[test]
    fn six_sounds_tabs_wrap_at_narrow_540px_width() {
        let tabs = serde_json::json!({
            "label": "Show:",
            "selected": "sounds_playing",
            "options": [
                {"id": "sounds_playing", "label": "Playing"},
                {"id": "sounds_library", "label": "Library"},
                {"id": "sounds_board", "label": "Board"},
                {"id": "sounds_voices", "label": "Voices"},
                {"id": "sounds_voice_catalog", "label": "Find voices"},
                {"id": "sounds_output", "label": "Output"},
            ]
        });
        let label_w = "Show:".chars().count() as f32 * 7.4 + crate::theme::SPACE_SM;
        let room = (540. - 96. - label_w).max(150.);
        let widths: Vec<_> = tabs["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(super::option_width)
            .collect();
        assert!(super::wrap_ranges(&widths, room).len() > 1);
    }
}
