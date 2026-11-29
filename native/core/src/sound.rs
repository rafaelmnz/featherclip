//! The sync chime: two soft rising notes, about a quarter of a second, generated here so
//! every platform plays the same sound without shipping an audio file.

const RATE: u32 = 44_100;

/// 16-bit mono WAV.
pub fn chime_wav() -> Vec<u8> {
    let mut samples: Vec<i16> = Vec::new();
    // E6 then A6, each with a quick attack and a gentle exponential release.
    for (frequency, seconds, delay) in [(1318.5_f32, 0.16_f32, 0.0_f32), (1760.0, 0.22, 0.07)] {
        let start = (delay * RATE as f32) as usize;
        let length = (seconds * RATE as f32) as usize;
        if samples.len() < start + length {
            samples.resize(start + length, 0);
        }
        for index in 0..length {
            let time = index as f32 / RATE as f32;
            let attack = (time / 0.008).min(1.0);
            let release = (-time * 18.0).exp();
            // A little second harmonic keeps it from sounding like a test tone.
            let wave = (std::f32::consts::TAU * frequency * time).sin()
                + 0.18 * (std::f32::consts::TAU * frequency * 2.0 * time).sin();
            let value = wave * attack * release * 0.22 * i16::MAX as f32;
            let slot = &mut samples[start + index];
            *slot = (*slot as f32 + value).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        }
    }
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
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    #[test]
    fn chime_is_a_short_valid_wav() {
        let wav = super::chime_wav();
        assert_eq!(&wav[..4], b"RIFF");
        let seconds = (wav.len() - 44) as f32 / (super::RATE as f32 * 2.0);
        assert!((0.2..0.5).contains(&seconds), "{seconds}");
    }
}
