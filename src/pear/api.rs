//! Pear Desktop's API server, one call per request: the approval (`POST /auth/{id}`), the player and
//! the queue. Pear Desktop answers some calls through a one-shot Electron message (search, queue,
//! shuffle, fullscreen): two at once can take each other's answer, and one can wait forever when its
//! page is not ready, so those take turns and have a time limit.
use super::parse::{self, Playing, Queue, Song};
use serde_json::{json, Value};
use std::rc::Rc;
use std::time::Duration;

/// How long Pear Desktop has to answer a call backed by an Electron message.
pub const IPC_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the streamer has to choose Allow in Pear Desktop.
pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(90);
/// Every other call.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// Where Pear Desktop's API server listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub https: bool,
    pub host: String,
    pub port: u16,
}

impl Endpoint {
    /// A checked endpoint: a host name, an IPv4 address or an IPv6 address (with or without brackets),
    /// and a port from 1 to 65535.
    pub fn new(host: &str, port: u16, https: bool) -> Result<Self, String> {
        let host = host.trim();
        let bare = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
        if bare.is_empty() {
            return Err("Give Pear Desktop's host, such as 127.0.0.1".into());
        }
        if port == 0 {
            return Err("The port is a number from 1 to 65535".into());
        }
        let valid = if bare.contains(':') {
            bare.parse::<std::net::Ipv6Addr>().is_ok()
        } else {
            bare.len() <= 253
                && bare.split('.').all(|label| {
                    !label.is_empty()
                        && label.len() <= 63
                        && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
        };
        if !valid {
            return Err(format!("{bare} is not a host name or an IP address"));
        }
        Ok(Self {
            https,
            host: bare.to_ascii_lowercase(),
            port,
        })
    }

    /// `host:port`, with brackets around an IPv6 address.
    pub fn authority(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// What a saved approval is bound to: `http://127.0.0.1:26538`.
    pub fn key(&self) -> String {
        format!("{}://{}", if self.https { "https" } else { "http" }, self.authority())
    }

    pub fn ws(&self) -> String {
        format!(
            "{}://{}/api/v1/ws",
            if self.https { "wss" } else { "ws" },
            self.authority()
        )
    }
}

/// Why a call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The streamer chose Deny (403 from `/auth`).
    Denied,
    /// The saved approval is no longer accepted (401, or the WebSocket closed with 1008).
    Unauthorized,
    /// Nothing answered at that address: Pear Desktop is closed or its API server is off.
    Unreachable(String),
    /// No answer in time.
    Timeout,
    /// Pear Desktop answered with an error status.
    Status(u16),
    /// Pear Desktop answered something that is not what its API says.
    Protocol(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Denied => write!(f, "Pear Desktop denied access"),
            Error::Unauthorized => write!(f, "Pear Desktop no longer accepts this connection, connect again"),
            Error::Unreachable(_) => write!(
                f,
                "Could not reach Pear Desktop. Check that it is open and its API Server plugin is on"
            ),
            Error::Timeout => write!(f, "Pear Desktop did not answer in time"),
            Error::Status(code) => write!(f, "Pear Desktop answered with error {code}"),
            Error::Protocol(why) => write!(f, "Pear Desktop sent an unexpected answer: {why}"),
        }
    }
}

/// Where a request goes in the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insert {
    /// Right after the last request still waiting, ahead of YouTube Music's own autoplay.
    AfterRequests,
    EndOfQueue,
}

impl Insert {
    pub fn parse(text: &str) -> Self {
        match text.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
            "end_of_queue" | "end" | "end_of_the_queue" => Insert::EndOfQueue,
            _ => Insert::AfterRequests,
        }
    }
}

/// One Pear Desktop: where it is, the saved approval, and the turn the Electron-backed calls take.
#[derive(Clone)]
pub struct Client {
    pub endpoint: Endpoint,
    pub token: String,
    pub ipc: Rc<tokio::sync::Mutex<()>>,
    pub ipc_timeout: Duration,
    /// How long to wait between looks for a song just added (tests make it short).
    pub settle: Duration,
}

/// The answer of a call: its status and JSON body (Null when empty).
struct Answer {
    status: u16,
    body: Value,
}

impl Client {
    pub fn new(endpoint: Endpoint, token: &str, ipc: Rc<tokio::sync::Mutex<()>>) -> Self {
        Self {
            endpoint,
            token: token.to_string(),
            ipc,
            ipc_timeout: IPC_TIMEOUT,
            settle: Duration::from_millis(350),
        }
    }

