//! Just enough of pictures for reading their colours: a PNG, JPEG or WebP's size from its header, and a
//! PNG read one row at a time (so a large one never sits in memory whole) or written.

use std::io::{Read, Write};

/// The kinds of picture the colour extractor takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Webp,
    Bmp,
}

impl Format {
    pub fn mime(self) -> &'static str {
        match self {
            Format::Png => "image/png",
            Format::Jpeg => "image/jpeg",
            Format::Webp => "image/webp",
            Format::Bmp => "image/bmp",
        }
    }
}

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The picture's kind and size, from its header alone: `None` when it isn't a PNG, JPEG, WebP or BMP.
pub fn size(bytes: &[u8]) -> Option<(Format, u32, u32)> {
    let be = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if bytes.starts_with(SIGNATURE) {
        return (bytes.get(12..16)? == b"IHDR").then_some((Format::Png, be(16)?, be(20)?));
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        return jpeg_size(bytes).map(|(w, h)| (Format::Jpeg, w, h));
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12)? == b"WEBP" {
        return webp_size(bytes).map(|(w, h)| (Format::Webp, w, h));
    }
    if bytes.starts_with(b"BM") {
        return bmp_size(bytes).map(|(w, h)| (Format::Bmp, w, h));
    }
    None
}

fn bmp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 26 {
        return None;
    }
    let header_size = u32::from_le_bytes(bytes.get(14..18)?.try_into().ok()?);
    if header_size < 12 {
        return None;
    }
    if header_size == 12 {
        let w = u16::from_le_bytes(bytes.get(18..20)?.try_into().ok()?) as u32;
        let h = u16::from_le_bytes(bytes.get(20..22)?.try_into().ok()?) as u32;
        return (w > 0 && h > 0).then_some((w, h));
    }
    let w = i32::from_le_bytes(bytes.get(18..22)?.try_into().ok()?);
    let h = i32::from_le_bytes(bytes.get(22..26)?.try_into().ok()?);
    if w <= 0 || h == 0 || h == i32::MIN {
        return None;
    }
    Some((w as u32, h.unsigned_abs()))
}

/// Reads an uncompressed 24-bit, 32-bit, or 8-bit paletted BMP, giving `pixel` every pixel's place
/// and RGBA. Refused when it has more than `max_pixels`, before pixel decoding.
pub fn read_bmp(bytes: &[u8], max_pixels: u64, mut pixel: impl FnMut(u32, u32, [u8; 4])) -> Result<(), &'static str> {
    const BROKEN: &str = "broken BMP";
    let Some((Format::Bmp, width, height)) = size(bytes) else {
        return Err("not a BMP");
    };
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > max_pixels {
        return Err("picture too large");
    }
    if bytes.len() < 54 {
        return Err(BROKEN);
    }
    let offset = u32::from_le_bytes(bytes[10..14].try_into().map_err(|_| BROKEN)?) as usize;
    let dib_size = u32::from_le_bytes(bytes[14..18].try_into().map_err(|_| BROKEN)?) as usize;
    let raw_h = i32::from_le_bytes(bytes[22..26].try_into().map_err(|_| BROKEN)?);
    let top_down = raw_h < 0;
    let bpp = u16::from_le_bytes(bytes[28..30].try_into().map_err(|_| BROKEN)?);
    let compression = u32::from_le_bytes(bytes[30..34].try_into().map_err(|_| BROKEN)?);
    if compression != 0 || !matches!(bpp, 8 | 24 | 32) {
        return Err("unsupported BMP");
    }
    let palette: Vec<[u8; 4]> = if bpp == 8 {
        let pal_start = 14 + dib_size;
        let pal_bytes = bytes.get(pal_start..offset).ok_or(BROKEN)?;
        pal_bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| [c[2], c[1], c[0], 255])
            .collect()
    } else {
        Vec::new()
    };
    let row_bytes = ((width as usize * bpp as usize).div_ceil(8) + 3) & !3;
    let needed = offset
        .checked_add(row_bytes.checked_mul(height as usize).ok_or(BROKEN)?)
        .ok_or(BROKEN)?;
    if bytes.len() < needed {
        return Err(BROKEN);
    }
    for row in 0..height {
        let y = if top_down { row } else { height - 1 - row };
        let base = offset + row as usize * row_bytes;
        for x in 0..width {
            let rgba = match bpp {
                8 => {
                    let idx = bytes[base + x as usize] as usize;
                    *palette.get(idx).ok_or(BROKEN)?
                }
                24 => {
                    let p = base + x as usize * 3;
                    [bytes[p + 2], bytes[p + 1], bytes[p], 255]
                }
                32 => {
                    let p = base + x as usize * 4;
                    // Many 32-bit BMPs store 0 in the reserved alpha byte when opaque.
                    [bytes[p + 2], bytes[p + 1], bytes[p], bytes[p + 3]]
                }
                _ => return Err("unsupported BMP"),
            };
            pixel(x, y, rgba);
        }
    }
    Ok(())
}

