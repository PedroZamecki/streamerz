//! Real pictures and fonts for an overlay, from the internet and free to use: what makes one look made by a
//! person. Pictures come from Openverse, only those in the public domain or CC0, and from the open collection of
//! the Cleveland Museum of Art; fonts from Google Fonts. All are copied into the overlay's own files, so a stream
//! never waits for a site, and `CREDITS.txt` says whose they are.

use crate::commands::percent;
use crate::groups;
use crate::http;
use crate::{engine::Engine, overlay_shot};
use base64::Engine as _;
use serde_json::{json, Value};
use std::rc::Rc;
use streamerz_common::picture;

/// Where everything comes from. Openverse answers some ten searches a day for each connection, the museum any.
struct Sites<'a> {
    openverse: &'a str,
    museum: &'a str,
    fonts: &'a str,
    font_files: &'a str,
}
const SITES: Sites = Sites {
    openverse: "https://api.openverse.org/v1/images/",
    museum: "https://openaccess-api.clevelandart.org/api/artworks/",
    fonts: "https://fonts.googleapis.com/css2?family=",
    font_files: "https://fonts.gstatic.com/",
};
const CREDITS: &str = "CREDITS.txt";
/// How many results each site gives, and how many are shown: what fits in one picture an assistant can look at.
const PER_PAGE: usize = 8;
const SHOWN: usize = 12;
const MAX_BYTES: usize = 16 << 20;
/// The longest side a picture keeps: enough for half of a 1080p screen at its full height.
const SIDE: u32 = 1100;

/// Cuts the drawing out of its plain paper, as with scissors: what touches the border and has its colour goes,
/// small specks too, and a thin edge of clean paper stays around the rest.
const CUT: &str = r##"const [img] = await pictures();
const scale = Math.min(1, input.side / Math.max(img.naturalWidth, img.naturalHeight));
const w = Math.max(1, Math.round(img.naturalWidth * scale)), h = Math.max(1, Math.round(img.naturalHeight * scale));
const sheet = () => { const c = document.createElement("canvas"); c.width = w; c.height = h; return [c, c.getContext("2d", { willReadFrequently: true })]; };
const [c, ctx] = sheet();
ctx.drawImage(img, 0, 0, w, h);
if (input.cut) {
  const data = ctx.getImageData(0, 0, w, h), px = data.data, n = w * h;
  const ring = [[], [], []], rim = Math.max(2, Math.round(Math.min(w, h) * .015));
  for (let y = 0; y < h; y += 2) for (let x = 0; x < w; x += 2)
    if (x < rim || y < rim || x >= w - rim || y >= h - rim) for (let k = 0; k < 3; k++) ring[k].push(px[(y * w + x) * 4 + k]);
  const paper = ring.map(list => list.sort((a, b) => a - b)[list.length >> 1]);
  const plain = i => Math.max(...paper.map((p, k) => Math.abs(px[i * 4 + k] - p))) < 38;
  // 1: paper outside. Then every island of the rest gets a number, and small ones go.
  const kind = new Int32Array(n), stack = [];
  const flood = (mark, test) => {
    let size = 0;
    while (stack.length) {
      const i = stack.pop(), x = i % w;
      size++;
      for (const j of [x ? i - 1 : -1, x < w - 1 ? i + 1 : -1, i - w, i + w])
        if (j >= 0 && j < n && !kind[j] && test(j)) { kind[j] = mark; stack.push(j); }
    }
    return size;
  };
  const start = i => { if (!kind[i] && plain(i)) { kind[i] = 1; stack.push(i); } };
  for (let x = 0; x < w; x++) { start(x); start(n - w + x); }
  for (let y = 0; y < h; y++) { start(y * w); start(y * w + w - 1); }
  flood(1, plain);
  const sizes = [0, 0];
  for (let i = 0; i < n; i++) if (!kind[i]) { kind[i] = sizes.length; stack.push(i); sizes.push(flood(sizes.length, () => true)); }
  const least = Math.max(...sizes) * .01, kept = i => kind[i] > 1 && sizes[kind[i]] > least;
  const [mask, m] = sheet(), shape = m.createImageData(w, h);
  let count = 0;
  for (let i = 0; i < n; i++) if (kept(i)) { shape.data[i * 4 + 3] = 255; count++; }
  if (count < n * .01) throw "nothing to cut out: the picture is all background";
  if (count > n * .97) throw "its background isn't one plain colour, so it can't be cut out: use it whole, without cut";
  m.putImageData(shape, 0, 0);
  const [soft, s] = sheet();
  s.filter = `blur(${input.edge}px)`;
  s.drawImage(mask, 0, 0);
  const wide = s.getImageData(0, 0, w, h).data, clean = [253, 249, 240];
  for (let i = 0; i < n; i++) {
    const inside = kept(i);
    for (let k = 0; k < 3; k++) px[i * 4 + k] = inside ? Math.min(255, px[i * 4 + k] / Math.max(paper[k], 60) * clean[k]) : clean[k];
    px[i * 4 + 3] = inside ? 255 : Math.max(0, Math.min(255, (wide[i * 4 + 3] - 40) * 6));
  }
  ctx.putImageData(data, 0, 0);
  let [l, t, r, b] = [w, h, 0, 0];
  for (let i = 0; i < n; i++) if (px[i * 4 + 3] > 8) { const x = i % w, y = i / w | 0; l = Math.min(l, x); r = Math.max(r, x); t = Math.min(t, y); b = Math.max(b, y); }
  const out = document.createElement("canvas");
  out.width = r - l + 1;
  out.height = b - t + 1;
  out.getContext("2d").drawImage(c, -l, -t);
  return out.toDataURL("image/webp", .86);
}
return c.toDataURL("image/webp", .86);"##;

