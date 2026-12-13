//! What a viewer typed (a YouTube link, a video id or words to search) and what Pear Desktop answers:
//! YouTube Music search results, the player queue and the song that plays. All pure, no network.
use serde_json::Value;

/// What a request is.
#[derive(Debug, PartialEq, Eq)]
pub enum Input {
    /// A YouTube video, by its 11-character id.
    Video(String),
    /// Words to search YouTube Music for.
    Search(String),
    /// A link Pear Desktop cannot queue as one song: "playlist", "channel", or "link".
    Unsupported(&'static str),
    Empty,
}

/// Whether `id` can be a YouTube video id: 11 letters, digits, `-` or `_`.
pub fn is_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// An 11-character word only counts as a bare id when it does not read as a word: it has a digit, a
/// `-` or `_`, or a capital after its first letter ("dQw4w9WgXcQ", not "masterpiece" or "Firestarter").
fn looks_like_id(word: &str) -> bool {
    is_video_id(word)
        && word
            .bytes()
            .enumerate()
            .any(|(i, b)| b.is_ascii_digit() || b == b'-' || b == b'_' || (i > 0 && b.is_ascii_uppercase()))
}

/// The YouTube hosts a link can name.
fn youtube_host(host: &str) -> Option<&'static str> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    match host.as_str() {
        "youtu.be" => Some("short"),
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtube-nocookie.com" | "gaming.youtube.com" => {
            Some("full")
        }
        _ => None,
    }
}

/// The value of `key` in a query string.
fn query_value<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}

/// What a viewer's request means.
pub fn parse_input(raw: &str) -> Input {
    let text = raw.trim();
    if text.is_empty() {
        return Input::Empty;
    }
    // "yt:ID" and "youtube:ID" name a video outright.
    for prefix in ["yt:", "youtube:"] {
        if let Some(id) = text
            .get(..prefix.len())
            .filter(|head| head.eq_ignore_ascii_case(prefix))
            .map(|_| text[prefix.len()..].trim())
        {
            return if is_video_id(id) {
                Input::Video(id.to_string())
            } else {
                Input::Unsupported("link")
            };
        }
    }
    let lower = text.to_ascii_lowercase();
    let schemed = lower.starts_with("http://") || lower.starts_with("https://");
    let rest = text.split_once("://").map_or(text, |(_, r)| r);
    let single = !text.contains(char::is_whitespace);
    let (authority, path_query) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    let kind = if single { youtube_host(host) } else { None };
    let Some(kind) = kind else {
        if schemed && single {
            return Input::Unsupported("link");
        }
        if single && looks_like_id(text) {
            return Input::Video(text.to_string());
        }
        return Input::Search(text.to_string());
    };
    let path_query = path_query.split('#').next().unwrap_or_default();
    let (path, query) = path_query.split_once('?').unwrap_or((path_query, ""));
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let id = match (kind, parts.as_slice()) {
        ("short", [id, ..]) => Some(*id),
        ("full", ["watch", ..]) | ("full", []) => query_value(query, "v"),
        ("full", ["shorts" | "embed" | "live" | "v" | "e", id, ..]) => Some(*id),
        ("full", ["playlist", ..]) => return Input::Unsupported("playlist"),
        ("full", ["channel" | "c" | "user" | "browse", ..]) => return Input::Unsupported("channel"),
        ("full", [first, ..]) if first.starts_with('@') => return Input::Unsupported("channel"),
        _ => None,
    };
    match id {
        Some(id) if is_video_id(id) => Input::Video(id.to_string()),
        _ if query_value(query, "list").is_some() => Input::Unsupported("playlist"),
        _ => Input::Unsupported("link"),
    }
}

/// A song as Pear Desktop and YouTube Music show it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub video_id: String,
    pub title: String,
    pub artists: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub album: String,
    pub duration_ms: u64,
    pub explicit: bool,
    /// A song (not a music video or an upload): what a request most likely means.
    pub song: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cover: String,
}

impl Song {
    pub fn artist(&self) -> String {
        self.artists.iter().take(4).cloned().collect::<Vec<_>>().join(", ")
    }

    pub fn url(&self) -> String {
        url(&self.video_id)
    }