    fn url(&self, path: &str) -> String {
        format!(
            "{}://{}{path}",
            if self.endpoint.https { "https" } else { "http" },
            self.endpoint.authority()
        )
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>, limit: Duration) -> Result<Answer, Error> {
        let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
        if !self.token.is_empty() {
            headers.push(("Authorization".into(), format!("Bearer {}", self.token)));
        }
        let bytes = match &body {
            Some(b) => {
                headers.push(("Content-Type".into(), "application/json".into()));
                b.to_string().into_bytes()
            }
            None => Vec::new(),
        };
        let response = crate::http::request_within(method, &self.url(path), &headers, &bytes, limit)
            .await
            .ok_or(Error::Timeout)?
            .map_err(Error::Unreachable)?;
        match response.status {
            401 => return Err(Error::Unauthorized),
            403 => return Err(Error::Denied),
            200..=299 => {}
            code => return Err(Error::Status(code)),
        }
        let body = if response.status == 204 || response.body.iter().all(u8::is_ascii_whitespace) {
            Value::Null
        } else {
            serde_json::from_slice(&response.body).map_err(|_| Error::Protocol(format!("{path} is not JSON")))?
        };
        Ok(Answer {
            status: response.status,
            body,
        })
    }

    /// A call Pear Desktop answers through an Electron message: one at a time, never forever.
    async fn ipc_call(&self, method: &str, path: &str, body: Option<Value>) -> Result<Answer, Error> {
        let _turn = tokio::time::timeout(self.ipc_timeout, self.ipc.lock())
            .await
            .map_err(|_| Error::Timeout)?;
        self.call(method, path, body, self.ipc_timeout).await
    }

    async fn post(&self, path: &str, body: Option<Value>) -> Result<(), Error> {
        self.call("POST", path, body, CALL_TIMEOUT).await.map(drop)
    }

