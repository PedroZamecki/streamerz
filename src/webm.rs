//! A small WebM file from pictures and sound that are already encoded: VP9 with its see-through part as
//! a second picture beside each one (how WebM keeps transparency), and Opus. Only what a short clip
//! needs, so nothing has to be installed to make one.

/// One encoded picture or piece of sound, at its time in milliseconds.
#[derive(Clone)]
pub struct Chunk {
    pub at_ms: u64,
    pub key: bool,
    pub data: Vec<u8>,
    /// How see-through the picture is, encoded as a picture of its own.
    pub alpha: Vec<u8>,
}

pub struct Sound {
    /// The codec's own header (`OpusHead`).
    pub head: Vec<u8>,
    pub rate: f64,
    pub channels: u8,
    pub chunks: Vec<Chunk>,
}

pub struct Clip {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub ms: u64,
    pub video: Vec<Chunk>,
    pub sound: Option<Sound>,
}

/// The longest clip: times inside a cluster are 16 bits.
pub const LONGEST_MS: u64 = 30_000;

fn id(out: &mut Vec<u8>, id: u32) {
    let bytes = id.to_be_bytes();
    let from = bytes.iter().position(|b| *b != 0).unwrap_or(3);
    out.extend(&bytes[from..]);
}

fn element(out: &mut Vec<u8>, name: u32, body: &[u8]) {
    id(out, name);
    // Always 8 bytes of length: simple, and a clip has few elements beside its pictures.
    out.extend((body.len() as u64 | 1 << 56).to_be_bytes());
    out.extend(body);
}

fn number(out: &mut Vec<u8>, name: u32, value: u64) {
    let bytes = value.to_be_bytes();
    let from = bytes.iter().position(|b| *b != 0).unwrap_or(7);
    element(out, name, &bytes[from..]);
}

fn real(out: &mut Vec<u8>, name: u32, value: f64) {
    element(out, name, &value.to_be_bytes());
}

fn text(out: &mut Vec<u8>, name: u32, value: &str) {
    element(out, name, value.as_bytes());
}

fn group(out: &mut Vec<u8>, name: u32, fill: impl FnOnce(&mut Vec<u8>)) {
    let mut body = Vec::new();
    fill(&mut body);
    element(out, name, &body);
}

fn block(track: u8, chunk: &Chunk, flags: u8) -> Vec<u8> {
    let mut body = Vec::with_capacity(chunk.data.len() + 4);
    body.push(0x80 | track);
    body.extend((chunk.at_ms.min(LONGEST_MS) as i16).to_be_bytes());
    body.push(flags);
    body.extend(&chunk.data);
    body
}

