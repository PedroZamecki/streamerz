//! Words and small things one after another, wrapped where the width ends: a chat line. One element lays
//! out and draws them all: a word that only says itself needs no element of its own, and a busy chat has
//! hundreds on screen, drawn again for every line that comes.
use gpui_kit::{
    point, px, size, AnyElement, App, AvailableSpace, Bounds, Element, ElementId, FontStyle, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, Point, SharedString, Size, StrikethroughStyle,
    Style, TextAlign, Window, WrappedLine,
};

use streamerz_common::line::{direction, visual_order};

/// How a word is drawn, over the text style around it.
#[derive(Clone, Copy)]
pub struct Look {
    pub color: Hsla,
    pub italic: bool,
    pub struck: bool,
}

enum Piece {
    Word(SharedString, Look),
    Part(AnyElement),
}

pub struct Flow {
    /// Between two pieces of a line.
    gap: Pixels,
    pieces: Vec<Piece>,
}
impl Flow {
    pub fn new(gap: f32) -> Self {
        Self {
            gap: px(gap),
            pieces: Vec::new(),
        }
    }
    pub fn word(mut self, text: impl Into<SharedString>, look: Look) -> Self {
        self.pieces.push(Piece::Word(text.into(), look));
        self
    }
}
impl ParentElement for Flow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.pieces.extend(elements.into_iter().map(Piece::Part));
    }
}
impl IntoElement for Flow {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

/// Where each piece goes in `width` (none: all on one line), and the room they take together. A run of words read
/// from right to left is turned around within its line.
fn places(
    sizes: &[Size<Pixels>],
    ways: &[Option<bool>],
    gap: Pixels,
    width: Option<Pixels>,
) -> (Vec<Point<Pixels>>, Size<Pixels>) {
    let (mut at, mut tallest, mut whole) = (point(px(0.), px(0.)), px(0.), size(px(0.), px(0.)));
    let mut places = Vec::with_capacity(sizes.len());
    let turns = ways.contains(&Some(true));
    let turn = |places: &mut [Point<Pixels>], first: usize| {
        if turns {
            let mut x = px(0.);
            for piece in visual_order(&ways[first..places.len()]) {
                places[first + piece].x = x;
                x += sizes[first + piece].width + gap;
            }
        }
    };
    let mut first = 0;
    for (index, piece) in sizes.iter().enumerate() {
        if index > 0 && width.is_some_and(|width| at.x + piece.width > width) {
            turn(&mut places, first);
            first = index;
            at = point(px(0.), at.y + tallest);
            tallest = px(0.);
        }
        places.push(at);
        whole.width = whole.width.max(at.x + piece.width);
        tallest = tallest.max(piece.height);
        whole.height = at.y + tallest;
        at.x += piece.width + gap;
    }
    turn(&mut places, first);
    (places, whole)
}

/// What the layout found.
pub struct Laid {
    /// Of each piece.
    sizes: std::rc::Rc<[Size<Pixels>]>,
    /// Which way each is read.
    ways: std::rc::Rc<[Option<bool>]>,
    /// The words, shaped: which piece each is, and how far under its top.
    words: Vec<(usize, Pixels, WrappedLine)>,
    /// The height of a line of text.
    line: Pixels,
}

impl Element for Flow {
    type RequestLayoutState = Laid;
    /// Where each piece goes.
    type PrepaintState = Vec<Point<Pixels>>;
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Laid) {
        let style = window.text_style();
        let font = style.font_size.to_pixels(window.rem_size());
        let line = window.pixel_snap(style.line_height.to_pixels(font.into(), window.rem_size()));
        let natural = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let mut words = Vec::new();
        let sizes: std::rc::Rc<[Size<Pixels>]> = (self.pieces.iter_mut().enumerate())
            .map(|(at, piece)| match piece {
                Piece::Word(text, look) => {
                    let mut run = style.to_run(text.len());
                    run.color = look.color;
                    if look.italic {
                        run.font.style = FontStyle::Italic;
                    }
                    if look.struck {
                        run.strikethrough = Some(StrikethroughStyle {
                            thickness: px(1.),
                            ..Default::default()
                        });
                    }
                    let shaped = window.text_system().shape_text(text.clone(), font, &[run], None, None);
                    let mut room = size(px(0.), px(0.));
                    for shaped in shaped.into_iter().flatten() {
                        room.width = room.width.max(shaped.width()).ceil();
                        words.push((at, room.height, shaped));
                        room.height += line;
                    }
                    room
                }
                Piece::Part(part) => part.layout_as_root(natural, window, cx),
            })
            .collect();
        let ways: std::rc::Rc<[Option<bool>]> = (self.pieces.iter())
            .map(|piece| match piece {
                Piece::Word(text, _) => direction(text),
                Piece::Part(_) => None,
            })
            .collect();
        let (measured, reads, gap) = (sizes.clone(), ways.clone(), self.gap);
        let id = window.request_measured_layout(Style::default(), move |known, available, _, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                AvailableSpace::MinContent => Some(px(0.)),
                AvailableSpace::MaxContent => None,
            });
            places(&measured, &reads, gap, width).1
        });
        let laid = Laid {
            sizes,
            ways,
            words,
            line,
        };
        (id, laid)
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut Laid,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Point<Pixels>> {
        let (mut places, _) = places(&laid.sizes, &laid.ways, self.gap, Some(bounds.size.width));
        for (piece, at) in self.pieces.iter_mut().zip(&mut places) {
            *at = window.pixel_snap_point(bounds.origin + *at);
            if let Piece::Part(part) = piece {
                part.prepaint_at(*at, window, cx);
            }
        }
        places
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        laid: &mut Laid,
        places: &mut Vec<Point<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (piece, down, word) in &laid.words {
            let at = places[*piece] + point(px(0.), *down);
            // A glyph that can't be drawn is left out, like in any other text.
            let _ = word.paint(at, laid.line, TextAlign::Left, None, window, cx);
        }
        for piece in &mut self.pieces {
            if let Piece::Part(part) = piece {
                part.paint(window, cx);
            }
        }
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{Flow, Look};
    use gpui_kit::prelude::FluentBuilder;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        div, px, AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled,
        TestAppContext, TestSupportExt, Window, WindowOptions,
    };

    const PIECES: [(&str, bool); 9] = [
        ("name:", true),
        ("some", false),
        ("words", false),
        ("tall", true),
        ("averyveryveryverylongwordthatdoesnotfitwhenitisnarrow", false),
        ("@someone", true),
        ("and", false),
        ("a part of many words that is long too", true),
        ("end", true),
    ];

    /// The same pieces as a row of elements that wraps and as a `Flow`, each `self.0` wide.
    struct Both(f32);
    impl Both {
        fn part(of: &'static str, index: usize) -> AnyElement {
            let text = PIECES[index].0;
            div()
                .id((of, index))
                .test_support()
                .when(text == "tall", |part| part.h(px(24.)).flex_shrink_0())
                .child(text)
                .into_any_element()
        }
    }
    impl Render for Both {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let look = Look {
                color: gpui_kit::black(),
                italic: false,
                struck: false,
            };
            let mut old = div().flex().flex_wrap().items_start().gap_x(px(4.));
            let mut new = Flow::new(4.);
            for (index, (text, part)) in PIECES.iter().enumerate() {
                old = old.child(if *part {
                    Self::part("old", index)
                } else {
                    div().child(*text).into_any_element()
                });
                new = if *part {
                    new.child(Self::part("new", index))
                } else {
                    new.word(*text, look)
                };
            }
            let boxed = |id: &'static str, inside: AnyElement| {
                let inside = div().flex_1().min_w_0().child(inside);
                div()
                    .id(id)
                    .test_support()
                    .w(px(self.0))
                    .flex()
                    .items_start()
                    .child(inside)
            };
            div()
                .size_full()
                .text_size(px(13.))
                .line_height(px(18.))
                .child(boxed("old", old.into_any_element()))
                .child(boxed("new", new.into_any_element()))
        }
    }

    // Hebrew and Arabic messages read word by word in the wrong order.
    #[test]
    fn words_read_from_right_to_left_go_from_right_to_left_on_each_line() {
        let sizes = [gpui_kit::size(px(10.), px(18.)); 5];
        let ways = [None, Some(true), Some(true), Some(true), Some(false)];
        let xs = |width| {
            let (places, whole) = super::places(&sizes, &ways, px(4.), width);
            (
                places.iter().map(|p| f32::from(p.x)).collect::<Vec<_>>(),
                f32::from(whole.height),
            )
        };
        assert_eq!(xs(None), (vec![0., 42., 28., 14., 56.], 18.));
        assert_eq!(xs(Some(px(40.))), (vec![0., 28., 14., 0., 14.], 36.));
    }

    #[gpui_kit::test]
    fn a_flow_puts_everything_where_a_wrapping_row_does(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        for width in [90., 150., 260., 400., 900., 3000.] {
            let window = cx.update(|cx| cx.open_window(WindowOptions::default(), |_, cx| cx.new(|_| Both(width))));
            let window = window.expect("open test window");
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let (old, new) = (window.find("old").bounds(), window.find("new").bounds());
                assert_eq!(old.size, new.size, "{width} wide");
                for (index, _) in PIECES.iter().enumerate().filter(|(_, piece)| piece.1) {
                    let (a, b) = (
                        window.find(("old", index)).bounds(),
                        window.find(("new", index)).bounds(),
                    );
                    assert_eq!(
                        (a.origin - old.origin, a.size),
                        (b.origin - new.origin, b.size),
                        "{index} in {width}"
                    );
                }
            })
            .unwrap();
        }
    }
}