    /// Ask Pear Desktop for access as `client_id`. With "Authorize at first" Pear Desktop shows its
    /// Allow / Deny dialog and this waits for the streamer; with no authorization it answers at once.
    pub async fn authorize(&self, client_id: &str) -> Result<String, Error> {
        let id = crate::commands::url_encode(client_id);
        let answer = self
            .call("POST", &format!("/auth/{id}"), None, APPROVAL_TIMEOUT)
            .await?;
        answer.body["accessToken"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .ok_or_else(|| Error::Protocol("no access token".into()))
    }

    /// What plays, or None when nothing does (204).
    pub async fn song(&self) -> Result<Option<Playing>, Error> {
        let answer = self.call("GET", "/api/v1/song", None, CALL_TIMEOUT).await?;
        Ok(if answer.status == 204 {
            None
        } else {
            parse::playing(&answer.body)
        })
    }

    /// The queue; empty when Pear Desktop has none (204).
    pub async fn queue(&self) -> Result<Queue, Error> {
        let answer = self.ipc_call("GET", "/api/v1/queue", None).await?;
        Ok(parse::queue(&answer.body))
    }

    /// The song after the one that plays.
    pub async fn next_song(&self) -> Result<Option<Song>, Error> {
        let answer = self.ipc_call("GET", "/api/v1/queue/next", None).await?;
        if answer.status == 204 {
            return Ok(None);
        }
        let item = json!({"items": [{"playlistPanelVideoRenderer": answer.body}]});
        Ok(parse::queue(&item).items.into_iter().next().map(|i| i.song))
    }

    /// YouTube Music's answer for `query`, as songs and videos.
    pub async fn search(&self, query: &str) -> Result<Vec<Song>, Error> {
        let answer = self
            .ipc_call("POST", "/api/v1/search", Some(json!({"query": query})))
            .await?;
        Ok(parse::search_results(&answer.body))
    }

    pub async fn play(&self) -> Result<(), Error> {
        self.post("/api/v1/play", None).await
    }
    pub async fn pause(&self) -> Result<(), Error> {
        self.post("/api/v1/pause", None).await
    }
    pub async fn toggle_play(&self) -> Result<(), Error> {
        self.post("/api/v1/toggle-play", None).await
    }
    pub async fn next(&self) -> Result<(), Error> {
        self.post("/api/v1/next", None).await
    }
    pub async fn previous(&self) -> Result<(), Error> {
        self.post("/api/v1/previous", None).await
    }
    pub async fn seek_to(&self, seconds: f64) -> Result<(), Error> {
        self.post("/api/v1/seek-to", Some(json!({"seconds": seconds.max(0.0)})))
            .await
    }
    pub async fn go_back(&self, seconds: f64) -> Result<(), Error> {
        self.post("/api/v1/go-back", Some(json!({"seconds": seconds.max(0.0)})))
            .await
    }
    pub async fn go_forward(&self, seconds: f64) -> Result<(), Error> {
        self.post("/api/v1/go-forward", Some(json!({"seconds": seconds.max(0.0)})))
            .await
    }
    /// The volume (0 to 100) and whether it is muted.
    pub async fn volume(&self) -> Result<(u32, bool), Error> {
        let answer = self.call("GET", "/api/v1/volume", None, CALL_TIMEOUT).await?;
        let state = answer.body["state"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0);
        Ok((state.round() as u32, answer.body["isMuted"].as_bool().unwrap_or(false)))
    }
    pub async fn set_volume(&self, percent: u32) -> Result<(), Error> {
        self.post("/api/v1/volume", Some(json!({"volume": percent.min(100)})))
            .await
    }
    pub async fn toggle_mute(&self) -> Result<(), Error> {
        self.post("/api/v1/toggle-mute", None).await
    }
    pub async fn like(&self) -> Result<(), Error> {
        self.post("/api/v1/like", None).await
    }
    pub async fn dislike(&self) -> Result<(), Error> {
        self.post("/api/v1/dislike", None).await
    }
    /// "LIKE", "DISLIKE", "INDIFFERENT" or "" when unknown.
    pub async fn like_state(&self) -> Result<String, Error> {
        let answer = self.call("GET", "/api/v1/like-state", None, CALL_TIMEOUT).await?;
        Ok(answer.body["state"].as_str().unwrap_or("").to_string())
    }
    pub async fn shuffle(&self) -> Result<(), Error> {
        self.post("/api/v1/shuffle", None).await
    }
    pub async fn shuffle_state(&self) -> Result<bool, Error> {
        let answer = self.ipc_call("GET", "/api/v1/shuffle", None).await?;
        Ok(answer.body["state"].as_bool().unwrap_or(false))
    }
    /// "NONE", "ALL", "ONE" or "" when unknown.
    pub async fn repeat_mode(&self) -> Result<String, Error> {
        let answer = self.call("GET", "/api/v1/repeat-mode", None, CALL_TIMEOUT).await?;
        Ok(answer.body["mode"].as_str().unwrap_or("").to_string())
    }
    /// Step the repeat mode `times` times (NONE, ALL, ONE, NONE...).
    pub async fn switch_repeat(&self, times: u32) -> Result<(), Error> {
        self.post("/api/v1/switch-repeat", Some(json!({"iteration": times.max(1)})))
            .await
    }
    pub async fn clear_queue(&self) -> Result<(), Error> {
        self.call("DELETE", "/api/v1/queue", None, CALL_TIMEOUT).await.map(drop)
    }
    pub async fn remove_at(&self, index: usize) -> Result<(), Error> {
        self.call("DELETE", &format!("/api/v1/queue/{index}"), None, CALL_TIMEOUT)
            .await
            .map(drop)
    }
    pub async fn move_item(&self, from: usize, to: usize) -> Result<(), Error> {
        self.call(
            "PATCH",
            &format!("/api/v1/queue/{from}"),
            Some(json!({"toIndex": to})),
            CALL_TIMEOUT,
        )
        .await
        .map(drop)
    }
    pub async fn set_queue_index(&self, index: usize) -> Result<(), Error> {
        self.call("PATCH", "/api/v1/queue", Some(json!({"index": index})), CALL_TIMEOUT)
            .await
            .map(drop)
    }

    /// Take a video out of the queue by its id (the first after the one that plays), or by a number:
    /// 1 is the next song. The removed song.
    pub async fn remove(&self, which: &str) -> Result<Option<Song>, Error> {
        let queue = self.queue().await?;
        let which = which.trim();
        let item = match which.parse::<usize>() {
            Ok(n) => n.checked_sub(1).and_then(|i| queue.upcoming().get(i)),
            Err(_) => {
                let id = parse::video_of(which).unwrap_or_else(|| which.to_string());
                queue.upcoming().iter().find(|i| i.song.video_id == id)
            }
        };
        let Some(item) = item.cloned() else { return Ok(None) };
        self.remove_at(item.index).await?;
        Ok(Some(item.song))
    }

    /// Queue a video and make sure it is there. Pear Desktop only says it got the call (204): the song
    /// is added later, and never when YouTube Music has no such video or no queue to put it in.
    /// `requests`: the videos asked for that still wait, so a request goes after them and ahead of
    /// autoplay. The queue once the song is in it, and the song's place.
    pub async fn add(&self, video_id: &str, insert: Insert, requests: &[String]) -> Result<(Queue, usize), Error> {
        if !parse::is_video_id(video_id) {
            return Err(Error::Protocol("not a YouTube video id".into()));
        }
        let before = self.queue().await?;
        let had = before.items.iter().filter(|i| i.song.video_id == video_id).count();
        let empty = before.items.is_empty();
        // After the last request still waiting, else right after the song that plays.
        let after_requests = before.current.map(|current| {
            let first = before.items[current].index + 1;
            before
                .upcoming()
                .iter()
                .filter(|i| requests.contains(&i.song.video_id))
                .map(|i| i.index + 1)
                .max()
                .unwrap_or(first)
                .max(first)
        });
        let position = match (insert, after_requests) {
            (Insert::AfterRequests, Some(_)) => "INSERT_AFTER_CURRENT_VIDEO",
            _ => "INSERT_AT_END",
        };
        self.post(
            "/api/v1/queue",
            Some(json!({"videoId": video_id, "insertPosition": position})),
        )
        .await?;
        // Pear Desktop fetches the song from YouTube Music before it shows it.
        let mut queue = before;
        let mut found = None;
        for _ in 0..4 {
            tokio::time::sleep(self.settle).await;
            queue = self.queue().await?;
            let count = queue.items.iter().filter(|i| i.song.video_id == video_id).count();
            if count > had {
                // The new one: right after the song that plays when it went there, else the last.
                found = queue
                    .items
                    .iter()
                    .filter(|i| i.song.video_id == video_id)
                    .map(|i| i.index)
                    .find(|&i| {
                        position == "INSERT_AFTER_CURRENT_VIDEO"
                            && queue.current.is_some_and(|c| queue.items[c].index + 1 == i)
                    })
                    .or_else(|| {
                        queue
                            .items
                            .iter()
                            .rev()
                            .find(|i| i.song.video_id == video_id)
                            .map(|i| i.index)
                    });
                break;
            }
        }
        let Some(mut at) = found else {
            return Err(Error::Protocol(if empty {
                "the song did not reach the queue. Start playing something in Pear Desktop first".into()
            } else {
                "the song did not reach the queue (it may not be available)".into()
            }));
        };
        if let (Insert::AfterRequests, Some(target)) = (insert, after_requests) {
            if target != at {
                self.move_item(at, target).await?;
                at = target;
                if let Ok(q) = self.queue().await {
                    queue = q;
                }
            }
        }
        // Nothing was playing: start the queue at the new song.
        if empty || queue.current.is_none() {
            self.set_queue_index(at).await?;
            self.play().await?;
            if let Ok(q) = self.queue().await {
                queue = q;
            }
        }
        Ok((queue, at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_are_checked_and_written_as_urls_write_them() {
        let e = Endpoint::new("127.0.0.1", 26538, false).unwrap();
        assert_eq!(e.key(), "http://127.0.0.1:26538");
        assert_eq!(e.ws(), "ws://127.0.0.1:26538/api/v1/ws");
        let v6 = Endpoint::new("::1", 26538, true).unwrap();
        assert_eq!(v6.authority(), "[::1]:26538");
        assert_eq!(v6.key(), "https://[::1]:26538");
        assert_eq!(v6.ws(), "wss://[::1]:26538/api/v1/ws");
        assert_eq!(Endpoint::new("[::1]", 1, false).unwrap().host, "::1");
        assert_eq!(Endpoint::new(" PC.local ", 65535, false).unwrap().host, "pc.local");
        for (host, port) in [
            ("", 26538),
            ("127.0.0.1", 0),
            ("http://127.0.0.1", 26538),
            ("a b", 26538),
            ("host/path", 26538),
            ("::zz", 26538),
            ("[::1", 26538),
            ("user@host", 26538),
        ] {
            assert!(Endpoint::new(host, port, false).is_err(), "{host}:{port}");
        }
        assert_ne!(
            Endpoint::new("127.0.0.1", 26538, false).unwrap().key(),
            Endpoint::new("127.0.0.1", 26538, true).unwrap().key()
        );
    }

    #[test]
    fn insert_positions_read_from_settings() {
        assert_eq!(Insert::parse("After viewer requests"), Insert::AfterRequests);
        assert_eq!(Insert::parse("End of queue"), Insert::EndOfQueue);
        assert_eq!(Insert::parse("end_of_queue"), Insert::EndOfQueue);
        assert_eq!(Insert::parse(""), Insert::AfterRequests);
    }
}
