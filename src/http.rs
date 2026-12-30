//! A small HTTP/1.1 client over tokio, with TLS from the OS (SChannel on Windows, OpenSSL on Linux).
//! A connection is closed after its answer, unless the request may be sent twice ([`read`], the downloads):
//! those go over one kept from the request before.

use std::borrow::Cow;
use std::cell::RefCell;
use std::io::Write;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const MAX_BODY: usize = 16 << 20;
/// The most a response's head (or a chunk's size line) may take: a server can't make it grow forever.
const MAX_HEAD: usize = 64 << 10;

/// scheme, host, port, path and query.
pub(crate) fn parse(url: &str) -> Result<(bool, String, u16, String), String> {
    let (tls, rest) = match url.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("https") => (true, r),
        Some((s, r)) if s.eq_ignore_ascii_case("http") => (false, r),
        _ => return Err(format!("not an http(s) URL: {url}")),
    };
    // The fragment stays in the browser: it is never sent.
    let rest = rest.split('#').next().unwrap_or_default();
    let (authority, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let path = request_target(path)?;
    // An IPv6 host is in brackets ("[::1]:8080"); the host kept is the address alone.
    let (host, port) = match authority.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((h, "")) => (h, None),
            Some((h, p)) => (
                h,
                Some(p.strip_prefix(':').ok_or_else(|| format!("bad host in {url}"))?),
            ),
            None => return Err(format!("bad host in {url}")),
        },
        None => match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        },
    };
    let port = match port {
        Some(p) => p.parse().map_err(|_| format!("bad port in {url}"))?,
        None => default_port(tls),
    };
    if host.is_empty() {
        return Err(format!("no host in {url}"));
    }
    Ok((tls, host.to_string(), port, path))
}

/// The path and query as sent: what a URL can't hold raw (spaces, quotes, non-ASCII) percent-encoded,
/// as browsers and .NET do. A control character would end the request line early, so it is refused.
fn request_target(path: &str) -> Result<String, String> {
    if path.bytes().any(|b| b.is_ascii_control()) {
        return Err("control character in the URL".into());
    }
    let mut out = String::with_capacity(path.len() + 1);
    if !path.starts_with('/') {
        out.push('/');
    }
    crate::commands::percent_into(&mut out, path, |b| {
        !matches!(b, b' ' | b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}')
    });
    Ok(out)
}

fn default_port(tls: bool) -> u16 {
    if tls {
        443
    } else {
        80
    }
}

/// Who a URL is for, as errors name it: never its path or query, which can hold a key or a token.
fn site(url: &str) -> String {
    parse(url).map_or_else(|_| "HTTP".into(), |(tls, host, port, _)| authority(tls, &host, port))
}

/// `host:port` as a URL or a Host header writes it: brackets around an IPv6 address, no default port.
fn authority(tls: bool, host: &str, port: u16) -> String {
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    if port == default_port(tls) {
        host
    } else {
        format!("{host}:{port}")
    }
}

/// Send a request, following up to 5 redirects. Headers are (name, value); a body gets its
/// Content-Length.
pub async fn request(method: &str, url: &str, headers: &[(String, String)], body: &[u8]) -> Result<Response, String> {
    send(method, url, headers, body, false).await
}

/// `request` for what may be asked twice, whatever its method, as it only reads. It goes over the connection of
/// the one before when there is one, and is sent again when that one turns out dead. Never for what does
/// something (a message, an address the user gave): it could be done twice.
pub async fn read(method: &str, url: &str, headers: &[(String, String)], body: &[u8]) -> Result<Response, String> {
    send(method, url, headers, body, true).await
}

/// A call to an API whose GETs only read, as every platform's do.
pub async fn call(method: &str, url: &str, headers: &[(String, String)], body: &[u8]) -> Result<Response, String> {
    send(method, url, headers, body, method == "GET").await
}

async fn send(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
    twice: bool,
) -> Result<Response, String> {
    let mut url = url.to_string();
    let (mut method, mut body, mut headers) = (method, body, Cow::Borrowed(headers));
    for _ in 0..6 {
        let r = tokio::time::timeout(TIMEOUT, once(method, &url, &headers, body, twice))
            .await
            .map_err(|_| format!("{}: timed out", site(&url)))??;
        match follow(&url, r.status, &r.headers, &mut headers)? {
            Some(to) => {
                url = to;
                // 303 asks for a GET of another address: the body was for this one.
                if r.status == 303 && method != "HEAD" {
                    method = "GET";
                    body = b"";
                }
            }
            None => return Ok(r),
        }
    }
    Err(format!("{}: too many redirects", site(&url)))
}

