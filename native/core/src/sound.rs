//! The sync sounds: short, soft tones generated here so every platform plays the same
//! sound without shipping audio files. Settings › Sync › Notification sound picks one.

use std::f32::consts::TAU;

const RATE: u32 = 44_100;

/// Settings key of the chosen sound (one of the [`SOUNDS`] ids).
pub const PREFERENCE: &str = "sync-sound-name";
/// The sound used until one is picked.
pub const DEFAULT: &str = "duet";
/// Bumped whenever a sound changes, so platforms that cache the WAV on disk write it again.
pub const VERSION: u32 = 2;

/// Every sound, in the order Settings lists them: id, name, one-line description.
pub const SOUNDS: [(&str, &str, &str); 7] = [
    ("duet", "Low duet", "Two low notes, rising"),
    ("pop", "Pop", "One low, round note"),
    ("wood", "Wood tap", "A short marimba-like knock"),
    ("bubble", "Bubble", "A quick upward glide"),
    ("felt", "Felt bell", "One muted bell note"),
    ("tick", "Whisper tick", "A tiny soft click"),
    ("chime", "Classic chime", "The original two bright notes"),
];

/// `id` when it names a sound, otherwise the default.
pub fn normalize(id: &str) -> &'static str {
    SOUNDS.iter().map(|sound| sound.0).find(|known| *known == id).unwrap_or(DEFAULT)
}

/// File name for a cached copy of a sound, unique per sound and [`VERSION`].
pub fn file_name(id: &str) -> String {
    format!("featherclip-sound-{}-v{VERSION}.wav", normalize(id))
}

/// 16-bit mono WAV of a sound (the default for an unknown id).
pub fn wav(id: &str) -> Vec<u8> {
    let (samples, peak) = match normalize(id) {
        "pop" => (pop(), 0.30),
        "wood" => (wood(), 0.30),
        "bubble" => (bubble(), 0.28),
        "felt" => (felt(), 0.26),
        "tick" => (tick(), 0.28),
        "chime" => (chime(), 0.0),
        _ => (duet(), 0.26),
    };
    encode(&samples, peak)
}

fn length(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

/// A smooth (raised cosine) attack, then an exponential decay.
fn envelope(time: f32, attack: f32, decay: f32) -> f32 {
    let rise = 0.5 - 0.5 * (std::f32::consts::PI * (time / attack).min(1.0)).cos();
    rise * (-time * decay).exp()
}

fn tone(frequency: f32, time: f32) -> f32 {
    (TAU * frequency * time).sin()
}

/// Fades the last milliseconds out so the sound never ends on a click.
fn fade(mut samples: Vec<f32>, milliseconds: f32) -> Vec<f32> {
    let count = length(milliseconds / 1000.0).min(samples.len());
    let total = samples.len();
    for index in 0..count {
        samples[total - 1 - index] *= index as f32 / count as f32;
    }
    samples
}

fn pop() -> Vec<f32> {
    let mut phase = 0.0_f32;
    let samples = (0..length(0.11))
        .map(|index| {
            let time = index as f32 / RATE as f32;
            phase += TAU * (700.0 - 180.0 * (time / 0.04).min(1.0)) / RATE as f32;
            phase.sin() * envelope(time, 0.004, 38.0)
        })
        .collect();
    fade(samples, 8.0)
}

fn wood() -> Vec<f32> {
    let samples = (0..length(0.13))
        .map(|index| {
            let time = index as f32 / RATE as f32;
            tone(587.0, time) * envelope(time, 0.002, 32.0)
                + 0.25 * tone(587.0 * 3.9, time) * envelope(time, 0.001, 120.0)
        })
        .collect();
    fade(samples, 8.0)
}

fn duet() -> Vec<f32> {
    let mut samples = vec![0.0; length(0.20)];
    for (frequency, delay) in [(523.25, 0.0), (783.99, 0.06)] {
        let start = length(delay);
        for (index, slot) in samples[start..].iter_mut().enumerate() {
            let time = index as f32 / RATE as f32;
            *slot += tone(frequency, time) * envelope(time, 0.006, 26.0);
        }
    }
    fade(samples, 8.0)
}

fn bubble() -> Vec<f32> {
    let mut phase = 0.0_f32;
    let samples = (0..length(0.09))
        .map(|index| {
            let time = index as f32 / RATE as f32;
            phase += TAU * (380.0 + 520.0 * (time / 0.09).powf(0.6)) / RATE as f32;
            phase.sin() * envelope(time, 0.006, 30.0)
        })
        .collect();
    fade(samples, 8.0)
}

fn felt() -> Vec<f32> {
    let samples = (0..length(0.16))
        .map(|index| {
            let time = index as f32 / RATE as f32;
            tone(660.0, time) * envelope(time, 0.012, 22.0)
                + 0.12 * tone(660.0 * 2.76, time) * envelope(time, 0.010, 60.0)
        })
        .collect();
    fade(samples, 8.0)
}

fn tick() -> Vec<f32> {
    // Softened noise from a fixed seed, so the click is the same on every platform.
    let mut seed = 0x2545_f491_u32;
    let mut low = 0.0_f32;
    let samples = (0..length(0.06))
        .map(|index| {
            let time = index as f32 / RATE as f32;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            low += 0.15 * (noise - low);
            1.2 * low * envelope(time, 0.0008, 160.0) + 0.6 * tone(900.0, time) * envelope(time, 0.002, 60.0)
        })
        .collect();
    fade(samples, 4.0)
}

/// The original sound: E6 then A6, already at its final level (no normalizing).
fn chime() -> Vec<f32> {
    let mut samples = Vec::new();
    for (frequency, seconds, delay) in [(1318.5_f32, 0.16_f32, 0.0_f32), (1760.0, 0.22, 0.07)] {
        let start = length(delay);
        let count = length(seconds);
        if samples.len() < start + count {
            samples.resize(start + count, 0.0);
        }
        for index in 0..count {
            let time = index as f32 / RATE as f32;
            let attack = (time / 0.008).min(1.0);
            let release = (-time * 18.0).exp();
            let wave = tone(frequency, time) + 0.18 * tone(frequency * 2.0, time);
            samples[start + index] += wave * attack * release * 0.22;
        }
    }
    samples
}

/// Scales the loudest sample to `peak` (0: keep the level) and writes a WAV.
fn encode(samples: &[f32], peak: f32) -> Vec<u8> {
    let loudest = samples.iter().fold(0.0_f32, |max, sample| max.max(sample.abs())).max(f32::EPSILON);
    let gain = if peak > 0.0 { peak / loudest } else { 1.0 };
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let value = (sample * gain).clamp(-1.0, 1.0) * i16::MAX as f32;
        wav.extend_from_slice(&(value as i16).to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_sound_is_a_short_valid_wav() {
        for (id, _, _) in super::SOUNDS {
            let wav = super::wav(id);
            assert_eq!(&wav[..4], b"RIFF", "{id}");
            let seconds = (wav.len() - 44) as f32 / (super::RATE as f32 * 2.0);
            assert!((0.04..0.4).contains(&seconds), "{id}: {seconds}");
        }
    }

    #[test]
    fn unknown_ids_fall_back_to_the_default() {
        assert_eq!(super::normalize("nope"), super::DEFAULT);
        assert_eq!(super::wav("nope"), super::wav(super::DEFAULT));
    }
}
