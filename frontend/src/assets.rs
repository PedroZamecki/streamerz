//! Lucide controls and the existing platform SVGs share one asset source.

use gpui_kit::{AssetSource, SharedString};
use std::borrow::Cow;
use streamerz_common::pack::Pack;

#[path = "../../assets/lucide.rs"]
mod lucide;

/// Every icon of the kit (all of Lucide, and the ones its controls draw), for the names `lucide.rs` lacks: a template
/// may ask for any. Each is read once for a size, then kept drawn by the graphics card.
static ICONS: Pack = Pack(include_bytes!("../../assets/icons.pack"));

/// The badges and logos the app is built with, by the path the window loads them from.
const BUNDLED: &[(&str, &[u8])] = &[
    (
        "previews/afterglow.webp",
        include_bytes!("../../assets/overlays/previews/afterglow.webp"),
    ),
    (
        "previews/arcana.webp",
        include_bytes!("../../assets/overlays/previews/arcana.webp"),
    ),
    (
        "previews/curtain-call.webp",
        include_bytes!("../../assets/overlays/previews/curtain-call.webp"),
    ),
    (
        "previews/departures.webp",
        include_bytes!("../../assets/overlays/previews/departures.webp"),
    ),
    (
        "previews/doodles.webp",
        include_bytes!("../../assets/overlays/previews/doodles.webp"),
    ),
    (
        "previews/front-page.webp",
        include_bytes!("../../assets/overlays/previews/front-page.webp"),
    ),
    (
        "previews/liner-notes.webp",
        include_bytes!("../../assets/overlays/previews/liner-notes.webp"),
    ),
    (
        "previews/matrix.webp",
        include_bytes!("../../assets/overlays/previews/matrix.webp"),
    ),
    (
        "previews/meadow.webp",
        include_bytes!("../../assets/overlays/previews/meadow.webp"),
    ),
    (
        "previews/mission-control.webp",
        include_bytes!("../../assets/overlays/previews/mission-control.webp"),
    ),
    (
        "previews/naturalist.webp",
        include_bytes!("../../assets/overlays/previews/naturalist.webp"),
    ),
    (
        "previews/night-market.webp",
        include_bytes!("../../assets/overlays/previews/night-market.webp"),
    ),
    (
        "previews/porthole.webp",
        include_bytes!("../../assets/overlays/previews/porthole.webp"),
    ),
    (
        "previews/tiny-town.webp",
        include_bytes!("../../assets/overlays/previews/tiny-town.webp"),
    ),
    ("styles/poster.png", include_bytes!("../../assets/styles/poster.png")),
    ("styles/comic.png", include_bytes!("../../assets/styles/comic.png")),
    ("styles/arcade.png", include_bytes!("../../assets/styles/arcade.png")),
    (
        "styles/scrapbook.png",
        include_bytes!("../../assets/styles/scrapbook.png"),
    ),
    ("styles/film.png", include_bytes!("../../assets/styles/film.png")),
    ("styles/deco.png", include_bytes!("../../assets/styles/deco.png")),
    (
        "badges/kick-broadcaster.svg",
        include_bytes!("../../assets/badges/kick-broadcaster.svg"),
    ),
    (
        "badges/kick-moderator.svg",
        include_bytes!("../../assets/badges/kick-moderator.svg"),
    ),
    (
        "badges/kick-vip.svg",
        include_bytes!("../../assets/badges/kick-vip.svg"),
    ),
    ("badges/kick-og.svg", include_bytes!("../../assets/badges/kick-og.svg")),
    (
        "badges/kick-founder.svg",
        include_bytes!("../../assets/badges/kick-founder.svg"),
    ),
    (
        "badges/kick-verified.svg",
        include_bytes!("../../assets/badges/kick-verified.svg"),
    ),
    (
        "badges/kick-staff.svg",
        include_bytes!("../../assets/badges/kick-staff.svg"),
    ),
    (
        "badges/kick-gift-1.svg",
        include_bytes!("../../assets/badges/kick-gift-1.svg"),
    ),
    (
        "badges/kick-gift-5.svg",
        include_bytes!("../../assets/badges/kick-gift-5.svg"),
    ),
    (
        "badges/kick-gift-10.svg",
        include_bytes!("../../assets/badges/kick-gift-10.svg"),
    ),
    (
        "badges/kick-gift-25.svg",
        include_bytes!("../../assets/badges/kick-gift-25.svg"),
    ),
    (
        "badges/kick-gift-50.svg",
        include_bytes!("../../assets/badges/kick-gift-50.svg"),
    ),
    (
        "badges/kick-gift-100.svg",
        include_bytes!("../../assets/badges/kick-gift-100.svg"),
    ),
    (
        "badges/kick-gift-150.svg",
        include_bytes!("../../assets/badges/kick-gift-150.svg"),
    ),
    (
        "badges/kick-gift-200.svg",
        include_bytes!("../../assets/badges/kick-gift-200.svg"),
    ),
    (
        "badges/kick-gift-250.svg",
        include_bytes!("../../assets/badges/kick-gift-250.svg"),
    ),
    (
        "badges/kick-gift-300.svg",
        include_bytes!("../../assets/badges/kick-gift-300.svg"),
    ),
    (
        "badges/kick-gift-350.svg",
        include_bytes!("../../assets/badges/kick-gift-350.svg"),
    ),
    (
        "badges/kick-gift-400.svg",
        include_bytes!("../../assets/badges/kick-gift-400.svg"),
    ),
    (
        "badges/kick-gift-450.svg",
        include_bytes!("../../assets/badges/kick-gift-450.svg"),
    ),
    (
        "badges/kick-gift-500.svg",
        include_bytes!("../../assets/badges/kick-gift-500.svg"),
    ),
    (
        "badges/kick-gift-550.svg",
        include_bytes!("../../assets/badges/kick-gift-550.svg"),
    ),
    (
        "badges/kick-gift-600.svg",
        include_bytes!("../../assets/badges/kick-gift-600.svg"),
    ),
    (
        "badges/kick-gift-650.svg",
        include_bytes!("../../assets/badges/kick-gift-650.svg"),
    ),
    (
        "badges/kick-gift-700.svg",
        include_bytes!("../../assets/badges/kick-gift-700.svg"),
    ),
    (
        "badges/kick-gift-750.svg",
        include_bytes!("../../assets/badges/kick-gift-750.svg"),
    ),
    (
        "badges/kick-gift-800.svg",
        include_bytes!("../../assets/badges/kick-gift-800.svg"),
    ),
    (
        "badges/kick-gift-850.svg",
        include_bytes!("../../assets/badges/kick-gift-850.svg"),
    ),
    (
        "badges/kick-gift-900.svg",
        include_bytes!("../../assets/badges/kick-gift-900.svg"),
    ),
    (
        "badges/kick-gift-950.svg",
        include_bytes!("../../assets/badges/kick-gift-950.svg"),
    ),
    (
        "badges/kick-gift-1000.svg",
        include_bytes!("../../assets/badges/kick-gift-1000.svg"),
    ),
    (
        "badges/kick-gift-2000.svg",
        include_bytes!("../../assets/badges/kick-gift-2000.svg"),
    ),
    (
        "badges/kick-gift-3000.svg",
        include_bytes!("../../assets/badges/kick-gift-3000.svg"),
    ),
    (
        "badges/kick-gift-4000.svg",
        include_bytes!("../../assets/badges/kick-gift-4000.svg"),
    ),
    (
        "badges/kick-gift-5000.svg",
        include_bytes!("../../assets/badges/kick-gift-5000.svg"),
    ),
    (
        "badges/kick-subscriber.svg",
        include_bytes!("../../assets/badges/kick-subscriber.svg"),
    ),
    (
        "badges/kick-sidekick.svg",
        include_bytes!("../../assets/badges/kick-sidekick.svg"),
    ),
    (
        "badges/youtube-owner.svg",
        include_bytes!("../../assets/badges/youtube-owner.svg"),
    ),
    (
        "badges/youtube-moderator.svg",
        include_bytes!("../../assets/badges/youtube-moderator.svg"),
    ),
    (
        "badges/youtube-verified.svg",
        include_bytes!("../../assets/badges/youtube-verified.svg"),
    ),
    (
        "badges/youtube-member.svg",
        include_bytes!("../../assets/badges/youtube-member.svg"),
    ),
    (
        "badges/tiktok-host.svg",
        include_bytes!("../../assets/badges/tiktok-host.svg"),
    ),
    (
        "badges/tiktok-moderator.svg",
        include_bytes!("../../assets/badges/tiktok-moderator.svg"),
    ),
    (
        "badges/tiktok-subscriber.svg",
        include_bytes!("../../assets/badges/tiktok-subscriber.svg"),
    ),
    (
        "badges/tiktok-friend.svg",
        include_bytes!("../../assets/badges/tiktok-friend.svg"),
    ),
    (
        "brands/streamerz.svg",
        include_bytes!("../../assets/brand/streamerz.svg"),
    ),
    (
        "brands/streamerz-dark.svg",
        include_bytes!("../../assets/brand/streamerz-dark.svg"),
    ),
    (
        "brands/streamerz-dev.svg",
        include_bytes!("../../assets/brand/streamerz-dev-proposal.svg"),
    ),
    ("brands/7tv.svg", include_bytes!("../../assets/icons/7tv.svg")),
    ("brands/bttv.svg", include_bytes!("../../assets/icons/bttv.svg")),
    ("brands/ffz.svg", include_bytes!("../../assets/icons/ffz.svg")),
    ("brands/amp.svg", include_bytes!("../../assets/icons/amp.svg")),
    (
        "brands/antigravity.svg",
        include_bytes!("../../assets/icons/antigravity.svg"),
    ),
    ("brands/auggie.svg", include_bytes!("../../assets/icons/auggie.svg")),
    ("brands/brave.svg", include_bytes!("../../assets/icons/brave.svg")),
    ("brands/chromium.svg", include_bytes!("../../assets/icons/chromium.svg")),
    ("brands/claude.svg", include_bytes!("../../assets/icons/claude.svg")),
    ("brands/cline.svg", include_bytes!("../../assets/icons/cline.svg")),
    ("brands/codex.svg", include_bytes!("../../assets/icons/codex.svg")),
    ("brands/copilot.svg", include_bytes!("../../assets/icons/copilot.svg")),
    (
        "brands/crowdcontrol.svg",
        include_bytes!("../../assets/icons/crowdcontrol.svg"),
    ),
    ("brands/crush.svg", include_bytes!("../../assets/icons/crush.svg")),
    ("brands/cursor.svg", include_bytes!("../../assets/icons/cursor.svg")),
    ("brands/devin.svg", include_bytes!("../../assets/icons/devin.svg")),
    ("brands/discord.svg", include_bytes!("../../assets/icons/discord.svg")),
    (
        "brands/donordrive.svg",
        include_bytes!("../../assets/icons/donordrive.svg"),
    ),
    ("brands/elgato.svg", include_bytes!("../../assets/icons/elgato.svg")),
    ("brands/firefox.svg", include_bytes!("../../assets/icons/firefox.svg")),
    (
        "brands/fourthwall.png",
        include_bytes!("../../assets/icons/fourthwall.png"),
    ),
    ("brands/gemini.svg", include_bytes!("../../assets/icons/gemini.svg")),
    (
        "brands/googlechrome.svg",
        include_bytes!("../../assets/icons/googlechrome.svg"),
    ),
    ("brands/hyperate.png", include_bytes!("../../assets/icons/hyperate.png")),
    ("brands/kick.svg", include_bytes!("../../assets/icons/kick.svg")),
    ("brands/kimi.svg", include_bytes!("../../assets/icons/kimi.svg")),
    ("brands/kiro.svg", include_bytes!("../../assets/icons/kiro.svg")),
    ("brands/ko-fi.png", include_bytes!("../../assets/icons/ko-fi.png")),
    ("brands/lmstudio.svg", include_bytes!("../../assets/icons/lmstudio.svg")),
    (
        "brands/meld-studio.png",
        include_bytes!("../../assets/icons/meld-studio.png"),
    ),
    (
        "brands/microsoftedge.svg",
        include_bytes!("../../assets/icons/microsoftedge.svg"),
    ),
    ("brands/mistral.svg", include_bytes!("../../assets/icons/mistral.svg")),
    (
        "brands/obsstudio.svg",
        include_bytes!("../../assets/icons/obsstudio.svg"),
    ),
    ("brands/opencode.svg", include_bytes!("../../assets/icons/opencode.svg")),
    ("brands/opera.svg", include_bytes!("../../assets/icons/opera.svg")),
    ("brands/operagx.svg", include_bytes!("../../assets/icons/operagx.svg")),
    ("brands/pallygg.svg", include_bytes!("../../assets/icons/pallygg.svg")),
    ("brands/patreon.svg", include_bytes!("../../assets/icons/patreon.svg")),
    (
        "brands/peardesktop.svg",
        include_bytes!("../../assets/icons/peardesktop.svg"),
    ),
    ("brands/polypop.png", include_bytes!("../../assets/icons/polypop.png")),
    ("brands/pulsoid.png", include_bytes!("../../assets/icons/pulsoid.png")),
    ("brands/qwen.svg", include_bytes!("../../assets/icons/qwen.svg")),
    ("brands/roocode.svg", include_bytes!("../../assets/icons/roocode.svg")),
    ("brands/shopify.svg", include_bytes!("../../assets/icons/shopify.svg")),
    (
        "brands/speakerbot.png",
        include_bytes!("../../assets/icons/speakerbot.png"),
    ),
    ("brands/spotify.png", include_bytes!("../../assets/icons/spotify.png")),
    ("brands/spotify.svg", include_bytes!("../../assets/icons/spotify.svg")),
    (
        "brands/streamelements.svg",
        include_bytes!("../../assets/icons/streamelements.svg"),
    ),
    (
        "brands/streamerbot.svg",
        include_bytes!("../../assets/icons/streamerbot.svg"),
    ),
    (
        "brands/streamlabs.svg",
        include_bytes!("../../assets/icons/streamlabs.svg"),
    ),
    ("brands/tiktok.svg", include_bytes!("../../assets/icons/tiktok.svg")),
    ("brands/twitch.svg", include_bytes!("../../assets/icons/twitch.svg")),
    ("brands/vivaldi.svg", include_bytes!("../../assets/icons/vivaldi.svg")),
    ("brands/voicemod.png", include_bytes!("../../assets/icons/voicemod.png")),
    ("brands/vscode.svg", include_bytes!("../../assets/icons/vscode.svg")),
    (
        "brands/vtube-studio.png",
        include_bytes!("../../assets/icons/vtube-studio.png"),
    ),
    ("brands/windsurf.svg", include_bytes!("../../assets/icons/windsurf.svg")),
    ("brands/youtube.svg", include_bytes!("../../assets/icons/youtube.svg")),
    ("brands/zed.svg", include_bytes!("../../assets/icons/zed.svg")),
    ("brands/zen.svg", include_bytes!("../../assets/icons/zen.svg")),
    ("brands/helium.svg", include_bytes!("../../assets/icons/helium.svg")),
    ("brands/arc.svg", include_bytes!("../../assets/icons/arc.svg")),
    ("brands/tor.svg", include_bytes!("../../assets/icons/tor.svg")),
    (
        "brands/librewolf.svg",
        include_bytes!("../../assets/icons/librewolf.svg"),
    ),
    ("brands/waterfox.svg", include_bytes!("../../assets/icons/waterfox.svg")),
    ("brands/browser.svg", include_bytes!("../../assets/icons/browser.svg")), // TikTok's chat smileys ([laughcry], [heart]...): TikTok sends only the word, its app has the picture.
    (
        "emotes/tiktok/congrat.png",
        include_bytes!("../../assets/emotes/tiktok/congrat.png"),
    ),
    (
        "emotes/tiktok/heart.png",
        include_bytes!("../../assets/emotes/tiktok/heart.png"),
    ),
    (
        "emotes/tiktok/hi.png",
        include_bytes!("../../assets/emotes/tiktok/hi.png"),
    ),
    (
        "emotes/tiktok/jolliekissingface.png",
        include_bytes!("../../assets/emotes/tiktok/jolliekissingface.png"),
    ),
    (
        "emotes/tiktok/jolliesatisfied.png",
        include_bytes!("../../assets/emotes/tiktok/jolliesatisfied.png"),
    ),
    (
        "emotes/tiktok/jolliespeechless.png",
        include_bytes!("../../assets/emotes/tiktok/jolliespeechless.png"),
    ),
    (
        "emotes/tiktok/jolliewow.png",
        include_bytes!("../../assets/emotes/tiktok/jolliewow.png"),
    ),
    (
        "emotes/tiktok/laugh.png",
        include_bytes!("../../assets/emotes/tiktok/laugh.png"),
    ),
    (
        "emotes/tiktok/laughcry.png",
        include_bytes!("../../assets/emotes/tiktok/laughcry.png"),
    ),
    (
        "emotes/tiktok/rockycool.png",
        include_bytes!("../../assets/emotes/tiktok/rockycool.png"),
    ),
    (
        "emotes/tiktok/rockyloveit.png",
        include_bytes!("../../assets/emotes/tiktok/rockyloveit.png"),
    ),
    (
        "emotes/tiktok/rockyproud.png",
        include_bytes!("../../assets/emotes/tiktok/rockyproud.png"),
    ),
    (
        "emotes/tiktok/rockyserious.png",
        include_bytes!("../../assets/emotes/tiktok/rockyserious.png"),
    ),
    (
        "emotes/tiktok/rosieawkward.png",
        include_bytes!("../../assets/emotes/tiktok/rosieawkward.png"),
    ),
    (
        "emotes/tiktok/rosiecute.png",
        include_bytes!("../../assets/emotes/tiktok/rosiecute.png"),
    ),
    (
        "emotes/tiktok/rosiedislike.png",
        include_bytes!("../../assets/emotes/tiktok/rosiedislike.png"),
    ),
    (
        "emotes/tiktok/rosiekisskiss.png",
        include_bytes!("../../assets/emotes/tiktok/rosiekisskiss.png"),
    ),
    (
        "emotes/tiktok/sageclever.png",
        include_bytes!("../../assets/emotes/tiktok/sageclever.png"),
    ),
    (
        "emotes/tiktok/sagefulfilled.png",
        include_bytes!("../../assets/emotes/tiktok/sagefulfilled.png"),
    ),
    (
        "emotes/tiktok/sagemoney.png",
        include_bytes!("../../assets/emotes/tiktok/sagemoney.png"),
    ),
    (
        "emotes/tiktok/sagethink.png",
        include_bytes!("../../assets/emotes/tiktok/sagethink.png"),
    ),
    (
        "emotes/tiktok/thanks.png",
        include_bytes!("../../assets/emotes/tiktok/thanks.png"),
    ),
    (
        "emotes/tiktok/thumb.png",
        include_bytes!("../../assets/emotes/tiktok/thumb.png"),
    ),
    (
        "emotes/tiktok/wow.png",
        include_bytes!("../../assets/emotes/tiktok/wow.png"),
    ),
];