pub fn write(clip: &Clip) -> Vec<u8> {
    let mut out = Vec::new();
    group(&mut out, 0x1A45_DFA3, |head| {
        number(head, 0x4286, 1);
        number(head, 0x42F7, 1);
        number(head, 0x42F2, 4);
        number(head, 0x42F3, 8);
        text(head, 0x4282, "webm");
        number(head, 0x4287, 4);
        number(head, 0x4285, 2);
    });
    let see_through = clip.video.iter().any(|chunk| !chunk.alpha.is_empty());
    group(&mut out, 0x1853_8067, |segment| {
        group(segment, 0x1549_A966, |info| {
            number(info, 0x2A_D7B1, 1_000_000);
            real(info, 0x4489, clip.ms as f64);
            text(info, 0x4D80, "Streamerz");
            text(info, 0x5741, "Streamerz");
        });
        group(segment, 0x1654_AE6B, |tracks| {
            group(tracks, 0xAE, |track| {
                number(track, 0xD7, 1);
                number(track, 0x73C5, 1);
                number(track, 0x83, 1);
                text(track, 0x86, "V_VP9");
                number(track, 0x23_E383, 1_000_000_000 / u64::from(clip.fps.max(1)));
                if see_through {
                    number(track, 0x55EE, 1);
                }
                group(track, 0xE0, |video| {
                    number(video, 0xB0, clip.width.into());
                    number(video, 0xBA, clip.height.into());
                    if see_through {
                        number(video, 0x53C0, 1);
                    }
                    // HD colours, as the pictures were made.
                    group(video, 0x55B0, |colour| {
                        for name in [0x55B1, 0x55BA, 0x55BB, 0x55B9] {
                            number(colour, name, 1);
                        }
                    });
                });
            });
            if let Some(sound) = &clip.sound {
                group(tracks, 0xAE, |track| {
                    number(track, 0xD7, 2);
                    number(track, 0x73C5, 2);
                    number(track, 0x83, 2);
                    text(track, 0x86, "A_OPUS");
                    element(track, 0x63A2, &sound.head);
                    group(track, 0xE1, |audio| {
                        real(audio, 0xB5, sound.rate);
                        number(audio, 0x9F, sound.channels.into());
                    });
                });
            }
        });
        group(segment, 0x1F43_B675, |cluster| {
            number(cluster, 0xE7, 0);
            let sound = clip
                .sound
                .iter()
                .flat_map(|sound| &sound.chunks)
                .map(|chunk| (2, chunk));
            let mut all: Vec<(u8, &Chunk)> = clip.video.iter().map(|chunk| (1, chunk)).chain(sound).collect();
            all.sort_by_key(|(_, chunk)| chunk.at_ms);
            for (track, chunk) in all {
                if chunk.alpha.is_empty() {
                    let key = if chunk.key || track == 2 { 0x80 } else { 0 };
                    element(cluster, 0xA3, &block(track, chunk, key));
                    continue;
                }
                group(cluster, 0xA0, |blocks| {
                    element(blocks, 0xA1, &block(track, chunk, 0));
                    if !chunk.key {
                        // It needs the picture before it.
                        let step = 1000 / i64::from(clip.fps.max(1));
                        element(blocks, 0xFB, &(-(step.clamp(1, 1000) as i16)).to_be_bytes());
                    }
                    group(blocks, 0x75A1, |additions| {
                        group(additions, 0xA6, |more| {
                            number(more, 0xEE, 1);
                            element(more, 0xA5, &chunk.alpha);
                        });
                    });
                });
            }
        });
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads elements back: (id, body) at one level.
    fn read(mut data: &[u8]) -> Vec<(u32, &[u8])> {
        let mut out = Vec::new();
        while !data.is_empty() {
            let wide = data[0].leading_zeros() as usize + 1;
            let name = data[..wide].iter().fold(0u32, |n, b| n << 8 | u32::from(*b));
            assert_eq!(data[wide], 1);
            let size = data[wide + 1..wide + 8]
                .iter()
                .fold(0usize, |n, b| n << 8 | usize::from(*b));
            out.push((name, &data[wide + 8..wide + 8 + size]));
            data = &data[wide + 8 + size..];
        }
        out
    }

    fn inside<'a>(level: &[(u32, &'a [u8])], name: u32) -> Vec<(u32, &'a [u8])> {
        read(
            level
                .iter()
                .find(|(id, _)| *id == name)
                .unwrap_or_else(|| panic!("no {name:x}"))
                .1,
        )
    }

    #[test]
    fn a_clip_keeps_its_pictures_transparency_and_sound_in_time_order() {
        let chunk = |at_ms, key, alpha: &[u8]| Chunk {
            at_ms,
            key,
            data: vec![at_ms as u8],
            alpha: alpha.to_vec(),
        };
        let clip = Clip {
            width: 1920,
            height: 1080,
            fps: 60,
            ms: 33,
            video: vec![chunk(0, true, &[9]), chunk(17, false, &[8])],
            sound: Some(Sound {
                head: b"OpusHead".to_vec(),
                rate: 48_000.,
                channels: 2,
                chunks: vec![chunk(5, true, &[])],
            }),
        };
        let file = write(&clip);
        let top = read(&file);
        let segment = inside(&top, 0x1853_8067);
        let tracks = inside(&segment, 0x1654_AE6B);
        assert_eq!(tracks.len(), 2);
        let video = inside(&read(tracks[0].1), 0xE0);
        assert!(
            video.contains(&(0xB0, &[7, 128])) && video.contains(&(0x53C0, &[1])),
            "size and transparency"
        );
        let cluster = inside(&segment, 0x1F43_B675);
        assert_eq!(
            cluster.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            [0xE7, 0xA0, 0xA3, 0xA0]
        );
        assert_eq!(
            cluster[2].1,
            [0x82, 0, 5, 0x80, 5],
            "the sound sits between the two pictures"
        );
        let second = read(cluster[3].1);
        assert!(
            second.iter().any(|(id, _)| *id == 0xFB),
            "it leans on the picture before"
        );
        assert!(!read(cluster[1].1).iter().any(|(id, _)| *id == 0xFB));
        assert_eq!(inside(&inside(&second, 0x75A1), 0xA6)[1], (0xA5, &[8][..]));
    }
}