/// The most times a message is sent when the service says to slow down, and the longest wait for it: past
/// that, a reply would come long after its question.
const ATTEMPTS: u64 = 3;
const LONGEST_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// `request`, sent again after the wait the service asks for when it says to slow down (429: it did nothing).
pub async fn request_patiently(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<Response, String> {
    let mut attempt = 1;
    loop {
        let answer = request(method, url, headers, body).await?;
        if answer.status != 429 || attempt == ATTEMPTS {
            return Ok(answer);
        }
        let wait = retry_after(&answer.headers).unwrap_or(std::time::Duration::from_secs(attempt));
        if wait > LONGEST_WAIT {
            return Ok(answer);
        }
        tokio::time::sleep(wait).await;
        attempt += 1;
    }
}

/// One request to a trusted origin, with no redirects for credentials in headers or body.
pub async fn request_once(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<Response, String> {
    tokio::time::timeout(TIMEOUT, once(method, url, headers, body, false))
        .await
        .map_err(|_| format!("{}: timed out", site(url)))?
}

/// [`request_once`] with its own time limit: `None` when it ran out (the caller says what that means).
pub async fn request_within(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
    limit: std::time::Duration,
) -> Option<Result<Response, String>> {
    tokio::time::timeout(limit, once(method, url, headers, body, false))
        .await
        .ok()
}

/// A small public API reply. No redirects or decompression. Limit the bytes on the wire too.
pub(crate) async fn small_get(url: &str, headers: &[(String, String)], max: usize) -> Result<Response, String> {
    tokio::time::timeout(std::time::Duration::from_secs(8), async {
        let mut open = open("GET", url, headers, b"", false, true).await?;
        let mut bytes = Vec::new();
        let (_, complete) = body(&mut open, "GET", max, &mut |piece: &[u8]| {
            bytes.extend_from_slice(piece);
            true
        })
        .await?;
        if !complete {
            return Err(format!("{}: incomplete or oversized reply", site(url)));
        }
        let response = Response {
            status: open.status,
            headers: std::mem::take(&mut open.headers),
            body: bytes,
        };
        open.done();
        Ok(response)
    })
    .await
    .map_err(|_| format!("{}: timed out", site(url)))?
}

/// Where a redirect points, if `status` is one: its Location, against `url` when it is relative.
fn redirect(url: &str, status: u16, headers: &[(String, String)]) -> Result<Option<String>, String> {
    let location = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("location"));
    let (301 | 302 | 303 | 307 | 308, Some((_, to))) = (status, location) else {
        return Ok(None);
    };
    let to = to.trim();
    if to
        .split_once("://")
        .is_some_and(|(s, _)| s.bytes().all(|b| b.is_ascii_alphabetic()))
    {
        return Ok(Some(to.into()));
    }
    let (tls, host, port, path) = parse(url)?;
    let scheme = if tls { "https" } else { "http" };
    if let Some(rest) = to.strip_prefix("//") {
        return Ok(Some(format!("{scheme}://{rest}")));
    }
    let origin = format!("{scheme}://{}", authority(tls, &host, port));
    let dir = path.split('?').next().unwrap_or_default();
    Ok(Some(match to.as_bytes().first() {
        Some(b'/') => format!("{origin}{to}"),
        Some(b'?') => format!("{origin}{dir}{to}"),
        None | Some(b'#') => format!("{origin}{path}"),
        // Relative to the folder of the current path: "b" from "/a/x" is "/a/b".
        _ => format!("{origin}{}/{to}", &dir[..dir.rfind('/').unwrap_or(0)]),
    }))
}

/// The next address after a redirect, if it may be followed. HTTPS never falls back to plain HTTP
/// (the redirect is then the answer, as in .NET), and credentials never go to another site.
fn follow(
    url: &str,
    status: u16,
    got: &[(String, String)],
    headers: &mut Cow<'_, [(String, String)]>,
) -> Result<Option<String>, String> {
    let Some(to) = redirect(url, status, got)? else {
        return Ok(None);
    };
    let ((tls, host, port, _), (to_tls, to_host, to_port, _)) = (parse(url)?, parse(&to)?);
    if tls && !to_tls {
        return Ok(None);
    }
    if (tls, port) != (to_tls, to_port) || !host.eq_ignore_ascii_case(&to_host) {
        let secret = |k: &str| {
            ["authorization", "cookie", "proxy-authorization"]
                .iter()
                .any(|s| k.eq_ignore_ascii_case(s))
        };
        *headers = Cow::Owned(headers.iter().filter(|(k, _)| !secret(k)).cloned().collect());
    }
    Ok(Some(to))
}

/// A file [`download`] wrote.
pub struct Download {
    pub status: u16,
    /// Bytes written.
    pub len: u64,
    /// Every byte the server announced arrived (its Content-Length, the last chunk, or the end).
    pub complete: bool,
    /// The body's SHA-256, in lowercase hex.
    pub sha256: String,
    /// Its first bytes (up to 4), for its file type.
    pub magic: Vec<u8>,
}

/// GETs `url` into the file `to`, following redirects, a piece at a time: a release of tens of MB never
/// sits in memory. Stops at `max` bytes. Each read may take [`TIMEOUT`], the whole download as long as it
/// needs.
pub async fn download(
    url: &str,
    headers: &[(String, String)],
    to: &std::path::Path,
    max: u64,
) -> Result<Download, String> {
    download_with_redirects(url, headers, to, max, true).await
}

/// A picture supplied by a trusted service may not send a reader to another origin.
pub(crate) async fn download_with_redirects(
    url: &str,
    headers: &[(String, String)],
    to: &std::path::Path,
    max: u64,
    redirects: bool,
) -> Result<Download, String> {
    use sha2::Digest;
    let (mut url, mut headers) = (url.to_string(), Cow::Borrowed(headers));
    for _ in 0..6 {
        let mut open = tokio::time::timeout(TIMEOUT, open("GET", &url, &headers, b"", false, true))
            .await
            .map_err(|_| format!("{}: timed out", site(&url)))??;
        if let Some(next) = follow(&url, open.status, &open.headers, &mut headers)? {
            if !redirects {
                return Err(format!("{}: unexpected redirect", site(&url)));
            }
            url = next;
            continue;
        }
        let file = std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
        let mut file = std::io::BufWriter::with_capacity(64 << 10, file);
        let mut hash = sha2::Sha256::new();
        let mut magic = Vec::with_capacity(4);
        let mut failed = None;
        let limit = usize::try_from(max).unwrap_or(usize::MAX);
        let (len, complete) = body(&mut open, "GET", limit, &mut |piece: &[u8]| {
            if magic.len() < 4 {
                magic.extend_from_slice(&piece[..piece.len().min(4 - magic.len())]);
            }
            hash.update(piece);
            if let Err(e) = file.write_all(piece) {
                failed.get_or_insert(e);
            }
            failed.is_none()
        })
        .await?;
        if let Some(e) = failed.or_else(|| file.flush().err()) {
            return Err(format!("{}: {e}", to.display()));
        }
        let status = open.status;
        open.done();
        return Ok(Download {
            status,
            len: len as u64,
            complete,
            sha256: crate::fmt::hex(&hash.finalize()),
            magic,
        });
    }
    Err(format!("{}: too many redirects", site(&url)))
}

/// Resumable download into `to` (appending when `to` already holds bytes and the server answers
/// `206 Partial Content`, else restarting cleanly from byte 0). Calls `on_progress(downloaded, total)`
/// as chunks arrive; returning `false` cancels at once and keeps the partial file on disk so a later
/// call resumes where it stopped. Computes the full-file SHA-256 on completion.
pub async fn download_resumable(
    url: &str,
    headers: &[(String, String)],
    to: &std::path::Path,
    max: u64,
    mut on_progress: impl FnMut(u64, Option<u64>) -> bool,
) -> Result<Download, String> {
    use sha2::Digest;
    use std::io::Read;
    let mut have = std::fs::metadata(to).map(|m| m.len()).unwrap_or(0);
    if have > max {
        have = 0;
    }
    let (mut url, mut headers) = (url.to_string(), Cow::Borrowed(headers));
    for _ in 0..6 {
        let mut req_headers = headers.to_vec();
        if have > 0 && !req_headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("range")) {
            req_headers.push(("Range".into(), format!("bytes={have}-")));
        }
        let mut open = tokio::time::timeout(TIMEOUT, open("GET", &url, &req_headers, b"", false, true))
            .await
            .map_err(|_| format!("{}: timed out", site(&url)))??;
        if let Some(next) = follow(&url, open.status, &open.headers, &mut headers)? {
            url = next;
            continue;
        }
        // Range past EOF, or a part that doesn't start where the file stops: restart from 0 cleanly.
        if have > 0 && (open.status == 416 || open.status == 206 && range_start(&open.headers) != Some(have)) {
            let _ = std::fs::remove_file(to);
            have = 0;
            continue;
        }
        let resumed = open.status == 206 && have > 0;
        let start = if resumed { have } else { 0 };
        let content_len = open
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.parse::<u64>().ok());
        let total = if resumed {
            open.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-range"))
                .and_then(|(_, v)| v.rsplit_once('/')?.1.parse::<u64>().ok())
                .or_else(|| content_len.map(|l| start + l))
        } else {
            content_len
        };
        if open.status != 200 && open.status != 206 {
            return Ok(Download {
                status: open.status,
                len: start,
                complete: false,
                sha256: String::new(),
                magic: Vec::new(),
            });
        }
        let file = if resumed {
            std::fs::OpenOptions::new()
                .append(true)
                .open(to)
                .map_err(|e| format!("{}: {e}", to.display()))?
        } else {
            std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?
        };
        let mut file = std::io::BufWriter::with_capacity(64 << 10, file);
        let mut written = start;
        let mut failed: Option<std::io::Error> = None;
        let mut cancelled = false;
        let limit = usize::try_from(max.saturating_sub(start)).unwrap_or(usize::MAX);
        if !on_progress(written, total) {
            return Err("cancelled".into());
        }
        let (_, complete) = body(&mut open, "GET", limit, &mut |piece: &[u8]| {
            if let Err(e) = file.write_all(piece) {
                failed = Some(e);
                return false;
            }
            written += piece.len() as u64;
            if !on_progress(written, total) {
                cancelled = true;
            }
            !cancelled
        })
        .await?;
        let flush_err = file.flush().err();
        drop(file);
        if cancelled {
            return Err("cancelled".into());
        }
        if let Some(e) = failed.or(flush_err) {
            return Err(format!("{}: {e}", to.display()));
        }
        // Stream the whole file on disk for its SHA-256 and magic (works identically for resumed files).
        let mut f = std::fs::File::open(to).map_err(|e| format!("{}: {e}", to.display()))?;
        let mut hash = sha2::Sha256::new();
        let mut magic = Vec::with_capacity(4);
        let mut buf = [0u8; 64 << 10];
        let mut len = 0u64;
        loop {
            let n = f.read(&mut buf).map_err(|e| format!("{}: {e}", to.display()))?;
            if n == 0 {
                break;
            }
            if magic.len() < 4 {
                magic.extend_from_slice(&buf[..n.min(4 - magic.len())]);
            }
            hash.update(&buf[..n]);
            len += n as u64;
        }
        return Ok(Download {
            status: 200,
            len,
            complete: complete && total.is_none_or(|t| len == t),
            sha256: crate::fmt::hex(&hash.finalize()),
            magic,
        });
    }
    Err(format!("{}: too many redirects", site(&url)))
}

/// A numeric `Retry-After` header, in seconds.
pub fn retry_after(headers: &[(String, String)]) -> Option<std::time::Duration> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("retry-after"))
        .and_then(|(_, v)| v.trim().parse::<u64>().ok())
        .map(std::time::Duration::from_secs)
}

/// Where a `206 Partial Content` part starts ("Content-Range: bytes 100-199/200" is 100).
fn range_start(headers: &[(String, String)]) -> Option<u64> {
    let (_, v) = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-range"))?;
    let (unit, range) = v.trim().split_once(' ')?;
    unit.eq_ignore_ascii_case("bytes")
        .then(|| range.split('-').next()?.trim().parse().ok())
        .flatten()
}

