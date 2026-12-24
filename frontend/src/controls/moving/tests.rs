/// Every step of an emote drew the whole chat again.
#[cfg(feature = "test-support")]
#[gpui_kit::test]
fn an_animation_plays_without_its_page_and_stops_out_of_sight(cx: &mut gpui_kit::TestAppContext) {
    use std::sync::Arc;

    use gpui_kit::{test::TestWindowExt, AppContext, Context, IntoElement, Render, RenderImage, Window};
    struct Page(Arc<RenderImage>, usize);
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.1 += 1;
            super::super::picture::played(self.0.clone())
        }
    }
    cx.update(gpui_kit::init);
    let frames = [1, 2].map(|n| image::Frame::new(image::RgbaImage::from_pixel(1, 1, image::Rgba([n; 4]))));
    let frames = Arc::new(RenderImage::new(frames.to_vec()));
    let page = cx.update(|cx| cx.new(|_| Page(frames.clone(), 0)));
    let shown = page.clone();
    let (window, _) =
        cx.update(|cx| gpui_kit::open_window(Default::default(), cx, move |_, _| shown).expect("open test window"));
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    let drawn = page.read_with(cx, |page, _| page.1);
    let reel = || super::REELS.with_borrow(|reels| reels.first().map(|reel| (reel.shown, reel.sprite.image.id)));
    let (first, id) = reel().expect("it plays");
    assert_ne!(id, frames.id);
    let mut sent = None;
    streamerz_live::frame(id, |_, _, pixels| sent = Some(pixels.to_vec()));
    assert_eq!(sent, Some(vec![first as u8 + 1; 4]));
    // This window has no renderer, so nothing says the picture is in its frames.
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(reel(), None);
    assert_eq!(streamerz_live::shown(id), None, "its texture goes too");
    assert_eq!(page.read_with(cx, |page, _| page.1), drawn);
}
