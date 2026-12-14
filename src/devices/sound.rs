mod wave;
pub use wave::Wave;

pub const RATE: usize = 48_000;
pub const FRAMES: usize = RATE * 2 / 5;
pub const PCM_BYTES: usize = FRAMES * 4;
pub const MAX_MS: u32 = 400;

#[derive(Clone, Copy)]
pub enum Clip<'a> {
    Chime,
    Tone(Tone),
    Wave(Wave<'a>),
}

#[derive(Clone, Copy)]
pub struct Tone {
    hz: u32,
    ms: u32,
}

impl Tone {
    pub fn new(hz: u32, ms: u32) -> Option<Self> {
        ((37..=20_000).contains(&hz) && (1..=MAX_MS).contains(&ms)).then_some(Self { hz, ms })
    }
}

impl Clip<'_> {
    pub fn milliseconds(self) -> u32 {
        match self {
            Self::Chime => MAX_MS,
            Self::Tone(tone) => tone.ms,
            Self::Wave(wave) => wave.milliseconds(),
        }
    }

    pub fn render(self, output: &mut [u8]) {
        assert_eq!(output.len(), PCM_BYTES);
        output.fill(0);
        match self {
            Self::Chime => chime(output),
            Self::Tone(tone) => tone.render(output),
            Self::Wave(wave) => wave.render(output),
        }
    }
}

impl Tone {
    fn render(self, output: &mut [u8]) {
        let frames = self.ms as usize * RATE / 1000;
        for (i, pair) in output[..frames * 4].chunks_exact_mut(4).enumerate() {
            let gain = i.min(frames - 1 - i).min(160) as i32;
            let phase = ((i * self.hz as usize) % RATE) as i32;
            let sample = (((phase - 24000).abs() - 12000) * gain / 320) as i16;
            pair[..2].copy_from_slice(&sample.to_le_bytes());
            pair[2..].copy_from_slice(&sample.to_le_bytes());
        }
    }
}

fn chime(stereo: &mut [u8]) {
    const RATE: i32 = 48000;
    let frames = (stereo.len() / 4) as i32;
    let mut phase = 0;
    for (i, pair) in stereo.chunks_exact_mut(4).enumerate() {
        let i = i as i32;
        let split = frames * 2 / 5;
        let (position, duration, hz) = if i < split {
            (i, split, 660)
        } else {
            (i - split, frames - split, 880)
        };
        phase = (phase + hz) % RATE;
        let wave = (phase - RATE / 2).abs() - RATE / 4;
        let amp = position.min(duration - 1 - position).clamp(0, 640);
        let sample = ((wave * amp) / (640 * 2)) as i16;
        pair[..2].copy_from_slice(&sample.to_le_bytes());
        pair[2..].copy_from_slice(&sample.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_tone_has_quiet_tail_and_rejects_bad_durations() {
        let mut output = std::vec![0xff;PCM_BYTES];
        assert!(Tone::new(0, 200).is_none());
        assert!(Tone::new(440, 0).is_none());
        assert!(Tone::new(440, MAX_MS + 1).is_none());
        Clip::Tone(Tone::new(440, 150).unwrap()).render(&mut output);
        assert!(output[..1000].iter().any(|b| *b != 0));
        assert!(output[150 * 48 * 4..].iter().all(|b| *b == 0));
    }

    #[test]
    fn stereo_chime_fades_and_has_headroom() {
        let mut data = std::vec![0u8;19200*4];
        super::chime(&mut data);
        assert!(data.starts_with(&[0; 4]) && data.ends_with(&[0; 4]));
        assert!(data.chunks_exact(4).all(|c| c[..2] == c[2..]));
        let peak = data
            .chunks_exact(4)
            .map(|p| i16::from_le_bytes([p[0], p[1]]).unsigned_abs())
            .max()
            .unwrap();
        assert!((5000..=6000).contains(&peak));
    }
}
