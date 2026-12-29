//! Chat link previews. Only a reader asks for details. Never dereference a chat message.
use crate::{engine::Engine, http, Config};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

pub(super) const SITES: [(&str, &str); 6] = [
    ("twitch", "Twitch"),
    ("youtube", "YouTube"),
    ("spotify", "Spotify"),
    ("kick", "Kick"),
    ("tiktok", "TikTok"),
    ("soundcloud", "SoundCloud"),
];

#[derive(Clone, Debug)]
struct Link {
    site: &'static str,
    kind: &'static str,
    url: String,
}

fn slug(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn number(s: &str) -> bool {
    s.len() <= 20 && s.parse::<u64>().is_ok_and(|n| n != 0) && s.as_bytes()[0].is_ascii_digit()
}

fn field<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    let mut values = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter(|(k, _)| *k == key);
    let (_, value) = values.next()?;
    values.next().is_none().then_some(value)
}

fn authority(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let (host, path) = rest.split_once('/')?;
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        || url.bytes().any(|b| b.is_ascii_control() || matches!(b, b' ' | b'\\'))
    {
        return None;
    }
    Some((scheme, host, path))
}

fn recognize(word: &str) -> Option<Link> {
    let (scheme, host, path) = authority(word)?;
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")) {
        return None;
    }
    let path = path.split('#').next()?;
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let path = path.strip_suffix('/').unwrap_or(path);
    let mut split = path.split('/');
    let (a, b, c, d) = (split.next()?, split.next(), split.next(), split.next());
    if d.is_some() {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let (site, kind, url) = match host.as_str() {
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be" => {
            let id = match (host.as_str(), a, b, c) {
                ("youtu.be", id, None, None) => id,
                ("youtu.be", ..) => return None,
                (_, "watch", None, None) => field(query, "v")?,
                (_, "shorts" | "live", Some(id), None) => id,
                (_, "playlist", None, None) => {
                    let list = field(query, "list")?;
                    if !slug(list) || !(12..=80).contains(&list.len()) {
                        return None;
                    }
                    return Some(Link {
                        site: "youtube",
                        kind: "playlist",
                        url: format!("https://www.youtube.com/playlist?list={list}"),
                    });
                }
                _ => return None,
            };
            if id.len() != 11 || !slug(id) {
                return None;
            }
            ("youtube", "video", format!("https://www.youtube.com/watch?v={id}"))
        }
        "clips.twitch.tv" | "twitch.tv" | "www.twitch.tv" | "m.twitch.tv" => {
            let id = match (host.as_str(), a, b, c) {
                ("clips.twitch.tv", id, None, None) => id,
                ("clips.twitch.tv", ..) => return None,
                (_, "videos", Some(id), None) if number(id) => {
                    return Some(Link {
                        site: "twitch",
                        kind: "video",
                        url: format!("https://www.twitch.tv/videos/{id}"),
                    })
                }
                (_, name, Some("clip"), Some(id)) if slug(name) && !name.contains('-') && name.len() <= 25 => id,
                _ => return None,
            };
            if !slug(id) || !(6..=128).contains(&id.len()) {
                return None;
            }
            ("twitch", "clip", format!("https://clips.twitch.tv/{id}"))
        }
        "open.spotify.com" => {
            let (kind, id) = match (a, b, c) {
                (kind, Some(id), None) => (kind, id),
                (lang, Some(kind), Some(id))
                    if lang
                        .strip_prefix("intl-")
                        .is_some_and(|l| l.len() == 2 && l.bytes().all(|b| b.is_ascii_alphabetic())) =>
                {
                    (kind, id)
                }
                _ => return None,
            };
            let kind = ["track", "album", "playlist", "artist", "episode", "show"]
                .into_iter()
                .find(|k| *k == kind)?;
            if id.len() != 22 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return None;
            }
            ("spotify", kind, format!("https://open.spotify.com/{kind}/{id}"))
        }
        "kick.com" | "www.kick.com" if slug(a) && a.len() <= 32 => {
            let (channel, id) = match (a, b, c) {
                ("clips", Some(id), None) => (String::new(), id),
                (_, Some("clips"), Some(id)) => (format!("{a}/"), id),
                (_, None | Some("clips"), None) => (format!("{a}/"), field(query, "clip")?),
                _ => return None,
            };
            let code = id.strip_prefix("clip_")?;
            if code.len() != 26 || !code.bytes().all(|b| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(&b)) {
                return None;
            }
            ("kick", "clip", format!("https://kick.com/{channel}clips/{id}"))
        }
        "www.tiktok.com" | "tiktok.com" | "m.tiktok.com" if b == Some("video") => {
            let name = a.strip_prefix('@')?;
            let id = c?;
            if name.is_empty()
                || name.len() > 24
                || name.ends_with('.')
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
                || !number(id)
                || !(15..=20).contains(&id.len())
            {
                return None;
            }
            ("tiktok", "video", format!("https://www.tiktok.com/{a}/video/{id}"))
        }
        "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com" if slug(a) && a.len() <= 64 => {
            let (kind, slug_id) = match (b, c) {
                (Some("sets"), Some(set)) => ("playlist", set),
                (Some("sets" | "tracks" | "likes" | "followers" | "following" | "reposts" | "albums"), None) => {
                    return None
                }
                (Some(track), None) => ("track", track),
                _ => return None,
            };
            if !slug(slug_id)
                || slug_id.len() > 255
                || matches!(a, "discover" | "search" | "you" | "charts" | "settings" | "stream")
            {
                return None;
            }
            ("soundcloud", kind, format!("https://soundcloud.com/{path}"))
        }
        _ => return None,
    };
    Some(Link { site, kind, url })
}