pub struct Assets;
/// The largest side a bundled picture is drawn from. GPUI rasterizes an `img` SVG at twice its own size
/// whatever size it's shown at, so the 1080-wide logo shown at 24 px became a 2160 x 2160 image (about
/// 19 MB, copied once more on its way to the GPU). No picture is shown larger than 66 px.
const LARGEST: f32 = 64.0;

/// `bytes`, or for an SVG whose own size is larger than `LARGEST` (and that has a viewBox, so the drawing
/// scales with it) the same SVG with a smaller width and height.
fn fitted(bytes: &'static [u8]) -> Cow<'static, [u8]> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Cow::Borrowed(bytes);
    };
    let Some(start) = text.find("<svg") else {
        return Cow::Borrowed(bytes);
    };
    let Some(end) = text[start..].find('>').map(|end| start + end) else {
        return Cow::Borrowed(bytes);
    };
    let tag = &text[start..end];
    let attribute = |name: &str| {
        let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        let len = tag[at..].find('"')?;
        Some((at - name.len() - 3, at + len + 1, &tag[at..at + len]))
    };
    let Some((_, _, view)) = attribute("viewBox") else {
        return Cow::Borrowed(bytes);
    };
    let numbers: Vec<f32> = view
        .split([' ', ','])
        .filter(|n| !n.is_empty())
        .filter_map(|n| n.parse().ok())
        .collect();
    let [_, _, view_width, view_height] = numbers[..] else {
        return Cow::Borrowed(bytes);
    };
    let size = |name| attribute(name).and_then(|(_, _, v)| v.trim_end_matches("px").parse::<f32>().ok());
    let (width, height) = (
        size("width").unwrap_or(view_width),
        size("height").unwrap_or(view_height),
    );
    let side = width.max(height);
    // Also a size that is no number (NaN) or not above zero: left as it is.
    if side.partial_cmp(&LARGEST) != Some(std::cmp::Ordering::Greater) || width <= 0.0 || height <= 0.0 {
        return Cow::Borrowed(bytes);
    }
    // The tag without its own width and height, then the smaller ones.
    let mut cut: Vec<(usize, usize)> = ["width", "height"]
        .iter()
        .filter_map(|n| attribute(n))
        .map(|(a, b, _)| (a, b))
        .collect();
    cut.sort_unstable();
    let mut out = String::with_capacity(text.len() + 32);
    out.push_str(&text[..start]);
    let mut at = 0;
    for (from, to) in cut {
        out.push_str(&tag[at..from]);
        at = to;
    }
    out.push_str(&tag[at..]);
    let scale = LARGEST / side;
    out.push_str(&format!(
        r#" width="{}" height="{}""#,
        (width * scale).round(),
        (height * scale).round()
    ));
    out.push_str(&text[end..]);
    Cow::Owned(out.into_bytes())
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        if let Some(name) = path.strip_prefix("icons/").and_then(|name| name.strip_suffix(".svg")) {
            if let Some((_, body)) = lucide::ICONS.iter().find(|(id, _)| *id == name) {
                return Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#).into_bytes())));
            }
        }
        if let Some((_, bytes)) = BUNDLED.iter().find(|(name, _)| *name == path) {
            return Ok(Some(fitted(bytes)));
        }
        if let Some(id) = path.strip_prefix("faces/").and_then(|name| name.strip_suffix(".webp")) {
            if let Some(look) = streamerz_common::faces::look(id) {
                return Ok(Some(Cow::Borrowed(look.picture)));
            }
        }
        if path.is_empty() {
            return Ok(None);
        }
        match path
            .strip_prefix("icons/")
            .and_then(|name| ICONS.get(name.strip_suffix(".svg")?))
        {
            Some(icon) => Ok(Some(Cow::Owned(icon))),
            None => Err(std::io::Error::other(format!("no picture at \"{path}\"")).into()),
        }
    }
    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut assets: Vec<SharedString> = ICONS
            .names()
            .into_iter()
            .map(|name| format!("icons/{name}.svg"))
            .filter(|name| name.starts_with(path))
            .map(SharedString::from)
            .collect();
        assets.extend(
            BUNDLED
                .iter()
                .map(|(name, _)| *name)
                .filter(|name| name.starts_with(path))
                .map(SharedString::from),
        );
        Ok(assets)
    }
}

