//! A small MP4 from H.264 pictures and Opus sound that are already encoded: only what a film that plays
//! again and again needs. Its index comes first, so a player starts without reading all of it.

use crate::webm::{Chunk, Clip, Sound};

/// Every length of the film is counted in this many parts of a second.
const SCALE: u32 = 48_000;
/// How long one piece of Opus is, in those parts: 20 ms.
const PIECE: u32 = 960;

fn atom(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend((body.len() as u32 + 8).to_be_bytes());
    out.extend(name);
    out.extend(body);
    out
}

/// One with a version and flags before the rest.
fn full(name: &[u8; 4], flags: u32, body: &[u8]) -> Vec<u8> {
    let mut whole = flags.to_be_bytes().to_vec();
    whole.extend(body);
    atom(name, &whole)
}

fn numbers(all: &[u32]) -> Vec<u8> {
    all.iter().flat_map(|n| n.to_be_bytes()).collect()
}

fn joined(parts: &[Vec<u8>]) -> Vec<u8> {
    parts.concat()
}

/// Not turned, not scaled.
const AS_IS: [u32; 9] = [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000];

struct Track<'a> {
    number: u32,
    chunks: &'a [Chunk],
    /// How long each chunk is, and the whole track.
    step: u32,
    length: u32,
    /// Where it starts being heard, in the track's own time.
    skip: u32,
    /// Width and height; none for sound.
    size: Option<(u32, u32)>,
    entry: Vec<u8>,
}

impl Track<'_> {
    fn bytes(&self) -> usize {
        self.chunks.iter().map(|c| c.data.len()).sum()
    }

    /// `at` is where its data starts in the file.
    fn write(&self, at: u32) -> Vec<u8> {
        let (w, h) = self.size.unwrap_or_default();
        let volume = if self.size.is_some() { 0 } else { 0x0100_0000 };
        let mut head = numbers(&[0, 0, self.number, 0, self.length, 0, 0, 0, volume]);
        head.extend(numbers(&AS_IS));
        head.extend(numbers(&[w << 16, h << 16]));
        let edit = numbers(&[1, self.length, self.skip, 0x1_0000]);
        let media = {
            let mut body = numbers(&[0, 0, SCALE, self.length + self.skip]);
            body.extend([0x55, 0xC4, 0, 0]);
            body
        };
        let (kind, header) = if self.size.is_some() {
            (b"vide", full(b"vmhd", 1, &[0; 8]))
        } else {
            (b"soun", full(b"smhd", 0, &[0; 4]))
        };
        let handler = [&[0; 4], &kind[..], &[0; 12], b"Streamerz\0"].concat();
        let here = full(b"dref", 0, &[numbers(&[1]), full(b"url ", 1, &[])].concat());
        let count = self.chunks.len() as u32;
        let mut table = vec![
            full(b"stsd", 0, &[numbers(&[1]), self.entry.clone()].concat()),
            full(b"stts", 0, &numbers(&[1, count, self.step])),
            full(b"stsc", 0, &numbers(&[1, 1, count, 1])),
            full(b"stsz", 0, &{
                let mut sizes = vec![0, count];
                sizes.extend(self.chunks.iter().map(|c| c.data.len() as u32));
                numbers(&sizes)
            }),
            full(b"stco", 0, &numbers(&[1, at])),
        ];
        if self.size.is_some() {
            let mut keys = vec![0];
            keys.extend((1..).zip(self.chunks).filter(|(_, c)| c.key).map(|(n, _)| n));
            keys[0] = keys.len() as u32 - 1;
            table.push(full(b"stss", 0, &numbers(&keys)));
        }
        let inside = joined(&[header, atom(b"dinf", &here), atom(b"stbl", &joined(&table))]);
        let media = joined(&[
            full(b"mdhd", 0, &media),
            full(b"hdlr", 0, &handler),
            atom(b"minf", &inside),
        ]);
        let track = joined(&[
            full(b"tkhd", 3, &head),
            atom(b"edts", &full(b"elst", 0, &edit)),
            atom(b"mdia", &media),
        ]);
        atom(b"trak", &track)
    }
}

/// What a player needs to know of the pictures. `setup` is the encoder's own (`avcC`).
fn picture_entry(width: u32, height: u32, setup: &[u8]) -> Vec<u8> {
    let mut body = vec![0, 0, 0, 0, 0, 0, 0, 1];
    body.extend([0; 16]);
    body.extend((width as u16).to_be_bytes());
    body.extend((height as u16).to_be_bytes());
    body.extend(numbers(&[0x48_0000, 0x48_0000, 0]));
    body.extend([0, 1]);
    body.extend([0; 32]);
    body.extend([0, 24, 0xFF, 0xFF]);
    body.extend(atom(b"avcC", setup));
    // HD colours, as the pictures were made.
    body.extend(atom(b"colr", b"nclx\0\x01\0\x01\0\x01\0"));
    atom(b"avc1", &body)
}