/// The results of a search on one sheet, numbered.
const SHEET: &str = r##"const all = await Promise.all(addresses.map(src => new Promise(done => {
  const img = new Image();
  img.onload = () => done(img);
  img.onerror = () => done(null);
  img.src = src;
})));
const c = document.createElement("canvas"), cell = 280, columns = 4;
c.width = cell * columns;
c.height = cell * Math.ceil(all.length / columns);
const ctx = c.getContext("2d");
ctx.fillStyle = "#6b6b70";
ctx.fillRect(0, 0, c.width, c.height);
all.forEach((img, i) => {
  const x = i % columns * cell, y = Math.floor(i / columns) * cell;
  if (img) {
    const s = Math.min((cell - 12) / img.naturalWidth, (cell - 12) / img.naturalHeight);
    ctx.drawImage(img, x + (cell - img.naturalWidth * s) / 2, y + (cell - img.naturalHeight * s) / 2, img.naturalWidth * s, img.naturalHeight * s);
  }
  ctx.fillStyle = "#000";
  ctx.fillRect(x + 6, y + 6, 40, 34);
  ctx.fillStyle = "#fff";
  ctx.font = "bold 24px sans-serif";
  ctx.fillText(input.numbers[i], x + 14, y + 32);
});
return c.toDataURL("image/png");"##;

fn text<'a>(req: &'a Value, key: &str) -> &'a str {
    req[key].as_str().unwrap_or_default().trim()
}

/// `overlay_art`: `query` searches pictures, `picture` (its id) with `overlay` brings one in, `font` with `overlay` a font.
pub async fn request(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    request_from(engine, req, &SITES).await
}

async fn request_from(engine: &Rc<Engine>, req: &Value, sites: &Sites<'_>) -> Result<Value, String> {
    let overlay = text(req, "overlay");
    if !text(req, "query").is_empty() {
        return search(req, sites).await;
    }
    if !groups::exists(&engine.config(), overlay) {
        return Err("overlay: the name of an overlay (overlays lists them), or query to search pictures".into());
    }
    if !text(req, "font").is_empty() {
        return add_font(engine, overlay, text(req, "font"), sites).await;
    }
    if !text(req, "picture").is_empty() {
        return add_picture(engine, req, overlay, sites).await;
    }
    Err("query to search pictures, picture (its id) to add one of them, or font to add a font".into())
}

