//! The grid of equal buttons under a list or tree: as many columns as its longest label leaves room for,
//! on more lines when needed, and icons alone (named on hover) when words would take too many. A label
//! is never cut, at any width or language (docs/UI.md, Lists and actions).
use crate::theme::SPACE_SM;
use gpui_kit::component::{button::Button, ActiveTheme};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

/// What a small button takes beside its label (its icon, their gap, the padding and the border), and a
/// little to spare.
const CHROME: f32 = 14. + 4. + 2. * 8. + 2. + 2.;
/// The least a button with only its icon takes.
const ICON: f32 = 34.;
/// The lines of words a grid may take before it folds to icons (more when its page asks for more).
const LINES: usize = 3;

/// The width a small button needs to show `label` whole beside its icon.
pub fn needed(label: &str, window: &Window, cx: &App) -> f32 {
    let run = TextRun {
        len: label.len(),
        font: font(cx.theme().font_family.clone()),
        color: black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    // The buttons' text is `text_sm`.
    let size = rems(0.875).to_pixels(window.rem_size());
    let line = window
        .text_system()
        .shape_line(SharedString::from(label.to_owned()), size, &[run], None);
    f32::from(line.width).ceil() + CHROME
}

/// How many cells of `width` fit on one line of `room`.
fn fit(room: f32, width: f32) -> usize {
    ((room + SPACE_SM) / (width + SPACE_SM)).floor().max(0.) as usize
}

/// The columns that hold `count` labels whole, the longest `longest` wide, at most `wanted`; None when only
/// icons do. A `room` of 0 isn't known yet.
fn columns(count: usize, wanted: usize, longest: f32, room: f32) -> Option<usize> {
    let wanted = wanted.clamp(1, count.max(1));
    if room <= 0. {
        return Some(wanted);
    }
    let fit = fit(room, longest);
    if fit >= wanted {
        return Some(wanted);
    }
    if fit == 0 || count.div_ceil(fit) > count.div_ceil(wanted).max(LINES) {
        return None;
    }
    // Even lines (6 as 3 and 3, not 5 and 1).
    Some(count.div_ceil(count.div_ceil(fit)))
}

/// One button of a grid: with its icon, state and press, but no words or tooltip, which the grid gives.
pub struct Cell {
    pub button: Button,
    pub label: String,
    /// What explains it, shown on hover with or without its words.
    pub tip: Option<String>,
}

/// The cells in lines of at most `wanted` across `room`, every one as wide as the others. `icons` folds
/// them whatever the room.
pub fn grid(cells: Vec<Cell>, wanted: usize, room: f32, icons: bool, window: &Window, cx: &App) -> Div {
    let count = cells.len();
    let widths: Vec<f32> = cells.iter().map(|cell| needed(&cell.label, window, cx)).collect();
    let longest = widths.iter().copied().fold(0., f32::max);
    let worded = (!icons).then(|| columns(count, wanted, longest, room)).flatten();
    let per_row = worded
        .unwrap_or_else(|| if room > 0. { fit(room, ICON) } else { count })
        .clamp(1, count.max(1));
    let mut column = div().flex().flex_col().gap(px(SPACE_SM)).w_full().flex_shrink_0();
    let mut cells = cells.into_iter().zip(widths).peekable();
    while cells.peek().is_some() {
        let mut line = div().flex().gap(px(SPACE_SM)).w_full();
        let mut used = 0;
        for (cell, width) in cells.by_ref().take(per_row) {
            used += 1;
            let tip = cell.tip.or_else(|| worded.is_none().then(|| cell.label.clone()));
            let button = cell
                .button
                .w_full()
                .when(worded.is_some(), |button| button.label(cell.label))
                .when_some(tip, |button, tip| button.tooltip(tip));
            let frame = div().flex_1().min_w_0().child(button);
            // Dev builds report a cell narrower than its words (`overflow`), so the smoke fails on it.
            #[cfg(feature = "test-support")]
            let frame = frame.when(worded.is_some(), |frame| {
                frame.relative().child(super::body::probe(width).absolute().size_full())
            });
            #[cfg(not(feature = "test-support"))]
            let _ = width;
            line = line.child(frame);
        }
        // A short last line keeps the width of the others.
        for _ in used..per_row {
            line = line.child(div().flex_1().min_w_0());
        }
        column = column.child(line);
    }
    column
}

#[cfg(test)]
mod tests {
    use super::columns;

    #[test]
    fn words_wrap_onto_even_lines_before_they_fold() {
        // Room for them all: the page's own columns.
        assert_eq!(columns(6, 6, 100., 720.), Some(6));
        // A long word: fewer columns, evenly filled, never a cut label.
        assert_eq!(columns(6, 6, 135., 720.), Some(3));
        assert_eq!(columns(8, 8, 135., 720.), Some(4));
        assert_eq!(columns(6, 3, 135., 340.), Some(2));
        // More than three lines of words: icons.
        assert_eq!(columns(8, 8, 135., 200.), None);
        assert_eq!(columns(3, 3, 300., 280.), None);
        // A page that asks for more lines keeps its words on them.
        assert_eq!(columns(5, 1, 135., 340.), Some(1));
        // Width not known yet: as asked.
        assert_eq!(columns(4, 3, 135., 0.), Some(3));
    }

    /// `needed` is what a button with words really takes: less would cut them.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn needed_holds_a_small_button_with_an_icon(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::{button::Button, Icon, Sizable};
        use gpui_kit::test::TestWindowExt;
        use gpui_kit::*;

        const LABELS: [&str; 3] = ["Edit", "Ligar/Desligar", "Adicionar ao grupo de ações"];
        struct Natural(Vec<f32>);
        impl Render for Natural {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                window.set_rem_size(px(16.));
                self.0 = LABELS.iter().map(|label| super::needed(label, window, cx)).collect();
                div().flex().flex_col().items_start().children(LABELS.map(|label| {
                    Button::new(label)
                        .small()
                        .icon(Icon::empty().path("icons/power.svg"))
                        .label(label)
                }))
            }
        }
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let window = cx.add_window(|_, _| Natural(Vec::new()));
        cx.run_until_parked();
        let needed = cx
            .update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                LABELS.map(|label| f32::from(window.find(label).bounds().size.width))
            })
            .unwrap();
        let said = window.update(cx, |natural, _, _| natural.0.clone()).unwrap();
        for (real, said) in needed.into_iter().zip(said) {
            assert!(said >= real, "{said} < {real}");
        }
    }
}
