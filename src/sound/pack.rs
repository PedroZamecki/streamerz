//! The sounds that come with Streamerz: alerts and the assistant's own. Drawn from notes when one is
//! first wanted (a few milliseconds) and kept as ordinary WAV files in `sounds/streamerz`, so every
//! place that plays a file can play them, with nothing added to the program's size and nobody's licence.

use std::path::PathBuf;

/// How a note sounds.
#[derive(Clone, Copy)]
enum Voice {
    /// Round and quiet: the assistant.
    Soft,
    Bell,
    /// A short wooden knock.
    Wood,
    /// Bright and plucked.
    Pluck,
    /// A low hit that falls.
    Drum,
    /// Air rushing by, louder to the end.
    Rush,
}
use Voice::*;

/// (start in seconds, MIDI note, length in seconds, loudness)
type Note = (f32, f32, f32, f32);

pub struct Sound {
    pub id: &'static str,
    parts: &'static [(Voice, &'static [Note])],
}

impl Sound {
    pub fn name(&self) -> &'static str {
        crate::i18n::lookup(&format!("sounds.pack.{}", self.id)).unwrap_or_default()
    }
}

macro_rules! pack {
    ($($id:literal => [$($part:expr),+];)+) => {
        &[$(Sound { id: $id, parts: &[$($part),+] }),+]
    };
}

pub const PACK: &[Sound] = pack! {
    "follow" => [(Bell, &[(0., 72., 0.9, 0.8), (0.09, 76., 0.9, 0.8), (0.18, 79., 1.1, 1.)])];
    "subscription" => [
        (Pluck, &[(0., 60., 0.5, 0.7), (0.11, 64., 0.5, 0.7), (0.22, 67., 0.5, 0.8), (0.33, 72., 0.9, 1.)]),
        (Bell, &[(0.33, 84., 1.2, 0.5), (0.45, 88., 1.2, 0.35)])];
    "gifted" => [
        (Wood, &[(0., 67., 0.3, 0.8), (0.08, 71., 0.3, 0.8), (0.16, 74., 0.3, 0.9), (0.24, 79., 0.3, 0.9), (0.32, 83., 0.4, 1.)]),
        (Bell, &[(0.42, 86., 1.2, 0.6), (0.5, 91., 1.2, 0.5)])];
    "tip" => [(Bell, &[(0., 83., 0.25, 0.8), (0.08, 88., 1.1, 1.)])];
    "cheer" => [(Bell, &[(0., 84., 0.5, 0.6), (0.06, 91., 0.5, 0.6), (0.12, 88., 0.5, 0.7), (0.18, 96., 0.8, 0.7), (0.26, 93., 0.8, 0.5)])];
    "raid" => [
        (Rush, &[(0., 60., 0.75, 0.6)]),
        (Drum, &[(0.7, 43., 0.45, 1.), (0.9, 43., 0.45, 0.8), (1.1, 38., 0.7, 1.)]),
        (Pluck, &[(1.1, 60., 1.1, 0.6), (1.1, 67., 1.1, 0.6), (1.1, 72., 1.1, 0.7)])];
    // Under a stinger: loudest where the scene changes.
    "whoosh" => [(Rush, &[(0., 57., 0.62, 0.8), (0.3, 50., 0.8, 0.45)])];
    "goal" => [
        (Pluck, &[(0., 67., 0.16, 0.7), (0.13, 67., 0.16, 0.7), (0.26, 67., 0.16, 0.7),
            (0.39, 72., 1.2, 0.8), (0.39, 76., 1.2, 0.7), (0.39, 79., 1.2, 0.7)]),
        (Bell, &[(0.55, 84., 1.3, 0.5), (0.67, 88., 1.3, 0.4), (0.79, 91., 1.3, 0.4)])];
    "gift" => [(Wood, &[(0., 72., 0.3, 0.9), (0.07, 79., 0.3, 1.)]), (Bell, &[(0.14, 84., 0.9, 0.6)])];
    "win" => [
        (Pluck, &[(0., 60., 0.3, 0.7), (0.08, 64., 0.3, 0.7), (0.16, 67., 0.3, 0.7), (0.24, 72., 0.3, 0.8),
            (0.32, 76., 0.3, 0.8), (0.4, 79., 0.3, 0.9), (0.48, 84., 1.1, 1.)]),
        (Bell, &[(0.48, 96., 1.2, 0.35)])];
    "message" => [(Wood, &[(0., 79., 0.2, 0.9)]), (Soft, &[(0.01, 84., 0.25, 0.5)])];
    "command" => [(Wood, &[(0., 72., 0.15, 0.8), (0.06, 76., 0.2, 0.9)])];
    "countdown" => [
        (Soft, &[(0., 69., 0.18, 0.9), (1., 69., 0.18, 0.9), (2., 69., 0.18, 0.9), (3., 81., 0.7, 1.)])];
    "oops" => [(Pluck, &[(0., 63., 0.25, 0.8), (0.16, 60., 0.25, 0.8), (0.32, 55., 0.7, 1.)])];
    "ai-done" => [(Soft, &[(0., 76., 0.22, 0.8), (0.1, 83., 0.5, 1.)])];
    "ai-asks" => [(Soft, &[(0., 74., 0.2, 0.9), (0.14, 74., 0.2, 0.9), (0.28, 79., 0.5, 1.)])];
    "ai-stopped" => [(Soft, &[(0., 71., 0.25, 0.9), (0.15, 64., 0.6, 1.)])];
};