/// The wait before retry `n` (1-based) of something that keeps failing: 1, 2, 4, 8, 15 seconds, then 15.
pub fn backoff(n: u32) -> std::time::Duration {
    backoff_capped(n.saturating_sub(1), 15)
}

fn backoff_capped(doublings: u32, cap: u64) -> std::time::Duration {
    std::time::Duration::from_secs(1u64.checked_shl(doublings).unwrap_or(u64::MAX).min(cap))
}

/// The next reconnect delay after a link drops: start at two seconds, then double up to the cap.
pub(crate) fn reconnect_delay(retries: &mut u32, cap: u64) -> std::time::Duration {
    *retries = retries.saturating_add(1);
    backoff_capped(*retries, cap)
}

/// One TLS setup for every connection: building one loads and parses the system's CA bundle
/// (OpenSSL), a few MB and a burst of CPU each time.
pub fn tls_connector() -> Result<native_tls::TlsConnector, String> {
    static C: std::sync::OnceLock<Result<native_tls::TlsConnector, String>> = std::sync::OnceLock::new();
    C.get_or_init(|| native_tls::TlsConnector::new().map_err(|e| e.to_string()))
        .clone()
}

pub type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

/// The longest a WebSocket may take to open, TLS and handshake included.
const WS_OPEN: std::time::Duration = std::time::Duration::from_secs(30);

/// `tokio_tungstenite::connect_async` with the shared TLS setup (a URL, or a request with headers), a time
/// limit, and a system that notices when the other side is gone (`listen::keep_alive`).
#[allow(clippy::result_large_err)] // the same error type connect_async returns
pub async fn ws_connect(
    url: impl tokio_tungstenite::tungstenite::client::IntoClientRequest + Unpin,
) -> Result<(Ws, tokio_tungstenite::tungstenite::handshake::client::Response), tokio_tungstenite::tungstenite::Error> {
    let url = url.into_client_request()?;
    let site = url.uri().host().unwrap_or_default().to_owned();
    let began = std::time::Instant::now();
    let opened = ws_open(url).await;
    let ms = began.elapsed().as_millis();
    match &opened {
        Ok(_) => crate::debug(format!("WebSocket to {site}: open in {ms} ms")),
        Err(error) => crate::debug(format!("WebSocket to {site}: not opened after {ms} ms ({error})")),
    }
    opened
}

#[allow(clippy::result_large_err)] // as above
async fn ws_open(
    url: tokio_tungstenite::tungstenite::handshake::client::Request,
) -> Result<(Ws, tokio_tungstenite::tungstenite::handshake::client::Response), tokio_tungstenite::tungstenite::Error> {
    let tls = tls_connector().map_err(|e| tokio_tungstenite::tungstenite::Error::Io(std::io::Error::other(e)))?;
    let opening = tokio_tungstenite::connect_async_tls_with_config(
        url,
        None,
        false,
        Some(tokio_tungstenite::Connector::NativeTls(tls)),
    );
    let (ws, answer) = tokio::time::timeout(WS_OPEN, opening)
        .await
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))??;
    match ws.get_ref() {
        tokio_tungstenite::MaybeTlsStream::Plain(tcp) => crate::listen::keep_alive(tcp),
        tokio_tungstenite::MaybeTlsStream::NativeTls(tls) => {
            crate::listen::keep_alive(tls.get_ref().get_ref().get_ref())
        }
        _ => {}
    }
    Ok((ws, answer))
}

/// A response whose head was read: the body is still to come, from `io` after `rest`.
struct Open {
    status: u16,
    headers: Vec<(String, String)>,
    io: Box<dyn Io>,
    rest: Vec<u8>,
    /// Where it is connected, when the connection can take another request after this answer.
    keep: Option<Site>,
}

impl Open {
    /// Its body was read: the connection waits for the next request, if it can.
    fn done(self) {
        if let Some(site) = self.keep {
            park(site, self.io);
        }
    }
}

/// TLS or not, the host and the port.
type Site = (bool, String, u16);

/// A connection waiting for the next request to its site.
struct Idle {
    site: Site,
    io: Box<dyn Io>,
    since: std::time::Instant,
}

/// How long a connection waits for its next request: a chat is read every 1 to 10 seconds.
#[cfg(not(test))]
const KEEP: std::time::Duration = std::time::Duration::from_secs(12);
#[cfg(test)]
const KEEP: std::time::Duration = std::time::Duration::from_millis(300);
const MAX_IDLE: usize = 4;
/// The longest a kept connection may take to answer. A network that is gone (another Wi-Fi, a computer that
/// slept) says nothing, so the request then goes over a new one.
#[cfg(not(test))]
const KEPT_ANSWERS: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(test)]
const KEPT_ANSWERS: std::time::Duration = std::time::Duration::from_millis(200);

thread_local! {
    /// The kept connections, the oldest first, and the task that drops them.
    static IDLE: RefCell<(Vec<Idle>, Option<tokio::task::JoinHandle<()>>)> = const { RefCell::new((Vec::new(), None)) };
}

/// Keeps a connection whose answer was read to its end.
fn park(site: Site, io: Box<dyn Io>) {
    IDLE.with_borrow_mut(|(idle, dropping)| {
        if idle.len() == MAX_IDLE {
            idle.remove(0);
        }
        let since = std::time::Instant::now();
        idle.push(Idle { site, io, since });
        if dropping.as_ref().is_none_or(tokio::task::JoinHandle::is_finished) {
            *dropping = Some(tokio::spawn(drop_idle()));
        }
    });
}

/// Drops the connections nobody asked for in [`KEEP`]. Ends with the last one: nothing wakes an idle program.
async fn drop_idle() {
    while let Some(wait) = IDLE.with_borrow_mut(|(idle, _)| {
        idle.retain(|i| i.since.elapsed() < KEEP);
        idle.first().map(|oldest| KEEP.saturating_sub(oldest.since.elapsed()))
    }) {
        tokio::time::sleep(wait).await;
    }
}

/// The newest connection to `site` that the other side didn't close meanwhile.
fn kept(site: &Site) -> Option<Box<dyn Io>> {
    IDLE.with_borrow_mut(|(idle, _)| loop {
        let at = idle.iter().rposition(|i| i.site == *site)?;
        let mut io = idle.remove(at).io;
        // Nothing to read is right: an end, an error or bytes nobody asked for are not.
        let mut byte = [0];
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        if std::pin::Pin::new(&mut io)
            .poll_read(&mut cx, &mut tokio::io::ReadBuf::new(&mut byte))
            .is_pending()
        {
            return Some(io);
        }
    })
}

/// A body kept in memory, up to [`MAX_BODY`]: a few KB of gzip can hold gigabytes.
#[derive(Default)]
struct Whole(Vec<u8>);