/// The frame header (`SOFn`) of a JPEG carries its size.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            // Fill bytes, and markers with no length.
            0xff => at += 1,
            0x01 | 0xd0..=0xd8 => at += 2,
            0xd9 | 0xda => return None,
            _ => {
                let length = u16::from_be_bytes(bytes.get(at + 2..at + 4)?.try_into().ok()?) as usize;
                if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                    let height = u16::from_be_bytes(bytes.get(at + 5..at + 7)?.try_into().ok()?);
                    let width = u16::from_be_bytes(bytes.get(at + 7..at + 9)?.try_into().ok()?);
                    return Some((width.into(), height.into()));
                }
                at += 2 + length.max(2);
            }
        }
    }
}

fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let le24 = |at: usize| {
        let b = bytes.get(at..at + 3)?;
        Some(u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16)
    };
    match bytes.get(12..16)? {
        b"VP8X" => Some((le24(24)? + 1, le24(27)? + 1)),
        b"VP8L" => {
            let b = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
            Some(((b & 0x3fff) + 1, ((b >> 14) & 0x3fff) + 1))
        }
        b"VP8 " => {
            let at = |i: usize| Some(u32::from(u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?)) & 0x3fff);
            Some((at(26)?, at(28)?))
        }
        _ => None,
    }
}

/// The IDAT chunks' bytes as one stream.
struct Parts<'a> {
    parts: Vec<&'a [u8]>,
    at: usize,
}

impl Read for Parts<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while let Some(part) = self.parts.get_mut(self.at) {
            if part.is_empty() {
                self.at += 1;
                continue;
            }
            return part.read(buf);
        }
        Ok(0)
    }
}