fn sound_entry(sound: &Sound) -> Vec<u8> {
    let head = &sound.head;
    let little = |at: usize, len: usize| {
        head.get(at..at + len)
            .map(|b| b.iter().rev().copied().collect::<Vec<u8>>())
    };
    let mut about = vec![0, sound.channels];
    about.extend(little(10, 2).unwrap_or(vec![0; 2]));
    about.extend(little(12, 4).unwrap_or_else(|| SCALE.to_be_bytes().to_vec()));
    about.extend([0, 0, 0]);
    let mut body = vec![0, 0, 0, 0, 0, 0, 0, 1];
    body.extend([0; 8]);
    body.extend([0, sound.channels, 0, 16, 0, 0, 0, 0]);
    body.extend((SCALE << 16).to_be_bytes());
    body.extend(atom(b"dOps", &about));
    atom(b"Opus", &body)
}

/// The film, `setup` being what the H.264 encoder said about itself.
pub fn write(clip: &Clip, setup: &[u8]) -> Vec<u8> {
    let step = SCALE / clip.fps.max(1);
    let length = step * clip.video.len() as u32;
    let mut tracks = vec![Track {
        number: 1,
        chunks: &clip.video,
        step,
        length,
        skip: 0,
        size: Some((clip.width, clip.height)),
        entry: picture_entry(clip.width, clip.height, setup),
    }];
    if let Some(sound) = clip.sound.as_ref().filter(|s| !s.chunks.is_empty()) {
        let skip = sound
            .head
            .get(10..12)
            .map_or(0, |b| u32::from(u16::from_le_bytes([b[0], b[1]])));
        let made = PIECE * sound.chunks.len() as u32;
        tracks.push(Track {
            number: 2,
            chunks: &sound.chunks,
            step: PIECE,
            length: made.saturating_sub(skip).min(length),
            skip,
            size: None,
            entry: sound_entry(sound),
        });
    }
    let start = atom(b"ftyp", b"isom\0\0\x02\0isomiso2avc1mp41");
    let index = |at: u32| {
        let mut head = numbers(&[0, 0, SCALE, length, 0x1_0000]);
        head.extend([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        head.extend(numbers(&AS_IS));
        head.extend([0; 24]);
        head.extend((tracks.len() as u32 + 1).to_be_bytes());
        let mut body = full(b"mvhd", 0, &head);
        let mut at = at;
        for track in &tracks {
            body.extend(track.write(at));
            at += track.bytes() as u32;
        }
        atom(b"moov", &body)
    };
    // The index is as long wherever it points to.
    let at = start.len() + index(0).len() + 8;
    let mut out = start;
    out.extend(index(at as u32));
    let data: usize = tracks.iter().map(Track::bytes).sum();
    out.reserve(data + 8);
    out.extend((data as u32 + 8).to_be_bytes());
    out.extend(b"mdat");
    for track in &tracks {
        for chunk in track.chunks {
            out.extend(&chunk.data);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The body of the first one with that path of names.
    fn find<'a>(mut data: &'a [u8], path: &[&[u8; 4]]) -> &'a [u8] {
        while data.len() >= 8 {
            let size = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
            if &data[4..8] == path[0] {
                return if path.len() == 1 {
                    &data[8..size]
                } else {
                    find(&data[8..size], &path[1..])
                };
            }
            data = &data[size..];
        }
        panic!("no {}", String::from_utf8_lossy(path[0]))
    }

    #[test]
    fn the_index_points_at_each_picture_and_the_sound() {
        let chunk = |key, data: &[u8]| Chunk {
            at_ms: 0,
            key,
            data: data.to_vec(),
            alpha: Vec::new(),
        };
        let mut head = b"OpusHead\x01\x02".to_vec();
        head.extend(312u16.to_le_bytes());
        head.extend(48_000u32.to_le_bytes());
        head.extend([0, 0, 0]);
        let clip = Clip {
            width: 1920,
            height: 1080,
            fps: 30,
            ms: 100,
            video: vec![chunk(true, b"first"), chunk(false, b"two"), chunk(true, b"three")],
            sound: Some(Sound {
                head,
                rate: 48_000.,
                channels: 2,
                chunks: vec![chunk(true, b"loud"); 6],
            }),
        };
        let file = write(&clip, b"setup");
        let table = find(&file, &[b"moov", b"trak", b"mdia", b"minf", b"stbl"]);
        let number = |body: &[u8], at: usize| u32::from_be_bytes(body[at * 4..at * 4 + 4].try_into().unwrap()) as usize;
        let sizes = find(table, &[b"stsz"]);
        assert_eq!([number(sizes, 2), number(sizes, 3), number(sizes, 5)], [3, 5, 5]);
        let keys = find(table, &[b"stss"]);
        assert_eq!([number(keys, 1), number(keys, 2), number(keys, 3)], [2, 1, 3]);
        let at = number(find(table, &[b"stco"]), 2);
        assert_eq!(&file[at..at + 13], b"firsttwothree");
        assert!(file.windows(4).any(|w| w == b"avcC") && file.windows(4).any(|w| w == b"dOps"));
        // The sound comes right after, and is as long as the pictures.
        assert_eq!(&file[at + 13..at + 17], b"loud");
        assert_eq!(number(find(&file, &[b"moov", b"mvhd"]), 4), 4800);
    }
}