impl Write for Whole {
    fn write(&mut self, piece: &[u8]) -> std::io::Result<usize> {
        if piece.len() > MAX_BODY - self.0.len() {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(piece);
        Ok(piece.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The services whose addresses hold ids but never a key before the "?": their paths and what they say when they
/// refuse can be logged. Others (a webhook, an own server) can have their key in the path.
const KNOWN: [&str; 14] = [
    "twitch.tv",
    "kick.com",
    "tiktok.com",
    "googleapis.com",
    "youtube.com",
    "spotify.com",
    "7tv.io",
    "betterttv.net",
    "frankerfacez.com",
    "streamelements.com",
    "github.com",
    "githubusercontent.com",
    "streamerz.app",
    "mozilla.org",
];

/// A request as the log names it.
fn shown(method: &str, url: &str) -> (String, bool) {
    let site = site(url);
    let known = KNOWN.iter().any(|name| {
        site.strip_suffix(name)
            .is_some_and(|before| before.is_empty() || before.ends_with('.'))
    });
    let path = parse(url).map_or_else(|_| String::new(), |(.., path)| path);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let path = if known { path } else { "" };
    (format!("Request {method} {site}{path}"), known)
}

/// Logs a request when it ends, also when whoever asked stopped waiting. What works and only reads is told once in
/// a while.
struct Told {
    what: String,
    known: bool,
    reads: bool,
    began: std::time::Instant,
    ended: bool,
}

/// An answer slower than this is worth telling.
const SLOW: u128 = 3000;

impl Told {
    fn new(method: &str, url: &str) -> Self {
        let (what, known) = shown(method, url);
        Self {
            what,
            known,
            reads: matches!(method, "GET" | "HEAD"),
            began: std::time::Instant::now(),
            ended: false,
        }
    }

    fn end(mut self, answer: &Result<Response, String>) {
        self.ended = true;
        let ms = self.began.elapsed().as_millis();
        let what = &self.what;
        match answer {
            Ok(answer) if answer.status >= 400 => {
                let said = if self.known { answer.text() } else { String::new() };
                let mut said: String = said.split_whitespace().collect::<Vec<_>>().join(" ");
                if let Some((end, _)) = said.char_indices().nth(300) {
                    said.truncate(end);
                }
                let said = if said.is_empty() { said } else { format!(": {said}") };
                crate::debug(format!("{what}: {} in {ms} ms{said}", answer.status));
            }
            Ok(answer) => {
                let left_out = if self.reads && ms < SLOW {
                    crate::logs::seldom(what, std::time::Duration::from_secs(300))
                } else {
                    Some(0)
                };
                if let Some(left_out) = left_out {
                    let more = crate::logs::more(left_out);
                    crate::debug(format!("{what}: {} in {ms} ms{more}", answer.status));
                }
            }
            Err(error) => crate::debug(format!("{what}: failed after {ms} ms ({error})")),
        }
    }
}

impl Drop for Told {
    fn drop(&mut self) {
        if !self.ended {
            let ms = self.began.elapsed().as_millis();
            crate::debug(format!("{}: no answer after {ms} ms, given up", self.what));
        }
    }
}

async fn once(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
    twice: bool,
) -> Result<Response, String> {
    let told = Told::new(method, url);
    let answer = answered(method, url, headers, body, twice).await;
    told.end(&answer);
    answer
}

async fn answered(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body_bytes: &[u8],
    twice: bool,
) -> Result<Response, String> {
    // Whoever asks for a coding gets the bytes as they came.
    let gzip = !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("accept-encoding"));
    let mut open = open(method, url, headers, body_bytes, gzip, twice).await?;
    let coded = |(k, v): &(String, String)| {
        k.eq_ignore_ascii_case("content-encoding")
            && (v.eq_ignore_ascii_case("gzip") || v.eq_ignore_ascii_case("x-gzip"))
    };
    let mut out = Whole::default();
    let complete = if gzip && open.headers.iter().any(coded) {
        let mut gz = flate2::write::MultiGzDecoder::new(out);
        let mut unzip = |piece: &[u8]| gz.write_all(piece).is_ok();
        let (len, complete) = body(&mut open, method, MAX_BODY, &mut unzip).await?;
        // The headers of the bytes sent, not of the body handed on.
        open.headers
            .retain(|header| !coded(header) && !header.0.eq_ignore_ascii_case("content-length"));
        // An answer without a body (to a HEAD, a 304) may still name its coding.
        out = match gz.finish() {
            Ok(out) => out,
            Err(_) if len == 0 => Whole::default(),
            Err(_) => {
                return Err(format!(
                    "{}: the answer's gzip is cut short, broken or over 16 MB",
                    site(url)
                ))
            }
        };
        complete
    } else {
        let mut add = |piece: &[u8]| out.write_all(piece).is_ok();
        body(&mut open, method, MAX_BODY, &mut add).await?.1
    };
    // Half an answer would pass for the whole one (a JSON cut short, a file missing its end).
    if !complete {
        return Err(format!("{}: the answer was cut short or is over 16 MB", site(url)));
    }
    let answer = Response {
        status: open.status,
        headers: std::mem::take(&mut open.headers),
        body: out.0,
    };
    open.done();
    Ok(answer)
}

/// The request line and headers, up to the blank line before the body.
fn request_head(
    method: &str,
    host: &str,
    path: &str,
    headers: &[(String, String)],
    len: usize,
    gzip: bool,
    keep: bool,
) -> Result<String, String> {
    // A line break in a name or value would start another header (or another request).
    let broken = |s: &str| s.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0));
    if broken(method) || method.contains(' ') {
        return Err(format!("bad HTTP method {method:?}"));
    }
    if let Some((k, _)) = headers.iter().find(|(k, v)| broken(k) || k.contains(':') || broken(v)) {
        return Err(format!("bad HTTP header {k:?}"));
    }
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\n");
    if !keep {
        req += "Connection: close\r\n";
    }
    let has = |name: &str| headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name));
    if !has("user-agent") {
        req += "User-Agent: Streamerz\r\n";
    }
    if gzip {
        req += "Accept-Encoding: gzip\r\n";
    }
    for (k, v) in headers {
        req += &format!("{k}: {v}\r\n");
    }
    if len > 0 || matches!(method, "POST" | "PUT" | "PATCH") {
        req += &format!("Content-Length: {len}\r\n");
    }
    req += "\r\n";
    Ok(req)
}

/// Whether a service that can't be reached may be there a moment later: not one on this computer, which
/// answers at once whether it runs, nor one that said no.
fn worth_another_try(host: &str, error: &std::io::Error) -> bool {
    let here = host == "localhost"
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    !here && error.kind() != std::io::ErrorKind::ConnectionRefused
}

/// Connects, over a short loss of the network too. Nothing was sent yet, so any request can wait for it.
async fn reach(host: &str, port: u16) -> std::io::Result<TcpStream> {
    for wait in [500, 1_500] {
        match TcpStream::connect((host, port)).await {
            Err(error) if worth_another_try(host, &error) => {
                tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
            }
            done => return done,
        }
    }
    TcpStream::connect((host, port)).await
}

/// Sends the request (saying a gzipped answer will do, with `gzip`) and reads the response's head. What may
/// be sent `twice` goes over a kept connection first.
async fn open(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
    gzip: bool,
    twice: bool,
) -> Result<Open, String> {
    let (tls, host, port, path) = parse(url)?;
    let head = request_head(
        method,
        &authority(tls, &host, port),
        &path,
        headers,
        body.len(),
        gzip,
        twice,
    )?;
    // In one piece: a second write waits for the other side to confirm the first. Not a big file's copy.
    let (start, rest) = body.split_at(body.len().min(16 << 10));
    let request = (&[head.as_bytes(), start].concat()[..], rest);
    let site = (tls, host, port);
    if let Some(io) = twice.then(|| kept(&site)).flatten() {
        if let Ok(Ok(open)) = tokio::time::timeout(KEPT_ANSWERS, answer(io, request, Some(&site))).await {
            return Ok(open);
        }
        // The network may have changed: the other ones are as old.
        IDLE.with_borrow_mut(|(idle, _)| idle.clear());
    }
    let (_, host, port) = &site;
    let tcp = reach(host, *port).await.map_err(|e| format!("{host}:{port}: {e}"))?;
    let io: Box<dyn Io> = if tls {
        let c = tokio_native_tls::TlsConnector::from(tls_connector()?);
        Box::new(c.connect(host, tcp).await.map_err(|e| format!("{host}: {e}"))?)
    } else {
        Box::new(tcp)
    };
    answer(io, request, twice.then_some(&site))
        .await
        .map_err(|e| format!("{}: {e}", authority(tls, host, *port)))
}

/// Sends a request, in two parts, and reads the response's head.
async fn answer(mut io: Box<dyn Io>, request: (&[u8], &[u8]), site: Option<&Site>) -> Result<Open, String> {
    io.write_all(request.0).await.map_err(|e| e.to_string())?;
    io.write_all(request.1).await.map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    loop {
        if let Some((status, headers, len)) = head(&raw)? {
            let rest = raw.split_off(len);
            // An interim answer (100 Continue, 103 Early Hints) comes before the real one.
            if (100..200).contains(&status) && status != 101 {
                raw = rest;
                continue;
            }
            let closes = |(k, v): &(String, String)| {
                k.eq_ignore_ascii_case("connection") && v.split(',').any(|o| o.trim().eq_ignore_ascii_case("close"))
            };
            let stays = raw.starts_with(b"HTTP/1.1") && status != 101 && !headers.iter().any(closes);
            return Ok(Open {
                status,
                headers,
                io,
                rest,
                keep: site.filter(|_| stays).cloned(),
            });
        }
        if read_more(&mut io, &mut raw).await? == 0 {
            return Err("connection closed".into());
        }
    }
}

/// A response's status, its headers, and how many bytes its head took.
type Head = (u16, Vec<(String, String)>, usize);