/// Where an Adam7 pass starts and how far apart its pixels are: x, y, step x, step y.
const ADAM7: [(u32, u32, u32, u32); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

/// Reads a PNG, giving `pixel` every pixel's place and RGBA. Refused (with why, in English) when it has
/// more than `max_pixels`, before anything is decoded.
pub fn read_png(bytes: &[u8], max_pixels: u64, mut pixel: impl FnMut(u32, u32, [u8; 4])) -> Result<(), &'static str> {
    const BROKEN: &str = "broken PNG";
    let Some((Format::Png, width, height)) = size(bytes) else {
        return Err("not a PNG");
    };
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > max_pixels {
        return Err("picture too large");
    }
    let header = bytes.get(24..29).ok_or(BROKEN)?;
    let (depth, kind, interlace) = (header[0], header[1], header[4]);
    let channels: usize = match (kind, depth) {
        (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) => 1,
        (2, 8 | 16) => 3,
        (4, 8 | 16) => 2,
        (6, 8 | 16) => 4,
        _ => return Err(BROKEN),
    };
    if header[2] != 0 || header[3] != 0 || interlace > 1 {
        return Err(BROKEN);
    }

    let (mut palette, mut alphas, mut key) = (Vec::new(), Vec::new(), None);
    let mut parts = Vec::new();
    let mut at = SIGNATURE.len();
    while let Some(head) = bytes.get(at..at + 8) {
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let data = bytes.get(at + 8..at + 8 + length).ok_or(BROKEN)?;
        match &head[4..8] {
            b"PLTE" => palette = data.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect(),
            b"tRNS" if kind == 3 => alphas = data.to_vec(),
            // The colour that is transparent, as 16 bit samples.
            b"tRNS" => {
                let sample = |i: usize| data.get(i * 2..i * 2 + 2).map(|s| u16::from_be_bytes([s[0], s[1]]));
                key = match kind {
                    0 => sample(0).map(|g| [g, g, g]),
                    2 => sample(0).zip(sample(1)).zip(sample(2)).map(|((r, g), b)| [r, g, b]),
                    _ => None,
                };
            }
            b"IDAT" => parts.push(data),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + length;
    }
    if parts.is_empty() || (kind == 3 && palette.is_empty()) {
        return Err(BROKEN);
    }

    let mut stream = flate2::read::ZlibDecoder::new(Parts { parts, at: 0 });
    let bits = channels * depth as usize;
    let step = bits.div_ceil(8);
    let max = (1u32 << depth) - 1;
    let passes: &[(u32, u32, u32, u32)] = if interlace == 1 { &ADAM7 } else { &[(0, 0, 1, 1)] };
    for &(x0, y0, dx, dy) in passes {
        let columns = width.saturating_sub(x0).div_ceil(dx);
        let rows = height.saturating_sub(y0).div_ceil(dy);
        if columns == 0 || rows == 0 {
            continue;
        }
        let stride = (columns as usize * bits).div_ceil(8);
        let (mut above, mut row) = (vec![0u8; stride], vec![0u8; stride]);
        for line in 0..rows {
            let mut filter = [0u8];
            stream.read_exact(&mut filter).map_err(|_| BROKEN)?;
            stream.read_exact(&mut row).map_err(|_| BROKEN)?;
            unfilter(filter[0], &mut row, &above, step).ok_or(BROKEN)?;
            let y = y0 + line * dy;
            for column in 0..columns {
                // One sample as it is stored (up to 16 bits).
                let sample = |channel: usize| -> u16 {
                    let n = column as usize * channels + channel;
                    match depth {
                        8 => row[n].into(),
                        16 => u16::from_be_bytes([row[n * 2], row[n * 2 + 1]]),
                        _ => {
                            let bit = n * depth as usize;
                            u16::from(row[bit / 8] >> (8 - depth as usize - bit % 8)) & max as u16
                        }
                    }
                };
                let byte = |value: u16| -> u8 {
                    match depth {
                        8 => value as u8,
                        16 => (value >> 8) as u8,
                        _ => (u32::from(value) * 255 / max) as u8,
                    }
                };
                let rgba = match kind {
                    3 => {
                        let index = sample(0) as usize;
                        let [r, g, b] = *palette.get(index).ok_or(BROKEN)?;
                        [r, g, b, alphas.get(index).copied().unwrap_or(255)]
                    }
                    0 => {
                        let v = sample(0);
                        let a = if key == Some([v, v, v]) { 0 } else { 255 };
                        [byte(v), byte(v), byte(v), a]
                    }
                    2 => {
                        let v = [sample(0), sample(1), sample(2)];
                        let a = if key == Some(v) { 0 } else { 255 };
                        [byte(v[0]), byte(v[1]), byte(v[2]), a]
                    }
                    4 => {
                        let v = byte(sample(0));
                        [v, v, v, byte(sample(1))]
                    }
                    _ => [byte(sample(0)), byte(sample(1)), byte(sample(2)), byte(sample(3))],
                };
                pixel(x0 + column * dx, y, rgba);
            }
            std::mem::swap(&mut above, &mut row);
        }
    }
    Ok(())
}

/// Undoes a PNG row filter in place. `step` is the bytes of one pixel (at least one).
fn unfilter(filter: u8, row: &mut [u8], above: &[u8], step: usize) -> Option<()> {
    if filter > 4 {
        return None;
    }
    for i in 0..row.len() {
        let left = if i >= step { row[i - step] } else { 0 };
        let up = above[i];
        let up_left = if i >= step { above[i - step] } else { 0 };
        let add = match filter {
            0 => 0,
            1 => left,
            2 => up,
            3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
            _ => {
                let p = i16::from(left) + i16::from(up) - i16::from(up_left);
                let (a, b, c) = (
                    (p - i16::from(left)).abs(),
                    (p - i16::from(up)).abs(),
                    (p - i16::from(up_left)).abs(),
                );
                if a <= b && a <= c {
                    left
                } else if b <= c {
                    up
                } else {
                    up_left
                }
            }
        };
        row[i] = row[i].wrapping_add(add);
    }
    Some(())
}

/// A PNG of `rgba` (4 bytes a pixel, row after row).
pub fn write_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut data = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    for row in rgba.chunks_exact(width as usize * 4).take(height as usize) {
        // Writing into memory can't fail.
        let _ = data.write_all(&[0]);
        let _ = data.write_all(row);
    }
    let data = data.finish().unwrap_or_default();
    let mut header = Vec::with_capacity(13);
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    let mut png = SIGNATURE.to_vec();
    for (name, body) in [(b"IHDR", &header[..]), (b"IDAT", &data[..]), (b"IEND", &[][..])] {
        png.extend((body.len() as u32).to_be_bytes());
        png.extend(name);
        png.extend(body);
        let mut crc = flate2::Crc::new();
        crc.update(name);
        crc.update(body);
        png.extend(crc.sum().to_be_bytes());
    }
    png
}