const RATE: f32 = 44_100.;

fn voice(kind: Voice, frequency: f32, t: f32, length: f32, noise: &mut Noise) -> f32 {
    use std::f32::consts::TAU;
    let wave = |multiple: f32| (TAU * frequency * multiple * t).sin();
    let attack = |seconds: f32| (t / seconds).min(1.);
    let fall = |speed: f32| (-t * speed / length).exp();
    match kind {
        Soft => attack(0.012) * fall(5.) * (wave(1.) + 0.18 * wave(2.) + 0.05 * wave(3.)),
        Bell => {
            attack(0.002) * (fall(4.5) * wave(1.) + 0.45 * fall(7.) * wave(2.76) + 0.2 * fall(12.) * wave(5.4)) * 0.7
        }
        Wood => attack(0.001) * (fall(8.) * wave(1.) + 0.35 * fall(25.) * wave(3.93)),
        Pluck => {
            let tone: f32 = (1..=6)
                .map(|n| fall(3.5 + n as f32 * 1.6) * wave(n as f32) / n as f32)
                .sum();
            attack(0.004) * tone * 0.7
        }
        // The pitch drops an octave as it hits: the phase is what it has turned so far.
        Drum => {
            let turned = frequency * (t + (1. - (-t * 22.).exp()) / 22.);
            attack(0.002) * fall(6.) * (TAU * turned).sin() * 1.2
        }
        Rush => {
            let through = (t / length).min(1.);
            through * through * (1. - through).min(0.08) / 0.08 * noise.air(0.04 + 0.3 * through)
        }
    }
}

/// Even noise, the same every time.
struct Noise {
    state: u32,
    last: f32,
}

impl Noise {
    /// Noise with its highs taken off: `open` from 0 (dull) to 1 (bright).
    fn air(&mut self, open: f32) -> f32 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        let white = self.state as f32 / u32::MAX as f32 * 2. - 1.;
        self.last += (white - self.last) * open;
        self.last * 1.6
    }
}

/// The sound's samples, mono, from -1 to 1.
fn draw(sound: &Sound) -> Vec<f32> {
    const TAIL: f32 = 0.25;
    let notes = || {
        sound
            .parts
            .iter()
            .flat_map(|(kind, notes)| notes.iter().map(move |note| (*kind, *note)))
    };
    let length = notes().map(|(_, (at, _, long, _))| at + long).fold(0., f32::max) + TAIL;
    let mut out = vec![0f32; (length * RATE) as usize];
    let mut noise = Noise {
        state: 0x1234_5678,
        last: 0.,
    };
    for (kind, (at, key, long, loud)) in notes() {
        let frequency = 440. * 2f32.powf((key - 69.) / 12.);
        let start = (at * RATE) as usize;
        let count = (long * RATE) as usize;
        for (index, sample) in out.iter_mut().skip(start).take(count).enumerate() {
            let t = index as f32 / RATE;
            // The last hundredth of a second closes it, so nothing clicks.
            let close = ((long - t) / 0.01).min(1.);
            *sample += voice(kind, frequency, t, long, &mut noise) * loud * close;
        }
    }
    // A small room: three quiet echoes.
    for (delay, loud) in [(0.047, 0.16), (0.083, 0.11), (0.131, 0.07)] {
        let delay = (delay * RATE) as usize;
        for index in (delay..out.len()).rev() {
            out[index] += out[index - delay] * loud;
        }
    }
    let peak = out.iter().fold(0f32, |peak, sample| peak.max(sample.abs())).max(0.001);
    let (total, fade) = (out.len(), (0.02 * RATE) as usize);
    for (index, sample) in out.iter_mut().enumerate() {
        *sample *= 0.7 / peak * ((total - index) as f32 / fade as f32).min(1.);
    }
    out
}

