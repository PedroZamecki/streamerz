//! Pictures and files on a message: picked, pasted or dropped, their small pictures, and the smaller copy
//! the agent is shown of a large one.
use super::*;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Past these a picture gets a smaller copy: providers take no more than this, and shrink it anyway.
const LARGE_BYTES: usize = 3_500_000;
const LARGE_SIDE: u32 = 2_000;
const SMALLER_SIDE: u32 = 1_568;
/// The side of the small picture on a chip or a message.
const THUMB: u32 = 240;

/// Small pictures by the path of their file. None while it is read, or when it can't be.
pub(super) type Pictures = HashMap<String, Option<Arc<RenderImage>>>;

struct Look {
    thumb: RenderImage,
    /// A smaller copy, as JPEG.
    smaller: Option<Vec<u8>>,
}

fn open(bytes: &[u8]) -> Option<image::DynamicImage> {
    use image::ImageDecoder;
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    // A phone writes which way up the photo is.
    let orientation = decoder.orientation().ok();
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        picture.apply_orientation(orientation);
    }
    Some(picture)
}

fn look(path: &Path) -> Option<Look> {
    let bytes = std::fs::read(path).ok()?;
    let picture = open(&bytes)?;
    let large = bytes.len() > LARGE_BYTES || picture.width().max(picture.height()) > LARGE_SIDE;
    let smaller = large.then(|| smaller(&picture)).flatten();
    let mut thumb = picture.thumbnail(THUMB, THUMB).into_rgba8();
    for pixel in thumb.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Look {
        thumb: RenderImage::new(vec![image::Frame::new(thumb)]),
        smaller,
    })
}

/// A copy that fits, on white where the picture lets through.
fn smaller(picture: &image::DynamicImage) -> Option<Vec<u8>> {
    let small = picture
        .resize(SMALLER_SIDE, SMALLER_SIDE, image::imageops::FilterType::Triangle)
        .into_rgba8();
    let flat = image::RgbImage::from_fn(small.width(), small.height(), |x, y| {
        let [r, g, b, a] = small.get_pixel(x, y).0;
        let on = |c: u8| ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8;
        image::Rgb([on(r), on(g), on(b)])
    });
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
    flat.write_with_encoder(encoder).ok()?;
    Some(out)
}

fn base64_of(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// What a file looks like without a picture of it.
fn icon_of(file: &Value) -> &'static str {
    match field(file, "kind") {
        "image" => "image",
        "text" => "file-text",
        "media" => "volume-2",
        _ => "file",
    }
}

fn size_text(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{} KB", bytes / 1024),
        _ => format!(
            "{} MB",
            streamerz_common::fmt::shown_decimal(bytes as f64 / 1_048_576., 1)
        ),
    }
}

impl AiDrawer {
    pub(super) fn attach(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        for path in paths {
            self.attaching += 1;
            self.act("attach", json!({"path": path}));
        }
        cx.notify();
    }