/// Scales an RGBA image down to fit inside `max_side` on its longer edge using box averaging.
pub fn downscale_rgba(width: u32, height: u32, rgba: &[u8], max_side: u32) -> (u32, u32, Vec<u8>) {
    if width == 0 || height == 0 || max_side == 0 {
        return (0, 0, Vec::new());
    }
    let longest = width.max(height);
    if longest <= max_side {
        return (width, height, rgba.to_vec());
    }
    let (dw, dh) = if width >= height {
        (
            max_side,
            ((u64::from(height) * u64::from(max_side) + u64::from(width) / 2) / u64::from(width)).max(1) as u32,
        )
    } else {
        (
            ((u64::from(width) * u64::from(max_side) + u64::from(height) / 2) / u64::from(height)).max(1) as u32,
            max_side,
        )
    };
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    for dy in 0..dh {
        let y0 = (u64::from(dy) * u64::from(height) / u64::from(dh)) as u32;
        let y1 = ((u64::from(dy + 1) * u64::from(height)).div_ceil(u64::from(dh))).min(u64::from(height)) as u32;
        for dx in 0..dw {
            let x0 = (u64::from(dx) * u64::from(width) / u64::from(dw)) as u32;
            let x1 = ((u64::from(dx + 1) * u64::from(width)).div_ceil(u64::from(dw))).min(u64::from(width)) as u32;
            let (mut r, mut g, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for sy in y0..y1.max(y0 + 1).min(height) {
                for sx in x0..x1.max(x0 + 1).min(width) {
                    let i = ((sy * width + sx) * 4) as usize;
                    if let Some(px) = rgba.get(i..i + 4) {
                        r += u64::from(px[0]);
                        g += u64::from(px[1]);
                        b += u64::from(px[2]);
                        a += u64::from(px[3]);
                        n += 1;
                    }
                }
            }
            if let Some(n) = std::num::NonZeroU64::new(n) {
                let o = ((dy * dw + dx) * 4) as usize;
                out[o] = (r / n) as u8;
                out[o + 1] = (g / n) as u8;
                out[o + 2] = (b / n) as u8;
                out[o + 3] = (a / n) as u8;
            }
        }
    }
    (dw, dh, out)
}

/// A PNG's size and all its pixels (RGBA).
pub fn decode_png(bytes: &[u8], max_pixels: u64) -> Result<(u32, u32, Vec<u8>), &'static str> {
    let Some((Format::Png, width, height)) = size(bytes) else {
        return Err("not a PNG");
    };
    if u64::from(width) * u64::from(height) > max_pixels {
        return Err("picture too large");
    }
    let mut out = vec![0; width as usize * height as usize * 4];
    let pixels = out.as_chunks_mut::<4>().0;
    read_png(bytes, max_pixels, |x, y, rgba| {
        pixels[y as usize * width as usize + x as usize] = rgba
    })?;
    Ok((width, height, out))
}