/// What a site answered, or what to do about it.
fn answered(site: &str, answer: Result<http::Response, String>) -> Result<Vec<u8>, String> {
    let answer = answer
        .map_err(|error| format!("{site} can't be reached ({error}). Nothing was changed: try again in a moment"))?;
    match answer.status {
        200 => Ok(answer.body),
        429 => Err(format!(
            "{site} has a limit for each connection, some of them a day, and it was reached: try again later"
        )),
        404 | 400 => Err(format!("{site} has nothing by that name")),
        status => Err(format!(
            "{site} answered {status}. Nothing was changed: try again in a moment"
        )),
    }
}

async fn ask(site: &str, url: &str) -> Result<Vec<u8>, String> {
    answered(site, http::request_patiently("GET", url, &[], b"").await)
}

/// One result of Openverse, with only what is needed to choose and to credit.
fn found(item: &Value) -> Option<Value> {
    let licence = item["license"].as_str().filter(|l| matches!(*l, "cc0" | "pdm"))?;
    Some(json!({
        "id": item["id"].as_str()?,
        "title": item["title"].as_str().unwrap_or("Untitled"),
        "by": item["creator"].as_str().unwrap_or_default(),
        "source": item["source"].as_str().unwrap_or_default(),
        "licence": if licence == "cc0" { "CC0" } else { "Public domain" },
        "page": item["foreign_landing_url"].as_str().unwrap_or_default(),
        "width": item["width"], "height": item["height"],
    }))
}

/// The same for one of the museum. Its numbers get a mark, so an id says where it is from.
const MUSEUM: &str = "cma-";
fn found_in_museum(item: &Value) -> Option<Value> {
    item["share_license_status"]
        .as_str()
        .filter(|status| *status == "CC0")?;
    let web = &item["images"]["web"];
    let number = |key: &str| web[key].as_str().and_then(|n| n.parse::<u32>().ok());
    Some(json!({
        "id": format!("{MUSEUM}{}", item["id"].as_u64()?),
        "title": item["title"].as_str().unwrap_or("Untitled"),
        "by": item["creators"][0]["description"].as_str().unwrap_or("The Cleveland Museum of Art"),
        "source": "clevelandart", "licence": "CC0",
        "page": item["url"].as_str().unwrap_or_default(),
        "width": number("width"), "height": number("height"),
        "small": web["url"].as_str()?,
    }))
}

/// The results of one site, as `found` reads them.
async fn results(site: &str, url: &str, list: &str, found: fn(&Value) -> Option<Value>) -> Result<Vec<Value>, String> {
    let body: Value = serde_json::from_slice(&ask(site, url).await?)
        .map_err(|_| format!("{site} answered something else: try again in a moment"))?;
    Ok(body[list].as_array().into_iter().flatten().filter_map(found).collect())
}