/// The status, headers and length of the response head at the start of `raw`, once all of it came.
fn head(raw: &[u8]) -> Result<Option<Head>, String> {
    let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if raw.len() > MAX_HEAD {
            Err("the answer's head is too long".into())
        } else {
            Ok(None)
        };
    };
    let head = String::from_utf8_lossy(&raw[..end]);
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.strip_prefix("HTTP/")?.split_whitespace().nth(1)?.parse().ok())
        .filter(|s| (100..600).contains(s))
        .ok_or("not an HTTP response")?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    Ok(Some((status, headers, end + 4)))
}

/// Hands the body to `sink` piece by piece, up to `limit` bytes: its length, and whether all of it came.
async fn body(
    open: &mut Open,
    method: &str,
    limit: usize,
    sink: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(usize, bool), String> {
    let get = |name: &str| {
        open.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let site = open.keep.take();
    // These never have a body, whatever their headers say.
    if method == "HEAD" || matches!(open.status, 204 | 304) {
        open.keep = site.filter(|_| open.rest.is_empty());
        return Ok((0, true));
    }
    // Chunked is always the last coding ("gzip, chunked").
    let chunked = get("transfer-encoding").is_some_and(|v| {
        v.rsplit(',')
            .next()
            .is_some_and(|c| c.trim().eq_ignore_ascii_case("chunked"))
    });
    let length = get("content-length").and_then(|v| v.parse::<usize>().ok());
    let io = &mut open.io;
    let mut buf = std::mem::take(&mut open.rest);
    let mut total = 0;
    if chunked {
        loop {
            let line_end = loop {
                if let Some(i) = buf.windows(2).position(|w| w == b"\r\n") {
                    break i;
                }
                if buf.len() > MAX_HEAD || read_more(io, &mut buf).await? == 0 {
                    return Ok((total, false));
                }
            };
            // A size that isn't one is a broken body, not its end.
            let Some(size) = chunk_size(&buf[..line_end]) else {
                return Ok((total, false));
            };
            buf.drain(..line_end + 2);
            if size == 0 {
                // The last line comes with it, but for trailers nobody sends.
                open.keep = site.filter(|_| buf == b"\r\n");
                return Ok((total, true));
            }
            if size > limit - total {
                return Ok((total, false));
            }
            let mut left = size;
            while left > 0 {
                if buf.is_empty() && read_more(io, &mut buf).await? == 0 {
                    return Ok((total, false));
                }
                let take = buf.len().min(left);
                if !sink(&buf[..take]) {
                    return Ok((total + take, false));
                }
                buf.drain(..take);
                total += take;
                left -= take;
            }
            while buf.len() < 2 {
                if read_more(io, &mut buf).await? == 0 {
                    return Ok((total, false));
                }
            }
            buf.drain(..2);
        }
    }
    let want = length.unwrap_or(usize::MAX);
    loop {
        let take = buf.len().min(want - total).min(limit - total);
        if take > 0 {
            total += take;
            if !sink(&buf[..take]) {
                return Ok((total, false));
            }
        }
        if total == want {
            open.keep = site.filter(|_| buf.len() == take);
            return Ok((total, true));
        }
        buf.clear();
        if total >= limit {
            return Ok((total, false));
        }
        if read_more(io, &mut buf).await? == 0 {
            // Without a length, the end of the connection is the end of the body.
            return Ok((total, length.is_none()));
        }
    }
}

/// A chunk's size line ("1a" or "1a;name=value"), in hex.
fn chunk_size(line: &[u8]) -> Option<usize> {
    let size = std::str::from_utf8(line).ok()?.split(';').next()?.trim();
    if size.is_empty() || !size.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    usize::from_str_radix(size, 16).ok()
}

/// One read, which may take up to [`TIMEOUT`].
async fn read_more(io: &mut Box<dyn Io>, buf: &mut Vec<u8>) -> Result<usize, String> {
    let mut chunk = [0u8; 16384];
    match tokio::time::timeout(TIMEOUT, io.read(&mut chunk)).await {
        Ok(Ok(n)) => {
            buf.extend_from_slice(&chunk[..n]);
            Ok(n)
        }
        // Servers that close without TLS close_notify: treat as the end.
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(0),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("timed out".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_network_that_may_come_back_is_tried_again() {
        use std::io::{Error, ErrorKind};
        let away = || Error::from(ErrorKind::NetworkUnreachable);
        assert!(worth_another_try("api.twitch.tv", &away()));
        assert!(worth_another_try("192.168.0.9", &away()));
        for here in ["localhost", "127.0.0.1", "[::1]"] {
            assert!(!worth_another_try(here, &away()), "{here}");
        }
        assert!(!worth_another_try(
            "api.twitch.tv",
            &ErrorKind::ConnectionRefused.into()
        ));
    }

    #[test]
    fn retries_wait_longer_up_to_a_cap() {
        let secs: Vec<u64> = (1..=7).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(secs, [1, 2, 4, 8, 15, 15, 15]);
        assert_eq!(backoff(0).as_secs(), 1);
    }

    #[test]
    fn reconnect_delays_keep_their_caps_and_restart_at_two_seconds() {
        for cap in [30, 60, 300] {
            let mut retries = 0;
            assert_eq!(reconnect_delay(&mut retries, cap).as_secs(), 2);
            assert_eq!(reconnect_delay(&mut retries, cap).as_secs(), 4);
            for _ in 0..70 {
                reconnect_delay(&mut retries, cap);
            }
            assert_eq!(reconnect_delay(&mut retries, cap).as_secs(), cap);
            retries = 0;
            assert_eq!(reconnect_delay(&mut retries, cap).as_secs(), 2);
        }
    }

    #[test]
    fn urls() {
        assert_eq!(parse("https://a.com").unwrap(), (true, "a.com".into(), 443, "/".into()));
        assert_eq!(
            parse("http://h:8899/x?y=1").unwrap(),
            (false, "h".into(), 8899, "/x?y=1".into())
        );
        assert_eq!(parse("http://h?q").unwrap(), (false, "h".into(), 80, "/?q".into()));
        assert!(parse("ftp://h").is_err());
        assert!(parse("http://").is_err());
        assert!(parse("http://h:x").is_err());
        assert!(parse("http://h:65536").is_err());
    }

    #[test]
    fn ipv6_hosts_and_fragments() {
        assert_eq!(
            parse("http://[::1]:8080/a#top").unwrap(),
            (false, "::1".into(), 8080, "/a".into())
        );
        assert_eq!(
            parse("https://[2001:db8::1]").unwrap(),
            (true, "2001:db8::1".into(), 443, "/".into())
        );
        assert_eq!(parse("http://h#x").unwrap(), (false, "h".into(), 80, "/".into()));
        assert!(parse("http://[::1").is_err());
        assert!(parse("http://[::1]x").is_err());
        assert_eq!(authority(false, "::1", 8080), "[::1]:8080");
        assert_eq!(authority(true, "::1", 443), "[::1]");
        assert_eq!(authority(true, "a.com", 8443), "a.com:8443");
        assert_eq!(
            request_head("GET", "[::1]:8080", "/a", &[], 0, false, false).unwrap(),
            "GET /a HTTP/1.1\r\nHost: [::1]:8080\r\nConnection: close\r\nUser-Agent: Streamerz\r\n\r\n"
        );
    }

    #[test]
    fn redirects_resolve_against_the_current_address() {
        let to = |from: &str, location: &str| {
            redirect(from, 302, &[("location".into(), location.into())])
                .unwrap()
                .unwrap()
        };
        let from = "https://a.com/dir/page?x=1";
        assert_eq!(to(from, "/b"), "https://a.com/b");
        assert_eq!(to(from, "next?y=2"), "https://a.com/dir/next?y=2");
        assert_eq!(to(from, "?y=2"), "https://a.com/dir/page?y=2");
        assert_eq!(to(from, "//cdn.com/f"), "https://cdn.com/f");
        assert_eq!(to(from, "HTTP://b.com/c"), "HTTP://b.com/c");
        assert_eq!(to("http://[::1]:8080/a", "/b"), "http://[::1]:8080/b");
        assert_eq!(to("http://h:81", "x"), "http://h:81/x");
        assert_eq!(redirect(from, 200, &[("location".into(), "/b".into())]).unwrap(), None);
        assert_eq!(redirect(from, 302, &[]).unwrap(), None);
        assert_eq!(
            parse("HTTPS://A.com/x").unwrap(),
            (true, "A.com".into(), 443, "/x".into())
        );
    }

    #[test]
    fn redirects_keep_credentials_on_their_site_and_never_downgrade() {
        let sent: Vec<(String, String)> = [("Authorization", "Bearer t"), ("Cookie", "c"), ("Accept", "*/*")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
        let hop = |from: &str, location: &str| {
            let mut headers = Cow::Borrowed(&sent[..]);
            let next = follow(from, 307, &[("Location".into(), location.into())], &mut headers).unwrap();
            (
                next,
                headers.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(","),
            )
        };
        assert_eq!(
            hop("https://a.com/x", "/y"),
            (Some("https://a.com/y".into()), "Authorization,Cookie,Accept".into())
        );
        assert_eq!(
            hop("https://a.com/x", "https://A.COM/y"),
            (Some("https://A.COM/y".into()), "Authorization,Cookie,Accept".into())
        );
        assert_eq!(
            hop("https://a.com/x", "https://b.com/y"),
            (Some("https://b.com/y".into()), "Accept".into())
        );
        assert_eq!(hop("https://a.com/x", "https://a.com:8443/y").1, "Accept");
        assert_eq!(hop("https://a.com/x", "http://a.com/y").0, None);
    }

    #[test]
    fn resumed_parts_must_start_where_the_file_stops() {
        let start = |v: &str| range_start(&[("Content-Range".into(), v.into())]);
        assert_eq!(start("bytes 100-199/200"), Some(100));
        assert_eq!(start("Bytes 0-9/*"), Some(0));
        assert_eq!(start("bytes */200"), None);
        assert_eq!(start("items 1-2/3"), None);
        assert_eq!(start("bytes -5/9"), None);
        assert_eq!(range_start(&[]), None);
    }

    #[test]
    fn a_request_in_the_log_shows_no_key() {
        let line = |url| shown("GET", url).0;
        assert_eq!(
            line("https://api.kick.com/public/v1/chat?token=abc"),
            "Request GET api.kick.com/public/v1/chat"
        );
        assert_eq!(
            line("https://discord.com/api/webhooks/1/secret"),
            "Request GET discord.com"
        );
        assert_eq!(line("https://notkick.com/secret"), "Request GET notkick.com");
        assert_eq!(line("not an address"), "Request GET HTTP");
    }

    #[test]
    fn errors_never_show_the_path_or_query() {
        assert_eq!(
            site("https://discord.com/api/webhooks/1/secret?wait=true"),
            "discord.com"
        );
        assert_eq!(site("http://[::1]:8080/key/abc"), "[::1]:8080");
        assert_eq!(site("nonsense"), "HTTP");
    }

    #[test]
    fn response_heads() {
        let (status, headers, len) = head(b"HTTP/1.1 200 OK\r\nA: 1\r\nb:  two \r\nbad line\r\n\r\nbody")
            .unwrap()
            .unwrap();
        assert_eq!((status, len), (200, 45));
        assert_eq!(headers, [("A".into(), "1".into()), ("b".into(), "two".into())]);
        assert_eq!(head(b"HTTP/1.0 404\r\n\r\n").unwrap().unwrap().0, 404);
        assert_eq!(head(b"HTTP/1.1 200 OK\r\nA: 1\r\n").unwrap(), None);
        for bad in [
            &b"SSH-2.0 200 x\r\n\r\n"[..],
            b"HTTP/1.1 abc\r\n\r\n",
            b"HTTP/1.1 99\r\n\r\n",
            b"\r\n\r\n",
        ] {
            assert!(head(bad).is_err(), "{bad:?}");
        }
        // A head that never ends can't grow without bound.
        assert!(head(&vec![b'a'; MAX_HEAD + 1]).is_err());
        assert_eq!(head(&vec![b'a'; MAX_HEAD]).unwrap(), None);
    }

    #[test]
    fn chunk_sizes() {
        assert_eq!(chunk_size(b"1a"), Some(26));
        assert_eq!(chunk_size(b"1A ; name=value"), Some(26));
        assert_eq!(chunk_size(b"0"), Some(0));
        for bad in [&b""[..], b"zz", b"+5", b"-1", b"ffffffffffffffffff", b"\xff"] {
            assert_eq!(chunk_size(bad), None, "{bad:?}");
        }
    }

    /// The body each raw answer gives a GET (or `method`) with a `limit`, and whether all of it came.
    fn decode(wire: &[u8], method: &str, limit: usize) -> Result<(Vec<u8>, bool), String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (status, headers, len) = head(wire)?.ok_or("no head")?;
            let mut open = Open {
                status,
                headers,
                io: Box::new(tokio::io::join(tokio::io::empty(), tokio::io::sink())),
                rest: wire[len..].to_vec(),
                keep: None,
            };
            let mut out = Vec::new();
            let (n, complete) = body(&mut open, method, limit, &mut |p: &[u8]| {
                out.extend_from_slice(p);
                true
            })
            .await?;
            assert_eq!(n, out.len());
            Ok((out, complete))
        })
    }

    #[test]
    fn bodies_by_length_chunks_or_end() {
        let ok = |wire: &[u8]| decode(wire, "GET", 100).unwrap();
        assert_eq!(
            ok(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabcdef"),
            (b"abc".to_vec(), true)
        );
        assert_eq!(
            ok(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc"),
            (b"abc".to_vec(), false)
        );
        assert_eq!(ok(b"HTTP/1.0 200 OK\r\n\r\nto the end"), (b"to the end".to_vec(), true));
        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, Chunked\r\n\r\n3;x=y\r\nabc\r\n2\r\nde\r\n0\r\n\r\n";
        assert_eq!(ok(chunked), (b"abcde".to_vec(), true));
        // Cut short, over the limit, or a size that isn't one: never reported as all of it.
        let te = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        for (rest, got) in [
            ("3\r\nabc\r\n", "abc"),
            ("3\r\nab", "ab"),
            ("3\r\nabc\r\nzz\r\nmore\r\n0\r\n\r\n", "abc"),
            ("ffffffffffffffff\r\nabc", ""),
            ("3\r\nabc\r\n65\r\n", "abc"),
        ] {
            assert_eq!(
                ok(format!("{te}{rest}").as_bytes()),
                (got.as_bytes().to_vec(), false),
                "{rest:?}"
            );
        }
        let long_size = format!("{te}{}", "1".repeat(MAX_HEAD + 1));
        assert_eq!(ok(long_size.as_bytes()), (Vec::new(), false));
        assert_eq!(
            decode(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nabcde", "GET", 2).unwrap(),
            (b"ab".to_vec(), false)
        );
    }

    #[test]
    fn some_answers_have_no_body_whatever_they_say() {
        let empty = (Vec::new(), true);
        assert_eq!(
            decode(b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\n", "HEAD", 100).unwrap(),
            empty
        );
        assert_eq!(
            decode(b"HTTP/1.1 204 No Content\r\nContent-Length: 5\r\n\r\n", "GET", 100).unwrap(),
            empty
        );
        assert_eq!(
            decode(
                b"HTTP/1.1 304 Not Modified\r\nTransfer-Encoding: chunked\r\n\r\n",
                "GET",
                100
            )
            .unwrap(),
            empty
        );
    }

    /// An interim 100 or 103 is skipped; a cut or oversized answer is an error, not half a body.
    #[test]
    fn requests_skip_interim_answers_and_refuse_partial_bodies() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            tokio::spawn(async move {
                let replies: [&[u8]; 2] = [
                    b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </a>\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
                    b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort",
                ];
                for r in replies {
                    let (mut s, _) = l.accept().await.unwrap();
                    let _ = s.read(&mut [0u8; 1024]).await;
                    s.write_all(r).await.unwrap();
                }
            });
            let url = format!("http://127.0.0.1:{port}/");
            let r = request("POST", &url, &[], b"x").await.unwrap();
            assert_eq!((r.status, r.text().as_str()), (200, "ok"));
            assert!(r.headers.iter().all(|(k, _)| k != "Link"));
            let cut = request("GET", &url, &[], b"").await;
            assert!(matches!(cut, Err(e) if e.contains("cut short")));
        });
    }

    /// What a local server that sends each of `answers` in turn gives one GET each, and what it was asked.
    fn answered(answers: Vec<Vec<u8>>) -> Vec<(String, Result<Response, String>)> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://127.0.0.1:{}/", l.local_addr().unwrap().port());
            let mut got = Vec::new();
            for answer in answers {
                let serve = async {
                    let (mut s, _) = l.accept().await.unwrap();
                    let mut buf = [0u8; 1024];
                    let n = s.read(&mut buf).await.unwrap();
                    // The client may hang up halfway: that is what some answers are about.
                    let _ = s.write_all(&answer).await;
                    String::from_utf8_lossy(&buf[..n]).into_owned()
                };
                let (asked, r) = tokio::join!(serve, request("GET", &url, &[], b""));
                got.push((asked, r));
            }
            got
        })
    }

    fn gzip(body: &[u8]) -> Vec<u8> {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(body).unwrap();
        gz.finish().unwrap()
    }

    fn zipped(body: &[u8]) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Encoding: GZIP\r\nETag: 1\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        [head.as_bytes(), body].concat()
    }

    #[test]
    fn a_gzipped_answer_is_handed_on_unzipped() {
        let page = "<p>live</p>".repeat(20_000);
        let mut two = gzip(b"first, ");
        two.extend(gzip(b"second"));
        let got = answered(vec![
            zipped(&gzip(page.as_bytes())),
            zipped(&two),
            zipped(b""),
            b"HTTP/1.1 200 OK\r\nContent-Encoding: br\r\nContent-Length: 2\r\n\r\nxy".to_vec(),
        ]);
        assert!(got[0].0.contains("\r\nAccept-Encoding: gzip\r\n"));
        let first = got[0].1.as_ref().unwrap();
        assert_eq!(first.text(), page);
        assert_eq!(first.headers, [("ETag".to_string(), "1".to_string())]);
        let text = |i: usize| got[i].1.as_ref().unwrap().text();
        assert_eq!(
            (text(1).as_str(), text(2).as_str(), text(3).as_str()),
            ("first, second", "", "xy")
        );
    }

    /// A gzip that ends early, has a wrong byte or grows without end is a failed request, never half a page.
    #[test]
    fn a_broken_or_endless_gzip_is_a_failed_request() {
        let whole = gzip(&b"some words, some words".repeat(50));
        let mut wrong = whole.clone();
        *wrong.last_mut().unwrap() ^= 1;
        let bomb = gzip(&vec![0; MAX_BODY + 1]);
        assert!(bomb.len() < 20_000);
        let cut = [
            &b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\n\r\n"[..],
            &whole[..whole.len() / 2],
        ]
        .concat();
        for (asked, r) in answered(vec![
            zipped(&whole[..whole.len() - 3]),
            zipped(&wrong),
            zipped(b"not gzip at all"),
            zipped(&bomb),
            cut,
        ]) {
            assert!(r.is_err(), "{asked}");
        }
    }

    /// Whoever asks for a coding, and a download, gets the bytes as they were sent.
    #[test]
    fn a_download_and_a_coding_asked_for_are_left_alone() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://127.0.0.1:{}/", l.local_addr().unwrap().port());
            let body = gzip(b"signed");
            let answer = zipped(&body);
            let server = tokio::spawn(async move {
                let mut asked = Vec::new();
                for _ in 0..2 {
                    let (mut s, _) = l.accept().await.unwrap();
                    let mut buf = [0u8; 1024];
                    let n = s.read(&mut buf).await.unwrap();
                    asked.push(String::from_utf8_lossy(&buf[..n]).to_lowercase());
                    s.write_all(&answer).await.unwrap();
                }
                asked
            });
            let own = [("Accept-encoding".to_string(), "gzip, br".to_string())];
            assert_eq!(request("GET", &url, &own, b"").await.unwrap().body, body);
            let file = std::env::temp_dir().join(format!("streamerz-gz-{}", crate::engine::uuid()));
            let got = download(&url, &[], &file, 1 << 20).await.unwrap();
            assert!(got.complete);
            assert_eq!(std::fs::read(&file).unwrap(), body);
            std::fs::remove_file(file).unwrap();
            let asked = server.await.unwrap();
            assert!(asked[0].contains("gzip, br") && !asked[1].contains("accept-encoding"));
        });
    }

    /// Sends what `ask` asks to a local server that follows `script`: for each connection, the answer to each
    /// request on it; an empty one hangs up instead, and `...` says nothing. The requests, by connection.
    fn over_connections<F: std::future::Future<Output = ()>>(
        script: &'static [&'static [&'static str]],
        ask: impl FnOnce(String) -> F,
    ) -> Vec<Vec<String>> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://127.0.0.1:{}/", l.local_addr().unwrap().port());
            let got = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let seen = got.clone();
            let server = tokio::spawn(async move {
                for (at, answers) in script.iter().enumerate() {
                    let (mut s, _) = l.accept().await.unwrap();
                    seen.lock().unwrap().push(Vec::new());
                    let seen = seen.clone();
                    tokio::spawn(async move {
                        let mut buf = [0u8; 1024];
                        for answer in *answers {
                            let n = s.read(&mut buf).await.unwrap();
                            if n == 0 {
                                return;
                            }
                            let request = String::from_utf8_lossy(&buf[..n]).into_owned();
                            seen.lock().unwrap()[at].push(request);
                            match *answer {
                                "" => return,
                                "..." => std::future::pending().await,
                                answer => s.write_all(answer.as_bytes()).await.unwrap(),
                            }
                        }
                        // Open until the client hangs up.
                        while matches!(s.read(&mut buf).await, Ok(n) if n > 0) {}
                    });
                }
                std::future::pending::<()>().await;
            });
            ask(url).await;
            server.abort();
            let got = got.lock().unwrap().clone();
            got
        })
    }

    async fn reads(url: &str, times: usize) {
        for _ in 0..times {
            let r = read("POST", url, &[], b"q").await.unwrap();
            assert_eq!((r.status, r.text().as_str()), (200, "ok"));
        }
    }

    const OK: &str = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
    const CHUNKED: &str = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nok\r\n0\r\n\r\n";

    #[test]
    fn reads_share_a_connection_and_nothing_else_does() {
        let got = over_connections(&[&[OK, CHUNKED, OK, OK], &[OK]], |url| async move {
            reads(&url, 3).await;
            // It may do something: a connection of its own, closed after it, and the kept one stays.
            assert_eq!(request("POST", &url, &[], b"do").await.unwrap().status, 200);
            reads(&url, 1).await;
        });
        assert_eq!((got[0].len(), got[1].len()), (4, 1));
        assert!(got[0]
            .iter()
            .all(|r| !r.contains("Connection:") && r.ends_with("\r\n\r\nq")));
        assert!(got[1][0].contains("\r\nConnection: close\r\n"));
    }

    /// Closed while it waited, closed as it was asked, or gone without a word: asked again over a new one.
    #[test]
    fn a_kept_connection_that_died_is_replaced() {
        let got = over_connections(
            &[&[OK, ""], &[OK, "..."], &[OK]],
            |url| async move { reads(&url, 3).await },
        );
        assert_eq!(got.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1]);
        // What isn't answered the first time over a new one is an error, as ever.
        let got = over_connections(&[&[""], &[OK]], |url| async move {
            assert!(read("GET", &url, &[], b"").await.is_err());
            reads(&url, 1).await;
        });
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn a_connection_that_ends_with_its_answer_is_not_kept() {
        let got = over_connections(
            &[
                &["HTTP/1.1 200 OK\r\nConnection: x, Close\r\nContent-Length: 2\r\n\r\nok"],
                &["HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nok"],
                &["HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nokmore"],
                &[OK],
            ],
            |url| async move { reads(&url, 4).await },
        );
        assert_eq!(got.len(), 4);
    }

    #[test]
    fn kept_connections_are_few_and_end_by_themselves() {
        let waiting = || IDLE.with_borrow(|(idle, _)| idle.len());
        over_connections(&[&[OK], &[OK], &[OK], &[OK], &[OK]], |url| async move {
            let one = || reads(&url, 1);
            tokio::join!(one(), one(), one(), one(), one());
            assert_eq!(waiting(), MAX_IDLE);
            tokio::time::sleep(KEEP * 2).await;
            assert_eq!(waiting(), 0);
            // Nothing is left that would wake an idle program.
            assert!(IDLE.with_borrow(|(_, dropping)| dropping.as_ref().unwrap().is_finished()));
        });
    }

    /// Text from chat often lands in a Fetch URL address: it must reach the server as one request.
    #[test]
    fn request_targets_are_encoded_and_lines_cannot_be_injected() {
        let path = |url: &str| parse(url).map(|p| p.3);
        assert_eq!(
            path("http://h/search?q=hello world").unwrap(),
            "/search?q=hello%20world"
        );
        assert_eq!(
            path("http://h/a b?q=café|\"x\"").unwrap(),
            "/a%20b?q=caf%C3%A9%7C%22x%22"
        );
        assert_eq!(path("http://h/?q=a%2Bb&r=[1]").unwrap(), "/?q=a%2Bb&r=[1]");
        assert!(path("http://h/x\r\nHost: evil").is_err());
        assert!(path("http://h/x\ty").is_err());
        let ok = |k: &str, v: &str| request_head("GET", "h", "/", &[(k.into(), v.into())], 0, false, false);
        assert!(ok("X-Test", "a b").unwrap().contains("X-Test: a b\r\n"));
        assert!(ok("X-Test", "a\r\nX-Evil: 1").is_err());
        assert!(ok("X-Test\n", "a").is_err());
        assert!(ok("X:Test", "a").is_err());
        assert!(request_head("GET /x HTTP/1.1\r\n", "h", "/", &[], 0, false, false).is_err());
        let post = request_head(
            "POST",
            "h",
            "/",
            &[("User-Agent".into(), "Mine".into())],
            0,
            true,
            false,
        )
        .unwrap();
        assert!(post.ends_with("Accept-Encoding: gzip\r\nUser-Agent: Mine\r\nContent-Length: 0\r\n\r\n"));
        assert!(!post.contains("Streamerz"));
    }

    #[test]
    fn preview_requests_limit_bytes_and_never_follow_a_redirect() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/preview", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let redirect = "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/other\r\nContent-Length: 0\r\n\r\n";
                for reply in [
                    redirect,
                    redirect,
                    "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello",
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
                ] {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let mut buf = [0; 1024];
                    assert!(socket.read(&mut buf).await.unwrap() > 0);
                    socket.write_all(reply.as_bytes()).await.unwrap();
                }
            });
            assert_eq!(small_get(&url, &[], 4).await.unwrap().status, 302);
            let path = std::env::temp_dir().join(crate::engine::uuid());
            let result = download_with_redirects(&url, &[], &path, 8, false).await;
            assert!(matches!(result, Err(msg) if msg.contains("unexpected redirect")));
            assert!(!path.exists());
            assert!(small_get(&url, &[], 4).await.is_err());
            assert_eq!(small_get(&url, &[], 4).await.unwrap().body, b"ok");
            server.await.unwrap();
        });
    }

    /// Against a one-shot local server: chunked body, then a redirect to a plain one.
    #[test]
    fn local_server() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            tokio::spawn(async move {
                let replies: [&[u8]; 2] = [
                    b"HTTP/1.1 302 Found\r\nLocation: /b\r\n\r\n",
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
                ];
                for r in replies {
                    let (mut s, _) = l.accept().await.unwrap();
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf).await;
                    s.write_all(r).await.unwrap();
                }
            });
            let r = request("GET", &format!("http://127.0.0.1:{port}/a"), &[], b"")
                .await
                .unwrap();
            assert_eq!((r.status, r.text().as_str()), (200, "hello world"));
        });
    }

    /// Bigger than any in-memory body (the 1.7.0 update failed at 16 MB), with and without a length,
    /// and a body cut short.
    #[test]
    fn downloads_stream_to_a_file() {
        use sha2::Digest;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let data: Vec<u8> = (0..(20usize << 20)).map(|i| (i % 251) as u8).collect();
        let want = crate::fmt::hex(&sha2::Sha256::digest(&data));
        let dir = std::env::temp_dir().join(format!("streamerz-download-{}", crate::engine::uuid()));
        std::fs::create_dir_all(&dir).unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            let served = data.clone();
            tokio::spawn(async move {
                for kind in 0..3 {
                    let (mut s, _) = l.accept().await.unwrap();
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf).await;
                    match kind {
                        0 => {
                            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", served.len());
                            s.write_all(head.as_bytes()).await.unwrap();
                            s.write_all(&served).await.unwrap();
                        }
                        1 => {
                            s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
                                .await
                                .unwrap();
                            for piece in served.chunks(1 << 20) {
                                s.write_all(format!("{:x}\r\n", piece.len()).as_bytes()).await.unwrap();
                                s.write_all(piece).await.unwrap();
                                s.write_all(b"\r\n").await.unwrap();
                            }
                            s.write_all(b"0\r\n\r\n").await.unwrap();
                        }
                        _ => {
                            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", served.len());
                            s.write_all(head.as_bytes()).await.unwrap();
                            s.write_all(&served[..1000]).await.unwrap();
                        }
                    }
                }
            });
            let url = format!("http://127.0.0.1:{port}/f");
            for kind in 0..2 {
                let to = dir.join(format!("f{kind}"));
                let got = download(&url, &[], &to, 64 << 20).await.unwrap();
                assert!(got.complete, "kind {kind}");
                assert_eq!((got.len, got.sha256.as_str()), (data.len() as u64, want.as_str()));
                assert_eq!(std::fs::metadata(&to).unwrap().len(), data.len() as u64);
                assert_eq!(got.magic, data[..4]);
            }
            let got = download(&url, &[], &dir.join("cut"), 64 << 20).await.unwrap();
            assert!(!got.complete);
            assert_eq!(got.len, 1000);
        });
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Cancelling closes the connection: the rest of the file is never downloaded.
    #[test]
    fn a_cancelled_download_stops_at_once() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("streamerz-cancel-{}", crate::engine::uuid()));
        std::fs::create_dir_all(&dir).unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            // Sends some of a large file, then nothing: only a client that hangs up lets it end.
            let server = tokio::spawn(async move {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await.unwrap();
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\n")
                    .await
                    .unwrap();
                s.write_all(&[7; 20_000]).await.unwrap();
                while matches!(s.read(&mut buf).await, Ok(n) if n > 0) {}
            });
            let url = format!("http://127.0.0.1:{port}/voice");
            let stop = |done: u64, _| done == 0;
            let to = dir.join("part");
            let got = download_resumable(&url, &[], &to, 1 << 20, stop);
            let got = tokio::time::timeout(std::time::Duration::from_secs(5), got)
                .await
                .expect("it went on");
            assert_eq!(got.err().as_deref(), Some("cancelled"));
            tokio::time::timeout(std::time::Duration::from_secs(5), server)
                .await
                .expect("still connected")
                .unwrap();
        });
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A download cut mid-way or cancelled keeps its `.part` file and resumes via `Range`.
    #[test]
    fn resumable_download_picks_up_and_verifies_sha256() {
        use sha2::Digest;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let data: Vec<u8> = (0..128_000usize).map(|i| (i % 241) as u8).collect();
        let want = crate::fmt::hex(&sha2::Sha256::digest(&data));
        let dir = std::env::temp_dir().join(format!("streamerz-resume-{}", crate::engine::uuid()));
        std::fs::create_dir_all(&dir).unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            let served = data.clone();
            tokio::spawn(async move {
                // Request 1: cut short after 40 KB; Request 2: serve the rest as 206 Partial Content.
                for req_idx in 0..2 {
                    let (mut s, _) = l.accept().await.unwrap();
                    let mut buf = [0u8; 2048];
                    let n = s.read(&mut buf).await.unwrap();
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let offset = req
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("range: bytes=")?.split('-').next()?.parse::<usize>().ok())
                        .unwrap_or(0);
                    if req_idx == 0 {
                        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", served.len());
                        s.write_all(head.as_bytes()).await.unwrap();
                        s.write_all(&served[..40_000]).await.unwrap();
                    } else {
                        assert_eq!(offset, 40_000, "second request must resume at 40000");
                        let rest = &served[offset..];
                        let head = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\n\r\n",
                            offset,
                            served.len() - 1,
                            served.len(),
                            rest.len()
                        );
                        s.write_all(head.as_bytes()).await.unwrap();
                        s.write_all(rest).await.unwrap();
                    }
                }
            });
            let url = format!("http://127.0.0.1:{port}/model.tar.bz2");
            let to = dir.join("model.part");
            let first = download_resumable(&url, &[], &to, 1 << 20, |_, _| true).await.unwrap();
            assert!(!first.complete);
            assert_eq!(first.len, 40_000);
            let mut saw_progress = false;
            let second = download_resumable(&url, &[], &to, 1 << 20, |done, total| {
                if done > 40_000 && total == Some(data.len() as u64) {
                    saw_progress = true;
                }
                true
            })
            .await
            .unwrap();
            assert!(saw_progress);
            assert!(second.complete);
            assert_eq!(second.len, data.len() as u64);
            assert_eq!(second.sha256, want);
        });
        std::fs::remove_dir_all(dir).unwrap();
    }
}