/// Decodes a PNG or BMP straight into a downscaled RGBA buffer (at most `max_side` on its longer
/// edge), never allocating the full-resolution image for large files.
pub fn decode_scaled(
    bytes: &[u8],
    max_pixels: u64,
    max_side: u32,
) -> Result<(Format, u32, u32, Vec<u8>), &'static str> {
    let Some((format, width, height)) = size(bytes) else {
        return Err("unsupported picture format");
    };
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > max_pixels {
        return Err("picture too large");
    }
    let max_side = max_side.max(1);
    let longest = width.max(height);
    let (dw, dh) = if longest <= max_side {
        (width, height)
    } else if width >= height {
        (
            max_side,
            ((u64::from(height) * u64::from(max_side) + u64::from(width) / 2) / u64::from(width)).max(1) as u32,
        )
    } else {
        (
            ((u64::from(width) * u64::from(max_side) + u64::from(height) / 2) / u64::from(height)).max(1) as u32,
            max_side,
        )
    };
    let mut accum = vec![[0u64; 5]; (dw * dh) as usize];
    let mut all_alpha_zero = true;
    let mut record = |x: u32, y: u32, rgba: [u8; 4]| {
        if rgba[3] != 0 {
            all_alpha_zero = false;
        }
        let dx = ((u64::from(x) * u64::from(dw)) / u64::from(width)).min(u64::from(dw - 1)) as usize;
        let dy = ((u64::from(y) * u64::from(dh)) / u64::from(height)).min(u64::from(dh - 1)) as usize;
        let cell = &mut accum[dy * dw as usize + dx];
        cell[0] += u64::from(rgba[0]);
        cell[1] += u64::from(rgba[1]);
        cell[2] += u64::from(rgba[2]);
        cell[3] += u64::from(rgba[3]);
        cell[4] += 1;
    };
    match format {
        Format::Png => read_png(bytes, max_pixels, &mut record)?,
        Format::Bmp => read_bmp(bytes, max_pixels, &mut record)?,
        Format::Jpeg | Format::Webp => return Err("needs browser decode"),
    }
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    for (i, cell) in accum.iter().enumerate() {
        if let Some(count) = std::num::NonZeroU64::new(cell[4]) {
            let o = i * 4;
            out[o] = (cell[0] / count) as u8;
            out[o + 1] = (cell[1] / count) as u8;
            out[o + 2] = (cell[2] / count) as u8;
            out[o + 3] = if format == Format::Bmp && all_alpha_zero {
                255
            } else {
                (cell[3] / count) as u8
            };
        }
    }
    Ok((format, dw, dh, out))
}

