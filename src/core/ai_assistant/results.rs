//! What a tool answered, made safe and readable for the chat: secrets, links and places on disk are
//! taken out piece by piece, so one path inside an answer never hides the rest of it.

use super::*;

/// The longest answer a card keeps.
const LIMIT: usize = 2_000;

/// An answer as the chat keeps it: its text, one line that says how it went (empty when nothing in it
/// reads as a sentence), and whether it was cut.
pub(super) fn readable(answer: &str) -> (String, String, bool) {
    let (mut text, line) = match serde_json::from_str::<Value>(answer) {
        Ok(Value::String(text)) => plain(&text),
        Ok(mut value @ (Value::Object(_) | Value::Array(_))) => {
            let mut withheld = 0;
            ai_context::redact(&mut value, &mut withheld);
            let line = ["message", "summary", "error", "note", "detail"]
                .iter()
                .find_map(|key| value[*key].as_str().filter(|text| !text.trim().is_empty()))
                .map(first)
                .unwrap_or_default();
            (serde_json::to_string_pretty(&value).unwrap_or_default(), line)
        }
        Ok(Value::Null) => Default::default(),
        // Structured text that was cut on its way here: nothing in it to read.
        Err(_) if answer.trim_start().starts_with(['{', '[']) => (plain(answer).0, String::new()),
        _ => plain(answer),
    };
    let cut = text.len() > LIMIT;
    if cut {
        text.truncate(text.floor_char_boundary(LIMIT));
    }
    (text, line, cut)
}

/// Plain text with its private words out, and its first line.
fn plain(text: &str) -> (String, String) {
    let shown = text
        .split_inclusive(char::is_whitespace)
        .map(|word| {
            let bare = word.trim_matches(|c: char| c.is_whitespace() || "\"'()[]{}<>,;:".contains(c));
            if !bare.is_empty() && ai_context::text_is_private(bare) {
                word.replace(bare, tr("ai.tool.hidden"))
            } else {
                word.to_owned()
            }
        })
        .collect::<String>();
    let line = first(&shown);
    (shown, line)
}

fn first(text: &str) -> String {
    let line = text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
    line.trim().chars().take(160).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_or_a_link_in_an_answer_never_turns_it_into_null() {
        let answer = json!({"overlay": "Afterglow", "folder": "/home/you/overlays/afterglow",
            "url": "http://127.0.0.1:7474/overlays/afterglow", "token": "abc", "message": "Read 3 files"});
        let (text, line, cut) = readable(&answer.to_string());
        assert!(
            text.contains("Afterglow") && !text.contains("/home/you") && !text.contains("abc"),
            "{text}"
        );
        assert_eq!((line.as_str(), cut), ("Read 3 files", false));
        let (_, line, _) = readable(&json!({"files": ["http://127.0.0.1/a"]}).to_string());
        assert_eq!(line, "", "nothing to say beats a word like null");
        for nothing in ["null", "", "\"\""] {
            assert_eq!(readable(nothing), (String::new(), String::new(), false));
        }
    }

    #[test]
    fn plain_words_stay_and_only_the_private_ones_go() {
        let hidden = tr("ai.tool.hidden");
        let (text, line, _) = readable("Couldn't open \"/home/you/secret/file.png\": no such file\nTry another");
        assert_eq!(line, format!("Couldn't open \"{hidden}\": no such file"));
        assert!(text.ends_with("Try another"));
        let (_, line, _) = readable("https://example.com/a?key=1");
        assert_eq!(line, hidden);
        let (text, line, cut) = readable(&format!("[{}", "é, ".repeat(2_000)));
        assert!(cut && text.len() <= LIMIT && line.is_empty());
    }
}