// This list also selects downloads which must stay on their original host in the shared picture cache.
pub(super) fn picture_site(url: &str) -> Option<&'static str> {
    let ("https", host, path) = authority(url)? else {
        return None;
    };
    if path.is_empty() {
        return None;
    }
    match host {
        "i.ytimg.com" => Some("youtube"),
        "i.scdn.co" => Some("spotify"),
        "clips-media-assets2.twitch.tv" | "clips-media-assets.twitch.tv" | "static-cdn.jtvnw.net" => Some("twitch"),
        "clips.kick.com" | "files.kick.com" => Some("kick"),
        "i1.sndcdn.com" | "i2.sndcdn.com" => Some("soundcloud"),
        _ if host.ends_with(".spotifycdn.com") => Some("spotify"),
        _ if host.ends_with(".tiktokcdn.com")
            || host.ends_with(".tiktokcdn-us.com")
            || host.ends_with(".tiktokcdn-eu.com") =>
        {
            Some("tiktok")
        }
        _ => None,
    }
}

#[derive(Debug, Default)]
struct Details {
    title: String,
    by: String,
    thumb: String,
    duration: u64,
}

fn label(v: &Value) -> String {
    v.as_str()
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

fn details(link: &Link, data: &Value) -> Option<Details> {
    let (item, by) = match link.site {
        "twitch" => {
            let v = &data["data"][0];
            (
                v,
                if link.kind == "clip" {
                    &v["creator_name"]
                } else {
                    &v["user_name"]
                },
            )
        }
        "kick" => {
            let v = &data["clip"];
            if v["privacy"] != "public" {
                return None;
            }
            (v, &v["creator"]["username"])
        }
        _ => (data, &data["author_name"]),
    };
    let mut title = label(&item["title"]);
    if title.is_empty() {
        return None;
    }
    let by = label(by);
    if link.site == "soundcloud" && !by.is_empty() {
        if let Some(short) = title.strip_suffix(&format!(" by {by}")) {
            title.truncate(short.len());
        }
    }
    let thumb = item["thumbnail_url"]
        .as_str()
        .filter(|u| u.len() <= 2048 && picture_site(u) == Some(link.site))
        .unwrap_or_default();
    let thumb = if link.site == "twitch" && link.kind == "video" {
        thumb.replace("%{width}", "320").replace("%{height}", "180")
    } else {
        thumb.to_owned()
    };
    let duration = match &item["duration"] {
        Value::String(s) if link.site == "twitch" && s.len() <= 14 => crate::engine::twitch_seconds(s),
        n => n.as_f64().unwrap_or_default().round() as u64,
    };
    Some(Details {
        title,
        by,
        thumb,
        duration,
    })
}

fn enabled(c: &Config, site: &str) -> bool {
    !crate::memory_saver() && c.window.chat_links && !c.window.chat_links_off.iter().any(|s| s == site)
}

pub(super) fn twitch_available(c: &Config) -> bool {
    super::modules::on(c, "twitch") && twitch_token(c).is_some()
}

fn twitch_token(c: &Config) -> Option<&str> {
    [&c.twitch.broadcaster, &c.twitch.bot]
        .into_iter()
        .flatten()
        .map(|a| a.token.access_token.as_str())
        .find(|s| !s.is_empty())
}

fn endpoint(link: &Link) -> String {
    let id = link.url.rsplit('/').next().unwrap_or_default();
    let base = match link.site {
        "youtube" => "https://www.youtube.com/oembed?format=json&url=",
        "spotify" => "https://open.spotify.com/oembed?url=",
        "soundcloud" => "https://soundcloud.com/oembed?format=json&url=",
        "tiktok" => "https://www.tiktok.com/oembed?url=",
        "kick" => return format!("https://kick.com/api/v2/clips/{id}"),
        "twitch" => return format!("{}/{}s?id={id}", crate::twitch::HELIX_URL, link.kind),
        _ => unreachable!(),
    };
    format!("{base}{}", crate::commands::url_encode(&link.url))
}

// Only a transient error gets another attempt. Successful but empty replies include private items.
fn response(link: &Link, reply: Result<http::Response, String>) -> Result<Option<Details>, Duration> {
    let r = reply.map_err(|_| Duration::ZERO)?;
    match r.status {
        200 => serde_json::from_slice(&r.body)
            .map(|v| details(link, &v))
            .map_err(|_| Duration::ZERO),
        408 | 429 | 500..=599 => Err(http::retry_after(&r.headers).unwrap_or_default()),
        _ => Ok(None),
    }
}

fn retry(retries: &mut u32, wait: Duration) -> Option<Duration> {
    (*retries < 2 && wait <= Duration::from_secs(30)).then(|| http::reconnect_delay(retries, 8).max(wait))
}

async fn fetch(engine: &Engine, link: &Link) -> Option<Details> {
    let url = endpoint(link);
    let mut retries = 0;
    loop {
        let mut headers = vec![];
        if link.site == "twitch" {
            if !engine.uses("twitch") {
                return None;
            }
            let config = engine.config();
            let token = twitch_token(&config)?;
            headers.push(("Client-Id".into(), crate::twitch::client_id()));
            headers.push(("Authorization".into(), format!("Bearer {token}")));
        }
        match response(link, http::small_get(&url, &headers, 64 * 1024).await) {
            Ok(details) => return details,
            Err(wait) => tokio::time::sleep(retry(&mut retries, wait)?).await,
        }
    }
}

const MAX: usize = 256;
const WORKERS: usize = 3;
enum State {
    Waiting,
    Loading,
    Done(Option<Details>),
}
struct Entry {
    seq: u64,
    state: State,
    site: &'static str,
    kind: &'static str,
}

#[derive(Default)]
struct Cache {
    items: HashMap<String, Entry>,
    workers: usize,
    oldest: u64,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
    static REV: Cell<u64> = const {Cell::new(0)};
}

pub(super) fn revision() -> u64 {
    REV.get()
}

impl Cache {
    // A full redraw visits the oldest lines first. Don't let those evict newer cards and
    // trigger another round of requests on every completion.
    fn queue(&mut self, link: &Link, seq: u64) -> bool {
        if let Some(item) = self.items.get_mut(&link.url) {
            item.seq = item.seq.max(seq);
            return false;
        }
        if self.items.len() >= MAX {
            if seq <= self.oldest {
                return false;
            }
            let Some((old, entry)) = self
                .items
                .iter()
                .filter(|(_, e)| !matches!(e.state, State::Loading))
                .min_by_key(|(_, e)| e.seq)
            else {
                return false;
            };
            if seq <= entry.seq {
                return false;
            }
            self.oldest = entry.seq;
            self.items.remove(&old.clone());
        }
        self.items.insert(
            link.url.clone(),
            Entry {
                seq,
                state: State::Waiting,
                site: link.site,
                kind: link.kind,
            },
        );
        if self.workers == WORKERS {
            return false;
        }
        self.workers += 1;
        true
    }

    fn next(&mut self) -> Option<Link> {
        let Some((url, item)) = self
            .items
            .iter_mut()
            .filter(|(_, e)| matches!(e.state, State::Waiting))
            .max_by_key(|(_, e)| e.seq)
        else {
            self.workers -= 1;
            return None;
        };
        item.state = State::Loading;
        Some(Link {
            url: url.clone(),
            site: item.site,
            kind: item.kind,
        })
    }
}

async fn work(engine: Rc<Engine>) {
    let mut config = engine.subscribe_config();
    while let Some(link) = CACHE.with_borrow_mut(Cache::next) {
        let request = fetch(&engine, &link);
        tokio::pin!(request);
        let answer = loop {
            if !enabled(&config.borrow_and_update(), link.site) {
                break None;
            }
            tokio::select! {
                result=&mut request => break Some(result),
                _=config.changed()=>{}
            }
        };
        CACHE.with_borrow_mut(|cache| {
            if let Some(details) = answer {
                if let Some(entry) = cache.items.get_mut(&link.url) {
                    entry.state = State::Done(details);
                }
            } else {
                cache.items.remove(&link.url);
            }
        });
        REV.set(revision().wrapping_add(1));
        crate::host::chat();
        super::floating::LINKS.notify_waiters();
    }
}

fn model(link: &Link, entry: Option<&Entry>) -> Value {
    let (state, info) = match entry.map(|item| &item.state) {
        Some(State::Waiting | State::Loading) => ("pending", None),
        Some(State::Done(Some(info))) => ("ready", Some(info)),
        _ => ("plain", None),
    };
    let empty = Details::default();
    let info = info.unwrap_or(&empty);
    let name = SITES.iter().find(|(site, _)| *site == link.site).unwrap().1;
    json!({"url":link.url,"site":link.site,"kind":link.kind,"siteName":name,"state":state,
           "title":info.title,"by":info.by,"thumb":info.thumb,"duration":info.duration})
}

pub(super) fn cards(engine: &Rc<Engine>, text: &str, seq: u64, read: bool) -> Vec<Value> {
    let mut cards = Vec::new();
    if !text.contains("://") || crate::memory_saver() {
        return cards;
    }
    let config = engine.config();
    if !config.window.chat_links {
        return cards;
    }
    for word in text.split_whitespace() {
        let word = word
            .trim_start_matches(['(', '[', '<', '"', '\''])
            .trim_end_matches([')', ']', '>', '"', '\'', '.', ',', '!', ';', ':']);
        let Some(link) = recognize(word) else {
            continue;
        };
        if !enabled(&config, link.site) || cards.iter().any(|card: &Value| card["url"] == link.url) {
            continue;
        }
        let ask = read && (link.site != "twitch" || twitch_available(&config));
        cards.push(CACHE.with_borrow_mut(|cache| {
            if ask && cache.queue(&link, seq) {
                tokio::task::spawn_local(work(engine.clone()));
            }
            model(&link, cache.items.get(&link.url))
        }));
        if cards.len() == 2 {
            break;
        }
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    const TRACK: &str = "https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC";
    const CLIP: &str = "https://clips.twitch.tv/AwkwardHelplessSalamanderSwiftRage";
    const KICK: &str = "https://kick.com/xqc/clips/clip_01H811MXG4FBR62FXPE1AXABDH";
    const TIKTOK: &str = "https://www.tiktok.com/@scout2015/video/6718335390845095173";

    #[test]
    fn aliases_are_one_address_and_only_the_item_id_survives() {
        for (url, expected) in [
            ("HTTP://YOUTU.BE/dQw4w9WgXcQ?si=other#hash", VIDEO),
            ("https://music.youtube.com/watch?list=ignored&v=dQw4w9WgXcQ&t=42", VIDEO),
            ("https://youtube.com/shorts/dQw4w9WgXcQ/", VIDEO),
            ("https://m.youtube.com/live/dQw4w9WgXcQ", VIDEO),
            (
                "https://youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI&si=test",
                "https://www.youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI",
            ),
            (
                "https://m.twitch.tv/ana/clip/AwkwardHelplessSalamanderSwiftRage?tt_medium=a",
                CLIP,
            ),
            ("https://twitch.tv/videos/123?t=12", "https://www.twitch.tv/videos/123"),
            (
                "https://open.spotify.com/intl-pt/track/4uLU6hMCjMI75M1A2tKUQC?si=ignore",
                TRACK,
            ),
            ("https://kick.com/xqc?clip=clip_01H811MXG4FBR62FXPE1AXABDH", KICK),
            ("https://tiktok.com/@scout2015/video/6718335390845095173?_t=a", TIKTOK),
            (
                "https://m.soundcloud.com/forss/sets/soulhack?utm_source=test",
                "https://soundcloud.com/forss/sets/soulhack",
            ),
        ] {
            let link = recognize(url).unwrap();
            assert_eq!(link.url, expected);
            assert_eq!(recognize(&link.url).unwrap().url, expected);
            assert!(!endpoint(&link).contains("utm_source"));
        }
        for kind in ["track", "playlist", "album", "episode", "show", "artist"] {
            assert_eq!(recognize(&TRACK.replace("track", kind)).unwrap().kind, kind);
        }
    }

    #[test]
    fn reject_lookalikes_credentials_ports_and_bad_ids() {
        for url in [
            "https://youtube.com.evil.net/watch?v=dQw4w9WgXcQ",
            "https://user@youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com@evil.org/watch?v=dQw4w9WgXcQ",
            "https://youtube.com:443/watch?v=dQw4w9WgXcQ",
            "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?v=dQw4w9WgXcQ&v=another",
            "https://youtube.com//watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?v=dQw4w9WgXcQ/extra",
            "https://youtu.be/dQw4w9WgXc",
            "file://youtu.be/dQw4w9WgXcQ",
            "https://clips.twitch.tv/../foo",
            "https://twitch.tv/videos/+12",
            "https://open.spotify.com/intl-en/track/4uLU6hMCjMI75M1A2tKUQ-",
            "https://open.spotify.com/user/4uLU6hMCjMI75M1A2tKUQC",
            "https://kick.com/name/clips/clip_invalid",
            "https://www.tiktok.com/@evil/video/12",
            "https://soundcloud.com/forss/%2f",
            "https://soundcloud.com/search/sounds",
            "https://soundcloud.com/forss/likes",
        ] {
            assert!(recognize(url).is_none(), "{url}");
        }
    }

    #[test]
    fn provider_replies_supply_only_plain_text_and_their_own_pictures() {
        for (url, reply, title, author, seconds, image) in [
            (
                VIDEO,
                json!({"title":"Song","author_name":"Rick Astley","thumbnail_url":"https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"}),
                "Song",
                "Rick Astley",
                0,
                "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
            ),
            (
                TRACK,
                json!({"title":"Never Gonna Give You Up","thumbnail_url":"https://image-cdn-ak.spotifycdn.com/image/cover"}),
                "Never Gonna Give You Up",
                "",
                0,
                "https://image-cdn-ak.spotifycdn.com/image/cover",
            ),
            (
                TIKTOK,
                json!({"title":"Clip","author_name":"Sam","thumbnail_url":"https://p16.tiktokcdn.com/p.jpg"}),
                "Clip",
                "Sam",
                0,
                "https://p16.tiktokcdn.com/p.jpg",
            ),
            (
                "https://soundcloud.com/forss/flickermood",
                json!({"title":"Flickermood by Forss","author_name":"Forss","thumbnail_url":"https://i1.sndcdn.com/art.jpg"}),
                "Flickermood",
                "Forss",
                0,
                "https://i1.sndcdn.com/art.jpg",
            ),
            (
                KICK,
                json!({"clip":{"title":"soda","privacy":"public","creator":{"username":"Wasab7i"},"duration":30,"thumbnail_url":"https://clips.kick.com/a.png"}}),
                "soda",
                "Wasab7i",
                30,
                "https://clips.kick.com/a.png",
            ),
            (
                CLIP,
                json!({"data":[{"title":"Clip","creator_name":"Ana","duration":13.2,"thumbnail_url":"https://clips-media-assets2.twitch.tv/a.jpg"}]}),
                "Clip",
                "Ana",
                13,
                "https://clips-media-assets2.twitch.tv/a.jpg",
            ),
            (
                "https://twitch.tv/videos/123",
                json!({"data":[{"title":"Stream","user_name":"Sam","duration":"1h2m3s","thumbnail_url":"https://static-cdn.jtvnw.net/video-%{width}x%{height}.jpg"}]}),
                "Stream",
                "Sam",
                3723,
                "https://static-cdn.jtvnw.net/video-320x180.jpg",
            ),
        ] {
            let d = details(&recognize(url).unwrap(), &reply).unwrap();
            assert_eq!(
                (d.title.as_str(), d.by.as_str(), d.duration, d.thumb.as_str()),
                (title, author, seconds, image)
            );
        }
        assert!(details(
            &recognize(TIKTOK).unwrap(),
            &json!({"embed_type":"video","embed_product_id":"6718335390845095173","html":"<iframe>"})
        )
        .is_none());
        assert!(details(
            &recognize(KICK).unwrap(),
            &json!({"clip":{"privacy":"private","title":"Hidden"}})
        )
        .is_none());
        for url in [
            "https://i.ytimg.com.evil.net/x",
            "https://user@i.ytimg.com/x",
            "http://i.ytimg.com/x",
            "https://i.ytimg.com:443/x",
            "https://i.scdn.co/x",
            "https://i.ytimg.com/a\r\nb",
        ] {
            let d = details(&recognize(VIDEO).unwrap(), &json!({"title":"ok","thumbnail_url":url})).unwrap();
            assert!(d.thumb.is_empty());
        }
    }

    #[test]
    fn only_temporary_failures_retry_then_a_plain_card_stays() {
        let link = recognize(VIDEO).unwrap();
        let reply = |status| {
            response(
                &link,
                Ok(http::Response {
                    status,
                    headers: vec![],
                    body: vec![],
                }),
            )
        };
        for code in [302, 401, 403, 404, 410] {
            assert!(reply(code).unwrap().is_none());
        }
        let mut attempts = 0;
        for (status, seconds) in [(429, 2), (503, 4)] {
            assert_eq!(
                retry(&mut attempts, reply(status).unwrap_err()),
                Some(Duration::from_secs(seconds))
            );
        }
        assert_eq!(
            retry(&mut attempts, response(&link, Err("timeout".into())).unwrap_err()),
            None
        );
        let mut cache = Cache::default();
        assert!(cache.queue(&link, 1));
        assert!(!cache.queue(&link, 2));
        let fetched = cache.next().unwrap();
        assert_eq!(fetched.url, link.url);
        assert!(!cache.queue(&link, 3));
        cache.items.get_mut(&link.url).unwrap().state = State::Done(None);
        assert!(!cache.queue(&link, 4));
        assert_eq!(model(&link, cache.items.get(&link.url))["state"], "plain");
        assert!(cache.next().is_none());
        assert_eq!(cache.workers, 0);
    }

    #[test]
    fn the_newest_cards_survive_a_full_redraw_at_capacity() {
        let mut cache = Cache::default();
        for _ in 0..2 {
            for seq in 1..=MAX * 2 {
                let link = recognize(&format!("https://twitch.tv/videos/{seq}")).unwrap();
                cache.queue(&link, seq as u64);
            }
            assert_eq!((cache.items.len(), cache.workers), (MAX, WORKERS));
            assert!(cache.items.values().all(|item| item.seq > MAX as u64));
        }
    }
}