    /// The song as the shared song request rules see it.
    pub fn track(&self) -> crate::spotify::Track {
        crate::spotify::Track {
            uri: uri(&self.video_id),
            name: self.title.clone(),
            artists: self.artists.clone(),
            playing: false,
            duration_ms: self.duration_ms,
            explicit: self.explicit,
            popularity: 0,
            restricted: false,
        }
    }
}

/// The address of a video on YouTube Music.
pub fn url(video_id: &str) -> String {
    format!("https://music.youtube.com/watch?v={video_id}")
}

/// How the song request rules know a video: `youtube:video:ID`.
pub fn uri(video_id: &str) -> String {
    format!("youtube:video:{video_id}")
}

/// The video id of a `uri`, a link or a bare id: what a blocked song setting can hold.
pub fn video_of(text: &str) -> Option<String> {
    let t = text.trim();
    if let Some(id) = t.strip_prefix("youtube:video:") {
        return is_video_id(id).then(|| id.to_string());
    }
    match parse_input(t) {
        Input::Video(id) => Some(id),
        _ => None,
    }
}

/// "3:45" or "1:02:03" as milliseconds.
pub fn clock_ms(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || !text.contains(':') {
        return None;
    }
    let mut total = 0u64;
    for part in text.split(':') {
        if part.is_empty() || part.len() > 2 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        total = total.checked_mul(60)?.checked_add(part.parse().ok()?)?;
    }
    total.checked_mul(1000)
}

