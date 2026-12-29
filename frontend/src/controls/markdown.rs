//! Shared Markdown rendering styled with Streamerz's theme and typography tokens.
use crate::theme::{badge_bg, FONT_BODY, FONT_PAGE_TITLE, FONT_SECTION_TITLE, LINE_BODY};
use gpui_kit::component::{
    highlighter::HighlightTheme,
    text::{TextView, TextViewState, TextViewStyle},
    ActiveTheme,
};
use gpui_kit::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

fn keyed_id(prefix: &str, text: &str) -> ElementId {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    SharedString::from(format!("{prefix}:{:016x}", hasher.finish())).into()
}

fn doc_style(cx: &App) -> TextViewStyle {
    let dark = cx.theme().is_dark();
    let mut style = TextViewStyle::default()
        .paragraph_gap(rems(0.6))
        .heading_font_size(|level, _| match level {
            1 => px(FONT_PAGE_TITLE),
            2 => px(FONT_SECTION_TITLE),
            _ => px(FONT_BODY),
        })
        .inline_code(HighlightStyle {
            background_color: Some(badge_bg(cx)),
            ..Default::default()
        });
    style.is_dark = dark;
    if dark {
        style.highlight_theme = HighlightTheme::default_dark().clone();
    }
    style
}

/// Whether a link in shown text may open: only web pages and mail. The text can come from an imported
/// action or a plugin, and a `file:` path or another program's own scheme must not start from a click.
fn opens(url: &str) -> bool {
    let scheme = url
        .trim_start()
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase());
    matches!(scheme.as_deref(), Some("http" | "https" | "mailto"))
}

/// The page a link in an answer leads to: `streamerz:overlays` is its domain.
fn page_link(url: &str) -> Option<&str> {
    let domain = url.trim().strip_prefix("streamerz:")?.trim_matches('/');
    (!domain.is_empty() && domain.chars().all(|c| c.is_ascii_lowercase() || c == '_')).then_some(domain)
}

/// Opens a clicked link the way the toolkit does (a left or middle click, a key, a tap), when [`opens`].
pub(super) fn open_link(url: &SharedString, event: &ClickEvent, window: &mut Window, cx: &mut App) {
    let pressed = match event {
        ClickEvent::Mouse(click) => matches!(click.up.button, MouseButton::Left | MouseButton::Middle),
        ClickEvent::Keyboard(_) => true,
        ClickEvent::Touch(tap) => !tap.long_press,
    };
    if !pressed {
        return;
    }
    if let Some(domain) = page_link(url) {
        window.dispatch_action(Box::new(crate::OpenPage(serde_json::json!({"domain": domain}))), cx);
    } else if opens(url) {
        cx.open_url(url);
    }
}

/// Full Markdown block for Help and rich notices, using Streamerz's heading scale and inline code tone.
pub fn view(id: &str, text: impl Into<SharedString>, cx: &App) -> TextView {
    let text: SharedString = text.into();
    let element_id = keyed_id(id, text.as_ref());
    document(TextView::markdown(element_id, text), cx)
}

/// A long-lived document, such as an answer receiving text in chunks.
pub(super) fn retained(state: &Entity<TextViewState>, cx: &App) -> TextView {
    document(TextView::new(state), cx)
}

fn document(view: TextView, cx: &App) -> TextView {
    view.w_full()
        .min_w_0()
        .text_size(px(FONT_BODY))
        .line_height(px(LINE_BODY))
        .selectable(true)
        .on_link_click(open_link)
        .code_block_actions(|block, _, _| {
            // Any block of a message is worth taking whole.
            let code = block.code();
            gpui_kit::component::clipboard::Clipboard::new(keyed_id("copy-code", &code))
                .tooltip(crate::i18n::tr("ai.copy"))
                .value(code)
        })
        .style(doc_style(cx))
}

/// Text of a program, as it is.
pub fn code(id: &str, text: &str, cx: &App) -> TextView {
    // Longer than any fence in it.
    let fence = "`".repeat(text.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1);
    view(id, format!("{fence}json\n{text}\n{fence}"), cx)
}

/// Compact inline-capable Markdown block that inherits its parent's text colour, size, and line height.
pub fn inline(id: &str, text: impl Into<SharedString>) -> TextView {
    let text: SharedString = text.into();
    let element_id = keyed_id(id, text.as_ref());
    TextView::markdown(element_id, text)
        .w_full()
        .min_w_0()
        .selectable(true)
        .on_link_click(open_link)
}

/// Text as Markdown that shows exactly as typed: its symbols escaped and its line breaks kept.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            out.push_str("  \n");
        }
        for c in line.chars() {
            if "\\`*_{}[]()<>#+-.!|~&=".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
    }
    out
}

/// What someone typed, selectable and copyable like the rest of the text, shown as typed.
pub fn plain(id: &str, text: &str) -> TextView {
    inline(id, escape(text))
}

#[cfg(test)]
mod tests {
    #[test]
    fn plain_text_keeps_its_symbols_and_lines() {
        assert_eq!(super::escape("*hi* [a](b)"), "\\*hi\\* \\[a\\]\\(b\\)");
        assert_eq!(super::escape("# 5min - done\nnext"), "\\# 5min \\- done  \nnext");
        assert_eq!(super::escape("@ZameckiCode"), "@ZameckiCode");
    }

    #[test]
    fn a_page_of_the_app_opens_from_its_domain_alone() {
        assert_eq!(super::page_link("streamerz:stream_apps"), Some("stream_apps"));
        for other in [
            "streamerz:",
            "streamerz:a/b",
            "streamerz://run?x",
            "https://streamerz.app",
            "file:/etc",
        ] {
            assert_eq!(super::page_link(other), None, "{other}");
        }
    }

    #[test]
    fn only_web_and_mail_links_open() {
        for url in [
            "https://docs.streamer.bot",
            "HTTP://example.com/a?b=c",
            " mailto:me@example.com",
        ] {
            assert!(super::opens(url), "{url}");
        }
        for url in [
            "file:///etc/passwd",
            "ms-msdt:/id PCWDiagnostic",
            "javascript:alert(1)",
            "steam://run/1",
            "C:\\Windows\\notepad.exe",
            "/home/user/script.sh",
            "relative/page",
            "",
        ] {
            assert!(!super::opens(url), "{url}");
        }
    }
}