/// Packs equally sized RGBA tiles into a single contact-sheet RGBA buffer with `gap` pixels between
/// tiles and `bg` fill.
pub fn contact_sheet(tiles: &[(u32, u32, Vec<u8>)], cols: u32, gap: u32, bg: [u8; 4]) -> (u32, u32, Vec<u8>) {
    if tiles.is_empty() {
        return (0, 0, Vec::new());
    }
    let cols = cols.max(1).min(tiles.len() as u32);
    let rows = (tiles.len() as u32).div_ceil(cols);
    let tile_w = tiles.iter().map(|t| t.0).max().unwrap_or(1).max(1);
    let tile_h = tiles.iter().map(|t| t.1).max().unwrap_or(1).max(1);
    let width = cols * tile_w + gap * (cols + 1);
    let height = rows * tile_h + gap * (rows + 1);
    let mut out = vec![0u8; (width * height * 4) as usize];
    for px in out.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&bg);
    }
    for (idx, (tw, th, rgba)) in tiles.iter().enumerate() {
        let col = idx as u32 % cols;
        let row = idx as u32 / cols;
        let ox = gap + col * (tile_w + gap);
        let oy = gap + row * (tile_h + gap);
        for y in 0..(*th).min(tile_h) {
            for x in 0..(*tw).min(tile_w) {
                let src = ((y * *tw + x) * 4) as usize;
                let dst = (((oy + y) * width + (ox + x)) * 4) as usize;
                if let Some(s) = rgba.get(src..src + 4) {
                    // Alpha composite onto sheet background.
                    let a = u32::from(s[3]);
                    let inv = 255 - a;
                    out[dst] = ((u32::from(s[0]) * a + u32::from(bg[0]) * inv) / 255) as u8;
                    out[dst + 1] = ((u32::from(s[1]) * a + u32::from(bg[1]) * inv) / 255) as u8;
                    out[dst + 2] = ((u32::from(s[2]) * a + u32::from(bg[2]) * inv) / 255) as u8;
                    out[dst + 3] = 255;
                }
            }
        }
    }
    (width, height, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(png: &[u8]) -> Vec<[u8; 4]> {
        let (_, width, height) = size(png).unwrap();
        let mut all = vec![[0u8; 4]; (width * height) as usize];
        read_png(png, 1 << 20, |x, y, p| all[(y * width + x) as usize] = p).unwrap();
        all
    }

    /// A PNG built by hand: any colour type and depth, rows already filtered.
    fn png(
        width: u32,
        height: u32,
        depth: u8,
        kind: u8,
        interlace: u8,
        extra: &[(&[u8; 4], &[u8])],
        raw: &[u8],
    ) -> Vec<u8> {
        let mut data = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        data.write_all(raw).unwrap();
        let data = data.finish().unwrap();
        let mut header = Vec::new();
        header.extend(width.to_be_bytes());
        header.extend(height.to_be_bytes());
        header.extend([depth, kind, 0, 0, interlace]);
        let mut out = SIGNATURE.to_vec();
        let mut chunk = |name: &[u8; 4], body: &[u8]| {
            out.extend((body.len() as u32).to_be_bytes());
            out.extend(name);
            out.extend(body);
            out.extend([0; 4]);
        };
        chunk(b"IHDR", &header);
        for (name, body) in extra {
            chunk(name, body);
        }
        // Split, as large files are.
        let (first, rest) = data.split_at(data.len() / 2);
        chunk(b"IDAT", first);
        chunk(b"IDAT", rest);
        chunk(b"IEND", &[]);
        out
    }

    #[test]
    fn what_it_writes_it_reads_back() {
        let rgba: Vec<u8> = (0..6 * 4).map(|i| i * 9).collect();
        let out = write_png(3, 2, &rgba);
        assert_eq!(size(&out), Some((Format::Png, 3, 2)));
        assert_eq!(pixels(&out).concat(), rgba);
    }

    #[test]
    fn every_filter_and_colour_type_is_read() {
        // Gray, 8 bits, each row with another filter; the values come out as 10 20 30 on every row.
        let raw = [
            0, 10, 20, 30, // none
            1, 10, 10, 10, // sub
            2, 0, 0, 0, // up
            3, 5, 5, 5, // average
            4, 0, 0, 0, // paeth
        ];
        let out = pixels(&png(3, 5, 8, 0, 0, &[], &raw));
        for row in out.chunks(3) {
            assert_eq!(row, [[10, 10, 10, 255], [20, 20, 20, 255], [30, 30, 30, 255]]);
        }
        // A 2 bit palette with a transparent entry.
        let out = pixels(&png(
            4,
            1,
            2,
            3,
            0,
            &[(b"PLTE", &[255, 0, 0, 0, 255, 0, 0, 0, 255]), (b"tRNS", &[255, 0])],
            &[0, 0b00_01_10_00],
        ));
        assert_eq!(
            out,
            [[255, 0, 0, 255], [0, 255, 0, 0], [0, 0, 255, 255], [255, 0, 0, 255]]
        );
        // RGB at 16 bits with a transparent colour.
        let out = pixels(&png(
            2,
            1,
            16,
            2,
            0,
            &[(b"tRNS", &[0x80, 0, 0, 0, 0, 0])],
            &[0, 0x80, 0, 0, 0, 0, 0, 0x12, 0x34, 0xff, 0xff, 0, 0],
        ));
        assert_eq!(out, [[128, 0, 0, 0], [0x12, 255, 0, 255]]);
        // Gray with alpha.
        assert_eq!(pixels(&png(1, 1, 8, 4, 0, &[], &[0, 7, 9])), [[7, 7, 7, 9]]);
    }

    #[test]
    fn an_interlaced_png_lands_in_its_places() {
        // 2x2 gray: pass 1 holds (0,0), pass 6 holds (1,0), pass 7 holds the second row.
        let out = pixels(&png(2, 2, 8, 0, 1, &[], &[0, 1, 0, 2, 0, 3, 4]));
        assert_eq!(out.iter().map(|p| p[0]).collect::<Vec<_>>(), [1, 2, 3, 4]);
    }

    #[test]
    fn too_large_or_broken_pictures_are_refused() {
        let out = write_png(2, 2, &[0; 16]);
        assert_eq!(read_png(&out, 3, |_, _, _| {}), Err("picture too large"));
        assert!(read_png(&out[..40], 100, |_, _, _| {}).is_err());
        assert_eq!(read_png(b"GIF89a", 100, |_, _, _| {}), Err("not a PNG"));
        assert_eq!(size(b"GIF89a"), None);
    }

    #[test]
    fn jpeg_and_webp_sizes_come_from_their_headers() {
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 11, 8, 0, 90, 1, 64, 3, 0, 0,
        ];
        assert_eq!(size(&jpeg), Some((Format::Jpeg, 320, 90)));
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        webp.extend([0x3f, 1, 0, 89, 0, 0]);
        assert_eq!(size(&webp), Some((Format::Webp, 320, 90)));
    }

    #[test]
    fn bmp_is_sized_and_decoded_and_contact_sheets_pack_tiles() {
        // Minimal 2x1 24-bit bottom-up BMP: red then blue, padded to 4-byte stride (8 bytes).
        let mut bmp = vec![0u8; 54 + 8];
        bmp[0..2].copy_from_slice(b"BM");
        let bmp_len = bmp.len() as u32;
        bmp[2..6].copy_from_slice(&bmp_len.to_le_bytes());
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&2i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&1i32.to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        bmp[54..60].copy_from_slice(&[0, 0, 255, 255, 0, 0]);
        assert_eq!(size(&bmp), Some((Format::Bmp, 2, 1)));
        let (fmt, w, h, rgba) = decode_scaled(&bmp, 100, 128).unwrap();
        assert_eq!((fmt, w, h), (Format::Bmp, 2, 1));
        assert_eq!(rgba, vec![255, 0, 0, 255, 0, 0, 255, 255]);

        let tile_a = (2, 2, [255u8, 0, 0, 255].repeat(4));
        let tile_b = (2, 2, [0u8, 255, 0, 255].repeat(4));
        let (sw, sh, sheet) = contact_sheet(&[tile_a, tile_b], 2, 1, [20, 20, 20, 255]);
        assert_eq!((sw, sh), (7, 4));
        assert_eq!(sheet.len(), (sw * sh * 4) as usize);
    }
}