async fn search(req: &Value, sites: &Sites<'_>) -> Result<Value, String> {
    let query = percent(text(req, "query"), |b| b.is_ascii_alphanumeric());
    let page = req["page"].as_u64().unwrap_or(1).clamp(1, 20);
    let open = format!(
        "{}?q={query}&license=cc0,pdm&mature=false&page_size={PER_PAGE}&page={page}",
        sites.openverse
    );
    let museum = format!(
        "{}?q={query}&cc0=1&has_image=1&limit={PER_PAGE}&skip={}&fields=id,title,creators,images,share_license_status,url",
        sites.museum,
        (page as usize - 1) * PER_PAGE
    );
    let (open, museum) = tokio::join!(
        results("Openverse", &open, "results", found),
        results("The museum", &museum, "data", found_in_museum)
    );
    // One of them is enough. The other's trouble is told, so nobody takes a short list for all there is.
    let mut note = None;
    let (open, museum) = match (open, museum) {
        (Err(error), Err(_)) => return Err(error),
        (open, museum) => {
            let mut or_none = |found: Result<Vec<Value>, String>| {
                found.unwrap_or_else(|error| {
                    note = Some(error);
                    Vec::new()
                })
            };
            (or_none(open), or_none(museum))
        }
    };
    let mut results = Vec::new();
    let (mut open, mut museum) = (open.into_iter(), museum.into_iter());
    loop {
        let two = [open.next(), museum.next()];
        if two.iter().all(Option::is_none) {
            break;
        }
        results.extend(two.into_iter().flatten());
    }
    let mut images: Vec<Vec<u8>> = Vec::new();
    if req["inline"] != false {
        // What can't be looked at can't be chosen: those without a small picture go.
        let small = results.iter().map(|r| match r["small"].as_str() {
            Some(url) => url.to_owned(),
            None => format!("{}{}/thumb/", sites.openverse, r["id"].as_str().unwrap_or_default()),
        });
        let small = futures_util::future::join_all(small.map(|url| async move {
            let answer = http::request("GET", &url, &[], b"").await.ok()?;
            (answer.status == 200 && picture::size(&answer.body).is_some()).then_some(answer.body)
        }))
        .await;
        (results, images) = results
            .into_iter()
            .zip(small)
            .filter_map(|(r, i)| Some((r, i?)))
            .unzip();
    }
    results.truncate(SHOWN);
    images.truncate(SHOWN);
    for result in &mut results {
        if let Some(result) = result.as_object_mut() {
            result.remove("small");
        }
    }
    let mut out = json!({"results": results, "page": page, "next": if results.is_empty() {
        "Nothing by that name: try fewer or plainer words, as moth or paper"
    } else {
        "Look at them, then call again with the id as picture, and overlay (cut: true cuts one out of plain paper)"
    }});
    if let Some(note) = note {
        out["note"] = note.into();
    }
    if !images.is_empty() {
        let images: Vec<(&str, &[u8])> = images.iter().map(|bytes| ("image/jpeg", bytes.as_slice())).collect();
        let numbers: Vec<String> = (1..=images.len()).map(|n| n.to_string()).collect();
        match overlay_shot::canvas(SHEET, &images, json!({"numbers": numbers})).await {
            Ok(png) => {
                let data = base64::engine::general_purpose::STANDARD.encode(png);
                out["inlineImage"] = json!({"data": data, "mimeType": "image/png"});
            }
            Err(error) => out["sheet"] = format!("no picture of the results: {error}").into(),
        }
    }
    Ok(out)
}

/// Of the museum's two sizes, the smallest that is large enough and not too heavy.
fn museum_file(images: &Value) -> Option<&str> {
    let number = |size: &str, key: &str| {
        images[size][key]
            .as_str()
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0)
    };
    let large = number("web", "width").max(number("web", "height")) >= SIDE;
    let print = number("print", "filesize");
    let size = if large || print == 0 || print as usize > MAX_BYTES / 2 {
        "web"
    } else {
        "print"
    };
    images[size]["url"].as_str()
}