    /// Takes the files or the picture of a paste. False leaves it to the text box.
    pub(super) fn paste(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        let entries = item.entries();
        let paths: Vec<PathBuf> = entries
            .iter()
            .filter_map(|entry| match entry {
                ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
                _ => None,
            })
            .flatten()
            .collect();
        if !paths.is_empty() {
            self.attach(&paths, cx);
            return true;
        }
        // A copied table comes as text and as a picture of it: the text is meant.
        if item.text().is_some_and(|text| !text.trim().is_empty()) {
            return false;
        }
        let picture = entries.iter().find_map(|entry| match entry {
            ClipboardEntry::Image(picture) => Some(picture.clone()),
            _ => None,
        });
        let Some(picture) = picture else { return false };
        self.attaching += 1;
        let made = cx.background_executor().spawn(async move {
            let known = match picture.format {
                ImageFormat::Png => Some("png"),
                ImageFormat::Jpeg => Some("jpg"),
                ImageFormat::Webp => Some("webp"),
                ImageFormat::Gif => Some("gif"),
                ImageFormat::Svg => Some("svg"),
                _ => None,
            };
            if let Some(kind) = known {
                return Some((kind, base64_of(&picture.bytes)));
            }
            let mut png = Vec::new();
            open(&picture.bytes)?
                .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
                .ok()?;
            Some(("png", base64_of(&png)))
        });
        cx.spawn(async move |drawer, cx| {
            let made = made.await;
            let _ = drawer.update(cx, |drawer, cx| {
                match made {
                    Some((kind, base64)) => drawer.act(
                        "attach",
                        json!({"name": format!("{}.{kind}", tr("ai.files.pasted")), "base64": base64}),
                    ),
                    None => drawer.attaching -= 1,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
        true
    }

    pub(super) fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |drawer, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = drawer.update_in(cx, |drawer, window, cx| {
                    drawer.attach(&paths, cx);
                    drawer.focus(window, cx);
                });
            }
        })
        .detach();
    }

    /// The core has it: on the message, once a picture was looked at.
    pub(super) fn attached(&mut self, file: &Value, window: &mut Window, cx: &mut Context<Self>) {
        self.files.push(file.clone());
        if file["kind"] == "image" {
            self.look_at(file, true, window, cx);
        } else {
            self.attaching = self.attaching.saturating_sub(1);
        }
        self.keep(cx);
        cx.notify();
    }

    /// Reads a picture for its small one. `new`: it was attached just now, so the agent may need a copy.
    fn look_at(&mut self, file: &Value, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let path = field(file, "path").to_owned();
        self.pictures.insert(path.clone(), None);
        let from = PathBuf::from(&path);
        let seen = cx.background_executor().spawn(async move { look(&from) });
        cx.spawn_in(window, async move |drawer, cx| {
            let seen = seen.await;
            let _ = drawer.update(cx, |drawer, cx| {
                if new {
                    drawer.attaching = drawer.attaching.saturating_sub(1);
                }
                if let Some(look) = seen {
                    if let Some(copy) = look.smaller.filter(|_| new) {
                        drawer.act("attach_view", json!({"path": path, "base64": base64_of(&copy)}));
                    }
                    drawer.pictures.insert(path, Some(Arc::new(look.thumb)));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads the pictures on screen that weren't read yet, and lets go of the others.
    pub(super) fn look_at_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sent = items(&self.model, "timeline")
            .iter()
            .flat_map(|entry| items(entry, "files"));
        let waiting = items(&self.model["queue"], "items")
            .iter()
            .flat_map(|one| items(one, "files"));
        let shown: Vec<Value> = sent
            .chain(waiting)
            .chain(&self.files)
            .filter(|file| file["kind"] == "image")
            .cloned()
            .collect();
        let gone: Vec<String> = self
            .pictures
            .keys()
            .filter(|path| !shown.iter().any(|file| file["path"] == path.as_str()))
            .cloned()
            .collect();
        for path in gone {
            if let Some(Some(picture)) = self.pictures.remove(&path) {
                cx.drop_image(picture, Some(window));
            }
        }
        for file in shown {
            if !self.pictures.contains_key(field(&file, "path")) {
                self.look_at(&file, false, window, cx);
            }
        }
    }

    fn picture(&self, file: &Value) -> Option<Arc<RenderImage>> {
        self.pictures.get(field(file, "path"))?.clone()
    }

    /// One file as a chip: its picture or icon, its name, and a way to take it off when `remove` is there.
    fn chip(&self, id: (&'static str, usize), file: &Value, remove: Option<Button>, cx: &App) -> Stateful<Div> {
        let name = field(file, "name").to_owned();
        let about = format!("{name}\n{}", size_text(file["size"].as_u64().unwrap_or(0)));
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(SPACE_XS))
            .h(px(32.))
            .max_w(px(200.))
            .min_w_0()
            .pl(px(3.))
            .pr(px(if remove.is_some() { 2. } else { SPACE_SM }))
            .rounded(px(8.))
            .bg(crate::theme::badge_bg(cx))
            .text_size(px(FONT_CAPTION))
            .tooltip(tip::tip(about, true))
            .child(match self.picture(file) {
                Some(picture) => img(picture)
                    .size(px(26.))
                    .rounded(px(6.))
                    .object_fit(ObjectFit::Cover)
                    .flex_shrink_0()
                    .into_any_element(),
                None => div()
                    .flex_shrink_0()
                    .size(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(icon_of(file)).text_color(crate::theme::icon_tone(cx)))
                    .into_any_element(),
            })
            .child(div().min_w_0().truncate().child(name))
            .children(remove)
    }

    /// The files in the message box.
    pub(super) fn attached_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.files.is_empty() && self.attaching == 0 {
            return None;
        }
        let chips: Vec<_> =
            self.files
                .iter()
                .enumerate()
                .map(|(index, file)| {
                    let label = trf("ai.files.remove", &[("name", field(file, "name"))]);
                    let remove = Button::new(("ai-file-remove", index))
                        .ghost()
                        .xsmall()
                        .icon(icon("x").size(px(12.)))
                        .tooltip(label.clone())
                        .accessibility_label(label.clone())
                        .on_click(cx.listener(move |drawer, _, window, cx| drawer.detach_file(index, window, cx)));
                    let view = cx.entity().downgrade();
                    self.chip(("ai-file", index), file, Some(remove), cx)
                        .context_menu(move |menu, _, _| {
                            let view = view.clone();
                            menu.item(PopupMenuItem::new(label.clone()).icon(icon("x")).on_click(
                                move |_, window, cx| {
                                    let _ = view.update(cx, |drawer, cx| drawer.detach_file(index, window, cx));
                                },
                            ))
                        })
                })
                .collect();
        let blind = self.files.iter().any(|file| file["kind"] == "image") && self.active_agent()["transport"] == "acp";
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_XS))
                .children(chips)
                .when(self.attaching > 0, |row| {
                    row.child(notice::note(tr("ai.files.reading"), cx).px(px(SPACE_XS)))
                })
                .when(blind, |row| {
                    row.child(notice::note(tr("ai.files.blind"), cx).px(px(SPACE_XS)))
                }),
        )
    }

    fn detach_file(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.files.len() {
            self.files.remove(index);
            self.look_at_files(window, cx);
            self.keep(cx);
            cx.notify();
        }
    }

    /// The files of a message that was sent: its pictures large enough to know them, the others as chips. A
    /// click opens the file.
    pub(super) fn sent_files(&self, index: usize, files: &[Value], cx: &App) -> Option<Div> {
        if files.is_empty() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(px(SPACE_XS))
                .children(files.iter().enumerate().map(|(n, file)| {
                    let id = ("ai-sent-file", index * 16 + n);
                    let path = PathBuf::from(field(file, "path"));
                    let shown = match self.picture(file) {
                        Some(picture) => {
                            let size = picture.size(0);
                            let (w, h) = (f32::from(size.width.0 as u16), f32::from(size.height.0 as u16).max(1.));
                            let scale = (180. / w.max(1.)).min(120. / h).min(1.);
                            div()
                                .id(id)
                                .rounded(px(10.))
                                .overflow_hidden()
                                .border_1()
                                .border_color(crate::theme::row_border(cx))
                                .tooltip(tip::tip(field(file, "name").to_owned(), true))
                                .child(img(picture).w(px(w * scale)).h(px(h * scale)).rounded(px(9.)))
                        }
                        None => self.chip(id, file, None, cx),
                    };
                    shown
                        .cursor_pointer()
                        .on_click(move |_, _, cx| cx.open_with_system(&path))
                        .into_any_element()
                })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{look, open, size_text, smaller, SMALLER_SIDE};

    #[test]
    fn a_large_picture_gets_a_smaller_copy_and_a_small_one_goes_as_it_is() {
        let path = std::env::temp_dir().join(format!("streamerz-look-{}.png", std::process::id()));
        for (side, copied) in [(64u32, false), (2_400, true)] {
            image::RgbaImage::from_pixel(side, side / 2, image::Rgba([0, 0, 0, 0]))
                .save(&path)
                .unwrap();
            let look = look(&path).unwrap();
            assert_eq!(look.smaller.is_some(), copied);
            assert!(look.thumb.size(0).width.0 <= 240);
        }
        let clear = image::DynamicImage::ImageRgba8(image::RgbaImage::new(2_400, 1_200));
        let copy = open(&smaller(&clear).unwrap()).unwrap().into_rgb8();
        assert_eq!((copy.width(), copy.height()), (SMALLER_SIDE, SMALLER_SIDE / 2));
        assert!(
            copy.get_pixel(5, 5).0.iter().all(|c| *c > 250),
            "what lets through is white, not black"
        );
        std::fs::write(&path, "not a picture").unwrap();
        assert!(look(&path).is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sizes_read_as_a_person_says_them() {
        assert_eq!(
            [size_text(900), size_text(2_048), size_text(3_670_016)],
            ["900 B", "2 KB", "3.5 MB"]
        );
    }
}