#[cfg(test)]
mod tests {
    use super::{Assets, BUNDLED};
    use gpui_kit::AssetSource;
    use std::borrow::Cow;

    #[test]
    fn every_bundled_picture_loads_and_is_listed_once() {
        let mut names: Vec<&str> = BUNDLED.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "a path is in the table twice");
        for (name, bytes) in BUNDLED {
            assert!(!bytes.is_empty(), "{name}");
            assert_eq!(Assets.load(name).unwrap(), Some(super::fitted(bytes)), "{name}");
        }
        let brands = Assets.list("brands/").unwrap();
        assert!(brands.iter().any(|name| name == "brands/streamerz-dev.svg"));
        assert!(brands.iter().all(|name| name.starts_with("brands/")));
        assert!(Assets
            .list("badges/")
            .unwrap()
            .iter()
            .any(|name| name == "badges/kick-vip.svg"));
        assert!(Assets
            .list("emotes/tiktok/")
            .unwrap()
            .iter()
            .any(|name| name == "emotes/tiktok/laughcry.png"));
    }

    #[test]
    fn a_large_picture_is_drawn_from_a_small_size_and_keeps_its_shape() {
        // The logo: 1080 square, no width or height of its own.
        let logo = Assets.load("brands/streamerz.svg").unwrap().unwrap();
        let text = std::str::from_utf8(&logo).unwrap();
        let tag = &text[text.find("<svg").unwrap()..];
        let tag = &tag[..tag.find('>').unwrap()];
        assert!(tag.contains(r#" width="64" height="64""#), "{tag}");
        assert!(tag.contains(r#"viewBox="0 0 1080 1080""#), "{tag}");
        // Its own width and height are replaced, the aspect kept; small pictures are left as they are.
        let wide: &'static [u8] =
            br#"<svg xmlns="http://www.w3.org/2000/svg" height="175" width="350" viewBox="0 0 350 175"><g/></svg>"#;
        assert_eq!(
            std::str::from_utf8(&super::fitted(wide)).unwrap(),
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 350 175" width="64" height="32"><g/></svg>"#
        );
        let small: &'static [u8] = br#"<svg viewBox="0 0 24 24"><g/></svg>"#;
        assert!(matches!(super::fitted(small), Cow::Borrowed(_)));
        // Without a viewBox a smaller size would cut the drawing: left alone.
        let fixed: &'static [u8] = br#"<svg width="300" height="300"><g/></svg>"#;
        assert!(matches!(super::fitted(fixed), Cow::Borrowed(_)));
    }

    #[test]
    fn a_lucide_icon_is_an_svg_in_the_text_colour() {
        let icon = Assets.load("icons/plug.svg").unwrap().expect("plug is a Lucide icon");
        let text = std::str::from_utf8(&icon).unwrap();
        assert!(text.starts_with("<svg ") && text.ends_with("</svg>"), "{text}");
        assert!(crate::asset("brands/no-such-brand.svg").is_none());
    }

    /// `assets/icons.pack` is made here, from the kit's own icons:
    /// `STREAMERZ_PACK_ICONS=1 cargo test --profile ci-test -p streamerz-frontend --features test-support icon_of_the_kit`
    #[test]
    fn every_icon_of_the_kit_is_drawn_as_the_kit_has_it() {
        use gpui_kit::assets::AllAssets;
        let mut icons: Vec<(String, Vec<u8>)> = AllAssets
            .list("icons/")
            .unwrap()
            .into_iter()
            .map(|path| {
                let name = path.strip_prefix("icons/").unwrap().strip_suffix(".svg").unwrap();
                (name.to_owned(), AllAssets.load(&path).unwrap().unwrap().into_owned())
            })
            .collect();
        icons.sort();
        assert!(icons.len() > 1800, "{}", icons.len());
        if std::env::var_os("STREAMERZ_PACK_ICONS").is_some() {
            // Small groups: reading one icon unpacks its whole group.
            let groups: Vec<_> = icons
                .chunks(32)
                .map(|part| (part[0].0.clone(), part.to_vec()))
                .collect();
            let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/icons.pack");
            return std::fs::write(file, streamerz_common::pack::pack(&groups)).unwrap();
        }
        for (name, bytes) in &icons {
            let drawn = Assets.load(&format!("icons/{name}.svg")).unwrap().expect(name);
            if super::lucide::ICONS.iter().any(|(own, _)| own == name) {
                assert!(drawn.starts_with(b"<svg "), "{name}");
            } else {
                assert_eq!(drawn, *bytes, "{name}: assets/icons.pack is old, make it again");
            }
        }
        let listed = Assets.list("icons/").unwrap();
        assert!(listed
            .iter()
            .map(|path| path.as_ref())
            .eq(icons.iter().map(|(name, _)| format!("icons/{name}.svg"))));
        for missing in ["icons/no-such-icon.svg", "icons/anchor", "icons/.svg", "anchor.svg"] {
            assert!(Assets.load(missing).is_err(), "{missing}");
        }
        assert!(Assets.load("").unwrap().is_none());
    }
}
