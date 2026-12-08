//! A page's tooltips. GPUI shows a tooltip when its delay ends if the mouse is still within the
//! element's bounds, even when a dialog opened in the meantime covers it (a double-click that opens
//! an editor): the hovered row's tooltip then sits over the dialog. Its words are made when the
//! delay ends, from what was drawn when the hover began, so a tooltip that began with no dialog open
//! stays hidden once one is.

use gpui_kit::component::{tooltip::Tooltip, WindowExt};
use gpui_kit::{AnyView, App, AppContext, EmptyView, SharedString, Window};

/// Whether what is drawn now is the page, with no dialog over it: read once per render and handed to
/// `tip`.
pub fn on_page(window: &mut Window, cx: &mut App) -> bool {
    !window.has_active_dialog(cx)
}

/// What `.tooltip(...)` takes, for `text`. `on_page`: no dialog was open when it was drawn.
pub fn tip(text: impl Into<SharedString>, on_page: bool) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| {
        if on_page && window.has_active_dialog(cx) {
            return cx.new(|_| EmptyView).into();
        }
        Tooltip::new(text.clone()).build(window, cx)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{on_page, tip};
    use gpui_kit::component::{tooltip::Tooltip, WindowExt};
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        div, px, size, AppContext, Bounds, EmptyView, ParentElement, TestAppContext, WindowBounds, WindowOptions,
    };
    use std::any::TypeId;

    /// A row's tooltip that waited while a double-click opened an editor stays out of the editor's way;
    /// the editor's own tooltips show.
    #[gpui_kit::test]
    fn a_tooltip_from_the_page_never_shows_over_a_dialog(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(540.), px(480.)),
            };
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| EmptyView))
                .expect("open test window")
                .0
        });
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let row = tip("Send Message to Live Chat: hey!", on_page(window, cx));
            assert_eq!(row(window, cx).entity_type(), TypeId::of::<Tooltip>());
            window.open_dialog(cx, |dialog, _, _| dialog.child(div()));
            window.render_frame(cx);
            assert_eq!(row(window, cx).entity_type(), TypeId::of::<EmptyView>());
            let field = tip("What the field is for", on_page(window, cx));
            assert_eq!(field(window, cx).entity_type(), TypeId::of::<Tooltip>());
        })
        .unwrap();
    }
}
