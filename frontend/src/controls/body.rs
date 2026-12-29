//! The inside of a button: a 14px icon in a quiet tone, then the label at 13px.
use gpui_kit::component::{button::Button, ActiveTheme, Icon};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

/// The icon tone of buttons (dimmer than their label).
pub fn icon_tone(cx: &App) -> Hsla {
    crate::theme::icon_tone(cx)
}

/// The icon colour of a button. A primary one takes its filled background's text colour: left to the
/// icon's own default it came out light grey on white, like a disabled control.
fn button_tone(primary: bool, cx: &App) -> Hsla {
    if primary {
        cx.theme().button_primary_foreground
    } else {
        icon_tone(cx)
    }
}

/// A button's inside: an icon in `tone` (the quiet icon tone, or a primary button's text colour), or in
/// the inherited colour with None. Put in a button with
/// `.child(...)`, not `.label(...)`, so the label keeps the page's 13px size.
fn body_in(icon: Option<&str>, label: Option<String>, tone: Option<Hsla>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(crate::theme::FONT_BODY))
        .when_some(icon, |body, icon| {
            let icon = Icon::empty().path(format!("icons/{icon}.svg")).size(px(14.));
            body.child(match tone {
                Some(tone) => icon.text_color(tone),
                None => icon,
            })
        })
        .when_some(label, |body, label| body.child(label))
}

/// Gives a button its inside (icon and label). Without a label it is a `CONTROL_HEIGHT` square with
/// no side padding: the toolkit keeps a label's padding inside a button with children and clips what
/// does not fit, so a fixed-width icon button showed only a sliver of its icon.
pub fn with_body(button: Button, icon: Option<&str>, label: Option<String>, cx: &App) -> Button {
    filled(button, icon, label, false, cx)
}

/// `with_body` for a button that may be primary: then its icon takes the button's text colour.
pub fn filled(button: Button, icon: Option<&str>, label: Option<String>, primary: bool, cx: &App) -> Button {
    let icon_only = label.is_none();
    let body = body_in(icon, label, Some(button_tone(primary, cx)));
    // Tests and dev builds see every inside its button cuts off (`clipped`); other builds have no probe.
    #[cfg(feature = "test-support")]
    let body = body.relative().child(probe(0.).absolute().size_full());
    button
        .when(icon_only, |button| {
            button.w(px(crate::theme::CONTROL_HEIGHT)).px(px(0.))
        })
        .child(body)
}

#[cfg(feature = "test-support")]
thread_local! {
    static CLIPPED: std::cell::RefCell<Vec<Bounds<Pixels>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Paints nothing: it notes its place when it is partly cut off sideways, or narrower than `needed`.
#[cfg(feature = "test-support")]
pub fn probe(needed: f32) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let seen = bounds.intersect(&window.content_mask().bounds);
            let shown = seen.size.width > px(0.) && seen.size.height > px(0.);
            let cut = seen.size.width + px(0.5) < bounds.size.width;
            if shown && (cut || f32::from(bounds.size.width) + 0.5 < needed) {
                CLIPPED.with(|clipped| clipped.borrow_mut().push(bounds));
            }
        },
    )
}

/// The buttons cut off, or too narrow for their words, in what was drawn since the last call.
#[cfg(feature = "test-support")]
pub fn clipped_bodies() -> Vec<Bounds<Pixels>> {
    CLIPPED.with(|clipped| std::mem::take(&mut *clipped.borrow_mut()))
}

/// Logos drawn in one light grey (the coding agents, OBS): they take the text's colour instead, so they
/// show on the light theme too. The test below keeps the list in step with assets/icons.
const ONE_COLOUR: [&str; 14] = [
    "antigravity",
    "auggie",
    "cline",
    "codex",
    "copilot",
    "cursor",
    "devin",
    "kimi",
    "kiro",
    "obsstudio",
    "opencode",
    "roocode",
    "windsurf",
    "zed",
];

/// A brand's logo (`assets/icons`), `size` square.
pub fn brand_logo(id: impl Into<ElementId>, name: &str, size: Pixels, cx: &App) -> AnyElement {
    let path = format!("brands/{name}.svg");
    if ONE_COLOUR.contains(&name) {
        div()
            .id(id)
            .size(size)
            .flex_shrink_0()
            .child(svg().path(path).size(size).text_color(cx.theme().foreground))
            .into_any_element()
    } else {
        img(path).id(id).size(size).flex_shrink_0().into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_primary_button_icon_reads_on_its_fill_in_both_themes(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::ActiveTheme;
        cx.update(|cx| {
            gpui_kit::init(cx);
            for dark in [true, false] {
                crate::theme::apply(dark, cx);
                let rgb = |c: gpui_kit::Hsla| {
                    let c = c.to_rgb();
                    [c.r, c.g, c.b]
                };
                let ratio = streamerz_common::color::contrast(
                    rgb(super::button_tone(true, cx)),
                    rgb(cx.theme().button_primary),
                );
                assert!(ratio >= 4.5, "dark {dark}: {ratio}");
            }
        });
    }

    #[test]
    fn every_light_grey_logo_follows_the_theme() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/icons");
        let mut grey: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter_map(|entry| {
                let text = std::fs::read_to_string(entry.path()).ok()?;
                let colours: std::collections::BTreeSet<String> = text
                    .match_indices('#')
                    .filter_map(|(at, _)| text.get(at + 1..at + 7))
                    .filter(|hex| hex.chars().all(|c| c.is_ascii_hexdigit()))
                    .map(str::to_ascii_uppercase)
                    .collect();
                (colours.len() == 1 && colours.contains("C8C8C8"))
                    .then(|| entry.path().file_stem()?.to_str().map(str::to_owned))
                    .flatten()
            })
            .collect();
        grey.sort();
        assert_eq!(grey, super::ONE_COLOUR);
    }
}