/// The sound as a WAV file: 16 bits, mono.
pub fn wav(id: &str) -> Option<Vec<u8>> {
    let samples = draw(PACK.iter().find(|sound| sound.id == id)?);
    let size = samples.len() as u32 * 2;
    let rate = RATE as u32;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for sample in samples {
        out.extend(((sample * i16::MAX as f32) as i16).to_le_bytes());
    }
    Some(out)
}

/// One by the name an overlay uses for it (`sounds/follow.wav`).
pub fn in_overlay(name: &str) -> Option<&'static Sound> {
    let id = name.strip_prefix("sounds/")?.strip_suffix(".wav")?;
    PACK.iter().find(|sound| sound.id == id)
}

/// The sounds an overlay's form offers after its own files. The assistant's own aren't for a stream.
pub fn choices() -> impl Iterator<Item = serde_json::Value> {
    PACK.iter()
        .filter(|sound| !sound.id.starts_with("ai-"))
        .map(|sound| serde_json::json!({"id": format!("sounds/{}.wav", sound.id), "label": sound.name()}))
}

pub fn folder() -> PathBuf {
    crate::config_path().with_file_name("sounds").join("streamerz")
}

/// Where a sound is, written there the first time.
pub fn file(id: &str) -> Result<PathBuf, String> {
    let path = folder().join(format!("{id}.wav"));
    if !path.is_file() {
        let wav = wav(id).ok_or_else(|| format!("there is no sound {id}"))?;
        let failed = |error: std::io::Error| format!("cannot write {}: {error}", path.display());
        std::fs::create_dir_all(folder()).map_err(failed)?;
        std::fs::write(&path, wav).map_err(failed)?;
    }
    Ok(path)
}

/// The path of a sound of the pack that isn't there yet makes it: an action or a pad can name one
/// that was never played.
pub fn ensure(path: &std::path::Path) {
    if path.parent() == Some(folder().as_path()) && !path.is_file() {
        if let Some(id) = path.file_stem().and_then(|id| id.to_str()) {
            let _ = file(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_short_clean_and_named() {
        for sound in PACK {
            let samples = draw(sound);
            let peak = samples.iter().fold(0f32, |peak, s| peak.max(s.abs()));
            assert!((0.5..=0.71).contains(&peak), "{}: {peak}", sound.id);
            let seconds = samples.len() as f32 / RATE;
            assert!((0.2..=4.5).contains(&seconds), "{}: {seconds} s", sound.id);
            assert!(samples.last().unwrap().abs() < 0.01, "{} ends in silence", sound.id);
            assert!(samples[0].abs() < 0.05, "{} starts without a click", sound.id);
            // Nothing jumps from one sample to the next, which would be heard as a crack.
            let jump = samples.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max);
            assert!(jump < 0.6, "{}: {jump}", sound.id);
            assert!(!sound.name().is_empty(), "{}", sound.id);
        }
        assert!(wav("nope").is_none());
    }

    #[test]
    fn the_file_is_a_wav_streamerz_can_play() {
        let dir = std::env::temp_dir().join(format!("streamerz-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("follow.wav");
        std::fs::write(&path, wav("follow").unwrap()).unwrap();
        let info = super::super::info(&path).unwrap();
        assert_eq!((info.rate, info.channels), (44_100, 1));
        assert!(info.duration_ms.is_some_and(|ms| (1_000..2_000).contains(&ms)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