async fn add_picture(engine: &Rc<Engine>, req: &Value, overlay: &str, sites: &Sites<'_>) -> Result<Value, String> {
    let id = text(req, "picture");
    let number = id.strip_prefix(MUSEUM);
    if !number.unwrap_or(id).bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err("picture: the id of a search result".into());
    }
    let (site, url) = match number {
        Some(number) => ("The museum", format!("{}{number}", sites.museum)),
        None => ("Openverse", format!("{}{id}/", sites.openverse)),
    };
    let about: Value = serde_json::from_slice(&ask(site, &url).await?)
        .map_err(|_| format!("{site} answered something else: try again in a moment"))?;
    let (item, from) = match number {
        Some(_) => (found_in_museum(&about["data"]), museum_file(&about["data"]["images"])),
        None => (found(&about), about["url"].as_str()),
    };
    let item = item.ok_or("only pictures in the public domain or CC0 can be added")?;
    let from = from.filter(|url| url.starts_with("https://") || sites.openverse.starts_with("http://"));
    let bytes = ask(
        "The site of the picture",
        from.ok_or("the picture has no safe address")?,
    )
    .await?;
    let (format, width, height) = picture::size(&bytes).ok_or("that address gave no picture: choose another one")?;
    if bytes.len() > MAX_BYTES || u64::from(width) * u64::from(height) > 60_000_000 {
        return Err("that picture is too big: choose another one".into());
    }
    let cut = req["cut"] == true;
    let made = overlay_shot::canvas(
        CUT,
        &[(format.mime(), &bytes)],
        json!({"cut": cut, "side": SIDE, "edge": 5}),
    )
    .await;
    let (bytes, extension) = match made {
        Ok(webp) => (webp, "webp"),
        Err(error) if cut => return Err(format!("could not cut it out: {error}")),
        // With no browser on this computer it comes as it is.
        Err(_) => (bytes, format.mime().trim_start_matches("image/")),
    };
    let wanted = match text(req, "name") {
        "" => item["title"].as_str().unwrap_or("picture"),
        name => name,
    };
    let stem: String = wanted
        .rsplit_once('.')
        .map_or(wanted, |(stem, _)| stem)
        .chars()
        .take(40)
        .collect();
    let words: Vec<String> = stem
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let name = format!(
        "art/{}.{extension}",
        if words.is_empty() {
            "picture".into()
        } else {
            words.join("-")
        }
    );
    let field = |key: &str| item[key].as_str().unwrap_or_default().to_owned();
    let by = Some(field("by"))
        .filter(|by| !by.is_empty())
        .map(|by| format!(", {by}"))
        .unwrap_or_default();
    let credit = format!("{}{by}. {}. {}", field("title"), field("licence"), field("page"));
    let name = keep(engine, overlay, &name, &bytes, &credit)?;
    let size = picture::size(&bytes).map(|(_, w, h)| [w, h]);
    Ok(
        json!({"overlay": overlay, "file": name, "bytes": bytes.len(), "size": size, "credit": credit, "creditsIn": CREDITS}),
    )
}

async fn add_font(engine: &Rc<Engine>, overlay: &str, font: &str, sites: &Sites<'_>) -> Result<Value, String> {
    if let Some(own) = super::fonts::names().find(|name| name.eq_ignore_ascii_case(font)) {
        return Ok(json!({"font": own, "css": format!("font-family: \"{own}\""),
            "note": "It comes with Streamerz: write its name in font-family, there is nothing to add"}));
    }
    if font.len() > 60 || !font.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ') {
        return Err("font: the name of a font of Google Fonts, as Rubik Wet Paint".into());
    }
    let css = ask("Google Fonts", &format!("{}{}", sites.fonts, font.replace(' ', "+"))).await?;
    let css = String::from_utf8_lossy(&css).into_owned();
    let from = css
        .split("url(")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .filter(|url| url.starts_with(sites.font_files));
    let bytes = ask("Google Fonts", from.ok_or("Google Fonts gave no file for that font")?).await?;
    let extension = match bytes.get(..4) {
        Some(b"wOF2") => "woff2",
        Some([0, 1, 0, 0]) | Some(b"true") => "ttf",
        Some(b"OTTO") => "otf",
        _ => return Err("Google Fonts gave no font: try again in a moment".into()),
    };
    if bytes.len() > MAX_BYTES {
        return Err("that font is too big for an overlay: choose another one".into());
    }
    let name = format!("fonts/{}.{extension}", font.to_ascii_lowercase().replace(' ', "-"));
    let credit = format!(
        "{font}, a font of Google Fonts, under its open licence. https://fonts.google.com/specimen/{}",
        font.replace(' ', "+")
    );
    let name = keep(engine, overlay, &name, &bytes, &credit)?;
    Ok(
        json!({"overlay": overlay, "file": name, "bytes": bytes.len(), "credit": credit, "creditsIn": CREDITS,
        "css": format!("@font-face {{ font-family: \"{font}\"; src: url({name}); }}")}),
    )
}