/// The text of a `runs` value (`{"runs": [{"text": "a"}, {"text": "b"}]}` is "ab").
fn runs_text(v: &Value) -> String {
    if let Some(t) = v["simpleText"].as_str() {
        return t.to_string();
    }
    v["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["text"].as_str())
        .collect()
}

fn page_type(run: &Value) -> &str {
    run["navigationEndpoint"]["browseEndpoint"]["browseEndpointContextSupportedConfigs"]
        ["browseEndpointContextMusicConfig"]["pageType"]
        .as_str()
        .unwrap_or("")
}

/// What YouTube Music writes before the artist in a mixed search ("Song • Artist • Album • 3:45").
const KINDS: &[&str] = &["song", "video", "single", "ep", "album", "episode", "podcast"];

/// Artists, album and length from a subtitle's runs.
fn byline(runs: &[Value]) -> (Vec<String>, String, u64, Option<String>) {
    let mut artists = Vec::new();
    let mut album = String::new();
    for run in runs {
        let text = run["text"].as_str().unwrap_or("").trim();
        match page_type(run) {
            "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" if !text.is_empty() => artists.push(text.into()),
            "MUSIC_PAGE_TYPE_ALBUM" if album.is_empty() => album = text.into(),
            _ => {}
        }
    }
    let joined: String = runs.iter().filter_map(|r| r["text"].as_str()).collect();
    let mut parts: Vec<&str> = joined.split('•').map(str::trim).filter(|p| !p.is_empty()).collect();
    let mut kind = None;
    if parts
        .first()
        .is_some_and(|p| KINDS.contains(&p.to_ascii_lowercase().as_str()))
    {
        kind = Some(parts.remove(0).to_ascii_lowercase());
    }
    let duration = parts.iter().rev().find_map(|p| clock_ms(p)).unwrap_or(0);
    if artists.is_empty() {
        // No links to say who: the first part is the artist (split on " & " and ", " only when needed).
        if let Some(first) = parts.first().filter(|p| clock_ms(p).is_none()) {
            artists.push(first.to_string());
        }
    }
    (artists, album, duration, kind)
}

fn thumbnail(v: &Value) -> String {
    let list = v["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"]
        .as_array()
        .or_else(|| v["thumbnail"]["thumbnails"].as_array())
        .or_else(|| v["thumbnails"].as_array());
    list.and_then(|l| l.last())
        .and_then(|t| t["url"].as_str())
        .unwrap_or("")
        .to_string()
}

fn explicit(v: &Value) -> bool {
    v["badges"]
        .as_array()
        .or_else(|| v["subtitleBadges"].as_array())
        .into_iter()
        .flatten()
        .any(|b| b["musicInlineBadgeRenderer"]["icon"]["iconType"] == "MUSIC_EXPLICIT_BADGE")
}

fn watch_id(v: &Value) -> Option<String> {
    [
        &v["playlistItemData"]["videoId"],
        &v["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]
            ["playNavigationEndpoint"]["watchEndpoint"]["videoId"],
        &v["navigationEndpoint"]["watchEndpoint"]["videoId"],
        &v["onTap"]["watchEndpoint"]["videoId"],
        &v["title"]["runs"][0]["navigationEndpoint"]["watchEndpoint"]["videoId"],
        &v["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"][0]["navigationEndpoint"]
            ["watchEndpoint"]["videoId"],
    ]
    .into_iter()
    .find_map(|id| id.as_str().filter(|id| is_video_id(id)).map(str::to_string))
}

fn music_video_type(v: &Value) -> &str {
    let paths = [
        &v["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]
            ["playNavigationEndpoint"]["watchEndpoint"]["watchEndpointMusicSupportedConfigs"]
            ["watchEndpointMusicConfig"]["musicVideoType"],
        &v["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"][0]["navigationEndpoint"]
            ["watchEndpoint"]["watchEndpointMusicSupportedConfigs"]["watchEndpointMusicConfig"]["musicVideoType"],
        &v["title"]["runs"][0]["navigationEndpoint"]["watchEndpoint"]["watchEndpointMusicSupportedConfigs"]
            ["watchEndpointMusicConfig"]["musicVideoType"],
        &v["onTap"]["watchEndpoint"]["watchEndpointMusicSupportedConfigs"]["watchEndpointMusicConfig"]
            ["musicVideoType"],
    ];
    paths.into_iter().find_map(Value::as_str).unwrap_or("")
}

/// One `musicResponsiveListItemRenderer`: a song or video, or None (an album, an artist, a playlist).
fn list_item(v: &Value, shelf: &str) -> Option<Song> {
    let video_id = watch_id(v)?;
    let columns = v["flexColumns"].as_array()?;
    let column = |i: usize| {
        columns
            .get(i)
            .and_then(|c| c["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"].as_array())
    };
    let title = columns
        .first()
        .map(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
        .unwrap_or_default();
    if title.trim().is_empty() {
        return None;
    }
    let mut runs: Vec<Value> = Vec::new();
    for i in 1..columns.len() {
        if let Some(r) = column(i) {
            if !runs.is_empty() {
                runs.push(serde_json::json!({"text": " • "}));
            }
            runs.extend(r.iter().cloned());
        }
    }
    let (artists, album, mut duration_ms, kind) = byline(&runs);
    if duration_ms == 0 {
        let fixed = runs_text(&v["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"]);
        duration_ms = clock_ms(&fixed).unwrap_or(0);
    }
    let video_type = music_video_type(v);
    let song = video_type == "MUSIC_VIDEO_TYPE_ATV"
        || kind.as_deref() == Some("song")
        || (kind.is_none() && video_type.is_empty() && shelf.eq_ignore_ascii_case("songs"));
    Some(Song {
        video_id,
        title: title.trim().to_string(),
        artists,
        album,
        duration_ms,
        explicit: explicit(v),
        song,
        cover: thumbnail(v),
    })
}

/// The top result card (`musicCardShelfRenderer`), when it is a song or video.
fn card(v: &Value) -> Option<Song> {
    let video_id = watch_id(v)?;
    let title = runs_text(&v["title"]);
    if title.trim().is_empty() {
        return None;
    }
    let runs = v["subtitle"]["runs"].as_array().cloned().unwrap_or_default();
    let (artists, album, duration_ms, kind) = byline(&runs);
    let video_type = music_video_type(v);
    Some(Song {
        video_id,
        title: title.trim().to_string(),
        artists,
        album,
        duration_ms,
        explicit: explicit(v),
        song: video_type == "MUSIC_VIDEO_TYPE_ATV" || kind.as_deref() == Some("song"),
        cover: thumbnail(v),
    })
}

/// The songs and videos of a YouTube Music search answer, in the order shown (top result first),
/// each once. Albums, artists and playlists have no video and are left out.
pub fn search_results(answer: &Value) -> Vec<Song> {
    fn walk(v: &Value, shelf: &str, out: &mut Vec<Song>, depth: u32) {
        if depth > 40 {
            return;
        }
        match v {
            Value::Object(o) => {
                if let Some(c) = o.get("musicCardShelfRenderer") {
                    if let Some(s) = card(c) {
                        out.push(s);
                    }
                    // A card can list more under it.
                    walk(&c["contents"], shelf, out, depth + 1);
                    return;
                }
                if let Some(s) = o.get("musicShelfRenderer") {
                    let title = runs_text(&s["title"]);
                    walk(&s["contents"], &title, out, depth + 1);
                    return;
                }
                if let Some(item) = o.get("musicResponsiveListItemRenderer") {
                    if let Some(s) = list_item(item, shelf) {
                        out.push(s);
                    }
                    return;
                }
                for x in o.values() {
                    walk(x, shelf, out, depth + 1);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, shelf, out, depth + 1)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(answer, "", &mut out, 0);
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert(s.video_id.clone()));
    out
}

/// The best result for `query`: by the shared matcher, songs before videos, then YouTube Music's order.
pub fn best(query: &str, results: &[Song]) -> Option<Song> {
    let tracks: Vec<crate::spotify::Track> = results
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut t = s.track();
            // The matcher breaks ties by popularity: a song outranks a video, the top result the rest.
            t.popularity = if s.song { 100 } else { 0 } + if i == 0 { 20 } else { 0 };
            t
        })
        .collect();
    let pick = crate::spotify::best(query, tracks)?;
    results.iter().find(|s| uri(&s.video_id) == pick.uri).cloned()
}

/// A song in the player's queue.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    /// Its place in Pear Desktop's queue (what `DELETE /queue/{index}` takes).
    pub index: usize,
    pub song: Song,
    pub selected: bool,
}

/// The player queue: every item, and which one plays.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub items: Vec<QueueItem>,
    pub current: Option<usize>,
}

impl Queue {
    /// The items after the one that plays (all of them when nothing does).
    pub fn upcoming(&self) -> &[QueueItem] {
        let start = self.current.map_or(0, |c| c + 1);
        self.items.get(start..).unwrap_or(&[])
    }

    /// Where a video is, after the one that plays.
    pub fn position_of(&self, video_id: &str) -> Option<usize> {
        let start = self.current.map_or(0, |c| c + 1);
        self.items
            .iter()
            .skip(start)
            .find(|i| i.song.video_id == video_id)
            .map(|i| i.index)
    }
}

/// The renderer of a queue item: plain, or wrapped (an item with other versions to pick from).
fn queue_renderer(item: &Value) -> Option<&Value> {
    let plain = &item["playlistPanelVideoRenderer"];
    if plain.is_object() {
        return Some(plain);
    }
    let wrapped = &item["playlistPanelVideoWrapperRenderer"]["primaryRenderer"]["playlistPanelVideoRenderer"];
    wrapped.is_object().then_some(wrapped)
}

/// `GET /api/v1/queue`: `{"items": [...]}`, or nothing (204) for an empty queue.
pub fn queue(answer: &Value) -> Queue {
    let mut out = Queue::default();
    for (index, item) in answer["items"].as_array().into_iter().flatten().enumerate() {
        let Some(r) = queue_renderer(item) else { continue };
        let Some(video_id) = r["videoId"].as_str().filter(|id| is_video_id(id)) else {
            continue;
        };
        let by = r["longBylineText"]["runs"]
            .as_array()
            .or_else(|| r["shortBylineText"]["runs"].as_array())
            .cloned()
            .unwrap_or_default();
        let (mut artists, album, _, _) = byline(&by);
        if artists.is_empty() {
            let short = runs_text(&r["shortBylineText"]);
            if !short.is_empty() {
                artists.push(short);
            }
        }
        let selected = r["selected"].as_bool() == Some(true);
        if selected {
            out.current = Some(out.items.len());
        }
        out.items.push(QueueItem {
            index,
            song: Song {
                video_id: video_id.to_string(),
                title: runs_text(&r["title"]),
                artists,
                album,
                duration_ms: clock_ms(&runs_text(&r["lengthText"])).unwrap_or(0),
                explicit: explicit(r),
                song: true,
                cover: thumbnail(r),
            },
            selected,
        });
    }
    // `current` is the place in `items`, which can differ from the queue index when an item was skipped.
    out
}

/// What plays (`GET /api/v1/song`, or `song` in a WebSocket message).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playing {
    pub song: Song,
    pub paused: bool,
    pub position_ms: u64,
}

pub fn playing(v: &Value) -> Option<Playing> {
    let video_id = v["videoId"].as_str().filter(|id| is_video_id(id))?;
    let seconds = |k: &str| v[k].as_f64().filter(|n| n.is_finite() && *n > 0.0).unwrap_or(0.0);
    let artist = v["artist"].as_str().unwrap_or("").trim();
    Some(Playing {
        song: Song {
            video_id: video_id.into(),
            title: v["title"]
                .as_str()
                .or_else(|| v["alternativeTitle"].as_str())
                .unwrap_or("")
                .into(),
            artists: if artist.is_empty() {
                Vec::new()
            } else {
                vec![artist.into()]
            },
            album: v["album"].as_str().unwrap_or("").into(),
            duration_ms: (seconds("songDuration") * 1000.0) as u64,
            explicit: false,
            song: v["mediaType"].as_str().is_none_or(|t| t == "AUDIO"),
            cover: v["imageSrc"].as_str().unwrap_or("").into(),
        },
        paused: v["isPaused"].as_bool().unwrap_or(false),
        position_ms: (seconds("elapsedSeconds") * 1000.0) as u64,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links_ids_and_words_read_as_what_they_are() {
        let v = |s: &str| Input::Video(s.into());
        for (text, want) in [
            ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", v("dQw4w9WgXcQ")),
            (
                "https://music.youtube.com/watch?v=dQw4w9WgXcQ&feature=share",
                v("dQw4w9WgXcQ"),
            ),
            ("m.youtube.com/watch?v=dQw4w9WgXcQ", v("dQw4w9WgXcQ")),
            ("https://youtu.be/dQw4w9WgXcQ?si=abc", v("dQw4w9WgXcQ")),
            ("https://youtube.com/shorts/dQw4w9WgXcQ", v("dQw4w9WgXcQ")),
            ("https://www.youtube.com/embed/dQw4w9WgXcQ", v("dQw4w9WgXcQ")),
            ("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ", v("dQw4w9WgXcQ")),
            ("https://www.youtube.com/live/dQw4w9WgXcQ", v("dQw4w9WgXcQ")),
            (
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL1234567890&index=3",
                v("dQw4w9WgXcQ"),
            ),
            (
                "https://www.youtube.com/watch?list=PL1234&v=dQw4w9WgXcQ",
                v("dQw4w9WgXcQ"),
            ),
            ("dQw4w9WgXcQ", v("dQw4w9WgXcQ")),
            ("yt:dQw4w9WgXcQ", v("dQw4w9WgXcQ")),
            (
                "https://www.youtube.com/playlist?list=PLx0sYbCqOb8TBPRdmBHs5Iftvv9TPboYG",
                Input::Unsupported("playlist"),
            ),
            (
                "https://music.youtube.com/watch?list=RDAMVM",
                Input::Unsupported("playlist"),
            ),
            ("https://www.youtube.com/@someone", Input::Unsupported("channel")),
            ("https://www.youtube.com/channel/UC123", Input::Unsupported("channel")),
            ("https://youtu.be/short", Input::Unsupported("link")),
            ("https://open.spotify.com/track/abc", Input::Unsupported("link")),
            ("yt:nope", Input::Unsupported("link")),
            ("masterpiece", Input::Search("masterpiece".into())),
            ("Firestarter", Input::Search("Firestarter".into())),
            (
                "bohemian rhapsody queen",
                Input::Search("bohemian rhapsody queen".into()),
            ),
            (
                "never gonna give you up - rick astley",
                Input::Search("never gonna give you up - rick astley".into()),
            ),
            ("   ", Input::Empty),
        ] {
            assert_eq!(parse_input(text), want, "{text}");
        }
        assert_eq!(video_of("youtube:video:dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(video_of("https://youtu.be/dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(video_of("masterpiece").as_deref(), None);
    }

    #[test]
    fn clock_text_is_read_as_milliseconds() {
        assert_eq!(clock_ms("3:45"), Some(225_000));
        assert_eq!(clock_ms("1:02:03"), Some(3_723_000));
        assert_eq!(clock_ms("12"), None);
        assert_eq!(clock_ms("1.2M plays"), None);
        assert_eq!(clock_ms("a:b"), None);
    }

    fn run(text: &str) -> Value {
        json!({"text": text})
    }
    fn artist_run(text: &str) -> Value {
        json!({"text": text, "navigationEndpoint": {"browseEndpoint": {"browseEndpointContextSupportedConfigs":
            {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}})
    }
    fn album_run(text: &str) -> Value {
        json!({"text": text, "navigationEndpoint": {"browseEndpoint": {"browseEndpointContextSupportedConfigs":
            {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ALBUM"}}}}})
    }

    /// A search list item as YouTube Music sends it.
    pub(crate) fn item(id: Option<&str>, title: &str, byline: Vec<Value>, video_type: &str, explicit: bool) -> Value {
        let mut v = json!({"flexColumns": [
            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": title}]}}},
            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": byline}}}
        ]});
        if let Some(id) = id {
            v["playlistItemData"] = json!({"videoId": id});
            v["overlay"] = json!({"musicItemThumbnailOverlayRenderer": {"content": {"musicPlayButtonRenderer":
                {"playNavigationEndpoint": {"watchEndpoint": {"videoId": id, "watchEndpointMusicSupportedConfigs":
                    {"watchEndpointMusicConfig": {"musicVideoType": video_type}}}}}}}});
        }
        if explicit {
            v["badges"] = json!([{"musicInlineBadgeRenderer": {"icon": {"iconType": "MUSIC_EXPLICIT_BADGE"}}}]);
        }
        json!({"musicResponsiveListItemRenderer": v})
    }

    /// A search answer: a top result card, a Songs shelf and a Videos shelf, an album and an artist.
    pub(crate) fn search_answer() -> Value {
        let song = |id, title: &str, artist: &str, len: &str, explicit| {
            item(
                Some(id),
                title,
                vec![
                    run("Song"),
                    run(" • "),
                    artist_run(artist),
                    run(" • "),
                    album_run("Album"),
                    run(" • "),
                    run(len),
                ],
                "MUSIC_VIDEO_TYPE_ATV",
                explicit,
            )
        };
        json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [
            {"musicCardShelfRenderer": {
                "title": {"runs": [{"text": "Never Gonna Give You Up (Live)", "navigationEndpoint": {"watchEndpoint": {"videoId": "liveVersio1",
                    "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_UGC"}}}}}]},
                "subtitle": {"runs": [run("Video"), run(" • "), artist_run("Rick Astley"), run(" • "), run("4:10")]}
            }},
            {"musicShelfRenderer": {"title": {"runs": [{"text": "Songs"}]}, "contents": [
                song("dQw4w9WgXcQ", "Never Gonna Give You Up", "Rick Astley", "3:34", false),
                song("explicit001", "Never Gonna Give You Up (Explicit)", "Someone Else", "2:00", true),
            ]}},
            {"musicShelfRenderer": {"title": {"runs": [{"text": "Albums"}]}, "contents": [
                item(None, "Whenever You Need Somebody", vec![run("Album"), run(" • "), artist_run("Rick Astley")], "", false),
            ]}},
            {"musicShelfRenderer": {"title": {"runs": [{"text": "Videos"}]}, "contents": [
                item(Some("officialVid"), "Rick Astley - Never Gonna Give You Up (Official Video)",
                    vec![run("Video"), run(" • "), artist_run("Rick Astley"), run(" • "), run("1.6B views"), run(" • "), run("3:33")],
                    "MUSIC_VIDEO_TYPE_OMV", false),
                song("dQw4w9WgXcQ", "Never Gonna Give You Up", "Rick Astley", "3:34", false),
            ]}},
        ]}}}}]}}})
    }

    #[test]
    fn search_answers_give_songs_and_videos_and_the_best_is_the_song() {
        let results = search_results(&search_answer());
        let ids: Vec<&str> = results.iter().map(|s| s.video_id.as_str()).collect();
        assert_eq!(
            ids,
            ["liveVersio1", "dQw4w9WgXcQ", "explicit001", "officialVid"],
            "albums have no video, each once"
        );
        let song = &results[1];
        assert_eq!(song.title, "Never Gonna Give You Up");
        assert_eq!(song.artists, ["Rick Astley"]);
        assert_eq!(song.album, "Album");
        assert_eq!(song.duration_ms, 214_000);
        assert!(song.song && !song.explicit);
        assert!(results[2].explicit);
        assert!(!results[0].song && !results[3].song);
        assert_eq!(results[0].duration_ms, 250_000);
        let picked = best("never gonna give you up rick astley", &results).unwrap();
        assert_eq!(
            picked.video_id, "dQw4w9WgXcQ",
            "the song, not the live top result or the video"
        );
        assert!(best("something nobody sang", &results).is_none());
        assert!(search_results(&json!({})).is_empty());
    }

    #[test]
    fn a_byline_without_links_still_names_the_artist() {
        let v = json!({"contents": [item(Some("abcdefghijk"), "Title", vec![run("Artist Name"), run(" • "), run("2:05")], "", false)]});
        let r = search_results(&v);
        assert_eq!(r[0].artists, ["Artist Name"]);
        assert_eq!(r[0].duration_ms, 125_000);
    }

    pub(crate) fn queue_item(id: &str, title: &str, artist: &str, len: &str, selected: bool, wrapped: bool) -> Value {
        let r = json!({"videoId": id, "title": {"runs": [{"text": title}]},
            "shortBylineText": {"runs": [{"text": artist}]},
            "longBylineText": {"runs": [artist_run(artist), run(" • "), album_run("Album"), run(" • "), run("2020")]},
            "lengthText": {"runs": [{"text": len}]}, "selected": selected,
            "thumbnail": {"thumbnails": [{"url": "small"}, {"url": "big"}]}});
        if wrapped {
            json!({"playlistPanelVideoWrapperRenderer": {"primaryRenderer": {"playlistPanelVideoRenderer": r}}})
        } else {
            json!({"playlistPanelVideoRenderer": r})
        }
    }

    #[test]
    fn the_queue_reads_plain_and_wrapped_items_and_the_one_that_plays() {
        let q = queue(&json!({"items": [
            queue_item("aaaaaaaaaaa", "One", "A", "3:00", false, false),
            queue_item("bbbbbbbbbbb", "Two", "B", "2:30", true, true),
            {"automixPreviewVideoRenderer": {}},
            queue_item("ccccccccccc", "Three", "C", "4:00", false, false),
        ]}));
        assert_eq!(q.items.len(), 3);
        assert_eq!(q.current, Some(1));
        assert_eq!(q.items[1].song.title, "Two");
        assert_eq!(q.items[1].song.artists, ["B"]);
        assert_eq!(q.items[1].song.album, "Album");
        assert_eq!(q.items[1].song.cover, "big");
        assert_eq!(
            q.items[2].index, 3,
            "the index Pear Desktop counts, past the item that is not a song"
        );
        assert_eq!(q.upcoming().len(), 1);
        assert_eq!(q.position_of("ccccccccccc"), Some(3));
        assert_eq!(q.position_of("aaaaaaaaaaa"), None, "before the one that plays");
        assert!(queue(&Value::Null).items.is_empty());
    }

    #[test]
    fn the_song_that_plays_is_read_in_milliseconds() {
        let p = playing(
            &json!({"title": "T", "artist": "A", "album": null, "imageSrc": "img", "isPaused": true,
            "songDuration": 200, "elapsedSeconds": 12.5, "videoId": "dQw4w9WgXcQ", "mediaType": "AUDIO"}),
        )
        .unwrap();
        assert_eq!(p.song.duration_ms, 200_000);
        assert_eq!(p.position_ms, 12_500);
        assert!(p.paused);
        assert_eq!(p.song.cover, "img");
        assert!(playing(&json!({"title": "no id"})).is_none());
    }
}