/// Puts the file in the overlay, in place of one with the same name, and its credit in CREDITS.txt. Both or none.
fn keep(engine: &Rc<Engine>, overlay: &str, name: &str, bytes: &[u8], credit: &str) -> Result<String, String> {
    let line = format!("{name}: {credit}");
    let mut kept = Err(String::new());
    engine.change(|config| {
        let old = groups::read_file(config, overlay, CREDITS)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let own = format!("{name}: ");
        let mut credits: Vec<&str> = old.lines().filter(|l| !l.starts_with(&own)).collect();
        credits.push(&line);
        let credits = credits.join("\n") + "\n";
        let mut meta = groups::meta(config, overlay);
        for (name, bytes) in [(name, bytes), (CREDITS, credits.as_bytes())] {
            meta.files.retain(|f| f.name != name);
            meta.files.push(groups::File {
                name: name.into(),
                content: base64::engine::general_purpose::STANDARD.encode(bytes),
                size: 0,
            });
        }
        kept = groups::set_meta(config, overlay, meta);
    });
    kept.map(|()| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A site that answers each request with the next of `answers`: a status and a body. None: it hangs up halfway.
    async fn site(answers: Vec<Option<(u16, Vec<u8>)>>) -> (String, Rc<Cell<usize>>) {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}/", socket.local_addr().unwrap());
        let asked = Rc::new(Cell::new(0));
        let count = asked.clone();
        tokio::task::spawn_local(async move {
            for answer in answers {
                let (mut tcp, _) = socket.accept().await.unwrap();
                count.set(count.get() + 1);
                let mut buf = [0; 4096];
                let _ = tcp.read(&mut buf).await;
                let _ = match answer {
                    Some((status, body)) => {
                        let head = format!(
                            "HTTP/1.1 {status} x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = tcp.write_all(head.as_bytes()).await;
                        tcp.write_all(&body).await
                    }
                    None => {
                        tcp.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 9999\r\n\r\n{\"half")
                            .await
                    }
                };
                let _ = tcp.shutdown().await;
            }
        });
        (at, asked)
    }

    const NONE: Sites = Sites {
        openverse: "",
        museum: "",
        fonts: "",
        font_files: "",
    };
    fn only(openverse: &str) -> Sites<'_> {
        Sites { openverse, ..NONE }
    }

    fn engine() -> Rc<Engine> {
        let engine = crate::engine::tests::engine(json!({"actions": []}));
        engine.change(|config| {
            groups::set_meta(
                config,
                "Mine",
                serde_json::from_value(json!({"files": [{"name": "index.html", "content": "PGI+"}]})).unwrap(),
            )
            .unwrap();
        });
        engine
    }

    fn item(id: &str, licence: &str, url: &str) -> Value {
        json!({"id": id, "title": "Sunflower (1777)", "creator": "A garden", "license": licence, "source": "flickr", "url": url,
            "foreign_landing_url": "https://example.com/1", "width": 2, "height": 2})
    }

    #[test]
    fn a_search_that_fails_says_so_and_the_next_one_works() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let e = engine();
            let list = json!({"result_count": 2, "results": [item("a1", "cc0", ""), item("b2", "by", "")]});
            let (at, asked) = site(vec![
                None,
                Some((503, vec![])),
                Some((200, list.to_string().into_bytes())),
            ])
            .await;
            let ask = json!({"query": "sunflower & moon", "inline": false});
            for wrong in ["can't be reached", "answered 503"] {
                let error = request_from(&e, &ask, &only(&at)).await.unwrap_err();
                assert!(error.contains(wrong) && error.contains("try again"), "{error}");
            }
            let found = request_from(&e, &ask, &only(&at)).await.unwrap();
            assert_eq!(asked.get(), 3);
            // One that isn't free of copyright is never offered.
            assert_eq!(found["results"].as_array().unwrap().len(), 1);
            assert_eq!(found["results"][0]["licence"], "CC0");
        });
    }

    #[test]
    fn one_site_that_says_no_leaves_the_other_s_pictures() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let e = engine();
            let work = |id: u32, status: &str| {
                json!({"id": id, "title": "Lily", "creators": [], "share_license_status": status, "url": "https://example.com/1",
                    "images": {"web": {"url": "https://example.com/web.jpg", "width": "900", "height": "700"}}})
            };
            let works = json!({"data": [work(7, "CC0"), work(8, "Copyrighted")]})
                .to_string()
                .into_bytes();
            let (openverse, _) = site(vec![Some((429, vec![])), Some((429, vec![])), Some((429, vec![]))]).await;
            let (museum, _) = site(vec![Some((200, works))]).await;
            let sites = Sites {
                openverse: &openverse,
                museum: &museum,
                ..NONE
            };
            let out = request_from(&e, &json!({"query": "lily", "inline": false}), &sites)
                .await
                .unwrap();
            assert_eq!(out["results"].as_array().unwrap().len(), 1, "{out}");
            assert_eq!(out["results"][0]["id"], "cma-7");
            assert!(out["results"][0].get("small").is_none());
            assert!(out["note"].as_str().unwrap().contains("Openverse has a limit"), "{out}");
        });
    }

    #[test]
    fn the_museum_s_large_file_is_only_taken_when_the_small_one_is_too_small() {
        let images = |web: &str, heavy: &str| json!({"web": {"url": "web", "width": web, "height": "10"}, "print": {"url": "print", "filesize": heavy}});
        assert_eq!(museum_file(&images("1200", "900000")), Some("web"));
        assert_eq!(museum_file(&images("700", "900000")), Some("print"));
        assert_eq!(museum_file(&images("700", "15000000")), Some("web"), "too heavy");
        assert_eq!(museum_file(&json!({"web": {"url": "web"}})), Some("web"));
    }

    #[test]
    fn a_font_comes_with_its_credit_and_half_of_one_never_does() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let e = engine();
            let ask = json!({"overlay": "Mine", "font": "Rubik Wet Paint"});
            let font = [&[0u8, 1, 0, 0][..], b"glyphs"].concat();
            let (file, _) = site(vec![None, Some((200, font.clone())), Some((200, font))]).await;
            let css = format!("@font-face {{ src: url({file}a.ttf) format('truetype'); }}").into_bytes();
            let (sheet, _) = site(vec![
                Some((200, css.clone())),
                Some((200, css.clone())),
                Some((200, css)),
                Some((400, vec![])),
            ])
            .await;
            assert!(request_from(
                &e,
                &ask,
                &Sites {
                    fonts: &sheet,
                    font_files: &file,
                    ..NONE
                }
            )
            .await
            .is_err());
            assert_eq!(
                groups::meta(&e.config(), "Mine").files.len(),
                1,
                "nothing is left of one that broke"
            );
            for _ in 0..2 {
                let added = request_from(
                    &e,
                    &ask,
                    &Sites {
                        fonts: &sheet,
                        font_files: &file,
                        ..NONE
                    },
                )
                .await
                .unwrap();
                assert_eq!(added["file"], "fonts/rubik-wet-paint.ttf");
            }
            let credits = String::from_utf8(groups::read_file(&e.config(), "Mine", CREDITS).unwrap()).unwrap();
            assert_eq!(credits.lines().count(), 1, "{credits}");
            assert_eq!(groups::meta(&e.config(), "Mine").files.len(), 3);
            assert!(request_from(
                &e,
                &json!({"overlay": "Mine", "font": "Nope"}),
                &Sites {
                    fonts: &sheet,
                    font_files: &file,
                    ..NONE
                }
            )
            .await
            .unwrap_err()
            .contains("nothing by that name"));
            // One that comes with Streamerz, or a name that is no name, asks nobody.
            assert_eq!(
                request_from(&e, &json!({"overlay": "Mine", "font": "bungee"}), &NONE)
                    .await
                    .unwrap()["font"],
                "Bungee"
            );
            assert!(request_from(&e, &json!({"overlay": "Mine", "font": "a&b=c"}), &NONE)
                .await
                .is_err());
        });
    }

    #[test]
    fn only_free_pictures_are_added() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let e = engine();
            let (at, _) = site(vec![Some((
                200,
                item("a1", "by-nc", "https://example.com/a.jpg")
                    .to_string()
                    .into_bytes(),
            ))])
            .await;
            let error = request_from(&e, &json!({"overlay": "Mine", "picture": "a1"}), &only(&at))
                .await
                .unwrap_err();
            assert!(error.contains("public domain"), "{error}");
            assert!(
                request_from(&e, &json!({"overlay": "Mine", "picture": "../x"}), &only(&at))
                    .await
                    .is_err()
            );
            assert!(
                request_from(&e, &json!({"overlay": "Other", "picture": "a1"}), &only(&at))
                    .await
                    .is_err()
            );
        });
    }
}
