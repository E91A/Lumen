use super::{FRAMES, PCM_BYTES, RATE};

const LIMIT: usize = PCM_BYTES + 4096;

#[derive(Clone, Copy)]
pub struct Wave<'a> {
    samples: &'a [u8],
    input_rate: usize,
    stride: usize,
    frames: usize,
}

fn number(bytes: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize)
}

impl<'a> Wave<'a> {
    pub fn size(header: &[u8]) -> Option<usize> {
        let len = number(header.strip_prefix(b"RIFF")?)?.checked_add(8)?;
        ((44..=LIMIT).contains(&len) && header.get(8..12)? == b"WAVE").then_some(len)
    }

    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() != Self::size(bytes)? {
            return None;
        }
        let mut tail = &bytes[12..];
        let (mut format, mut data) = (None, None);
        for _ in 0..32 {
            if tail.is_empty() {
                break;
            }
            let key = tail.get(..4)?;
            let len = number(tail.get(4..)?)?;
            let payload = tail.get(8..8 + len)?;
            match key {
                b"fmt " if format.is_none() => format = Some(payload),
                b"data" if data.is_none() => data = Some(payload),
                b"fmt " | b"data" => return None,
                _ => (),
            }
            tail = tail.get(8 + len.next_multiple_of(2)..)?;
        }
        let fmt = format?;
        let samples = data?;
        if !tail.is_empty() || fmt.len() < 16 || fmt[..2] != [1, 0] || fmt[14..16] != [16, 0] {
            return None;
        }
        let channels = u16::from_le_bytes([fmt[2], fmt[3]]) as usize;
        let input_rate = number(&fmt[4..])?;
        let stride = channels * 2;
        if !(1..=2).contains(&channels)
            || !(8000..=RATE).contains(&input_rate)
            || fmt[12..14] != (stride as u16).to_le_bytes()
            || number(&fmt[8..])? != input_rate * stride
            || samples.is_empty()
            || !samples.len().is_multiple_of(stride)
        {
            return None;
        }
        let frames = (samples.len() / stride * RATE).div_ceil(input_rate);
        if frames > FRAMES {
            return None;
        }
        Some(Self {
            samples,
            input_rate,
            stride,
            frames,
        })
    }

    pub fn milliseconds(self) -> u32 {
        (self.frames * 1000).div_ceil(RATE) as u32
    }

    fn sample(&self, index: usize, channel: usize) -> i32 {
        let at = (index * self.stride).min(self.samples.len() - self.stride)
            + channel.min(self.stride / 2 - 1) * 2;
        i32::from(i16::from_le_bytes([self.samples[at], self.samples[at + 1]]))
    }

    pub(super) fn render(self, out: &mut [u8]) {
        for (i, pair) in out[..self.frames * 4].chunks_exact_mut(4).enumerate() {
            let position = i * self.input_rate;
            let index = position / RATE;
            let mix = (position % RATE) as i64;
            for (ch, sample) in pair.chunks_exact_mut(2).enumerate() {
                let a = i64::from(self.sample(index, ch));
                let b = i64::from(self.sample(index + 1, ch));

                let value = ((a + (b - a) * mix / RATE as i64) / 6) as i16;
                sample.copy_from_slice(&value.to_le_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    fn fixture() -> std::vec::Vec<u8> {
        let mut data = vec![0u8; 44 + 480 * 2];
        data[..4].copy_from_slice(b"RIFF");
        let len = data.len() as u32 - 8;
        data[4..8].copy_from_slice(&len.to_le_bytes());
        data[8..16].copy_from_slice(b"WAVEfmt ");
        data[16..20].copy_from_slice(&16u32.to_le_bytes());
        data[20..24].copy_from_slice(&[1, 0, 1, 0]);
        data[24..28].copy_from_slice(&24000u32.to_le_bytes());
        data[28..32].copy_from_slice(&48000u32.to_le_bytes());
        data[32..36].copy_from_slice(&[2, 0, 16, 0]);
        data[36..40].copy_from_slice(b"data");
        data[40..44].copy_from_slice(&960u32.to_le_bytes());
        for v in data[44..].chunks_exact_mut(2) {
            v.copy_from_slice(&i16::MIN.to_le_bytes());
        }
        data
    }

    #[test]
    fn mono_is_resampled_and_attenuated() {
        let data = fixture();
        let wave = Wave::parse(&data).unwrap();
        assert_eq!(wave.milliseconds(), 20);
        let mut out = vec![0; PCM_BYTES];
        wave.render(&mut out);
        assert!(out[..960 * 4]
            .chunks_exact(2)
            .all(|p| p == (-5461i16).to_le_bytes()));
        assert!(out[960 * 4..].iter().all(|v| *v == 0));
    }

    #[test]
    fn reject_invalid_chunk_lengths_formats_and_durations() {
        let data = fixture();
        for n in 0..data.len() {
            assert!(Wave::parse(&data[..n]).is_none());
        }
        for at in [0, 4, 8, 12, 16, 20, 22, 24, 28, 32, 34, 36, 40] {
            let mut changed = data.clone();
            changed[at] = 255;
            assert!(Wave::parse(&changed).is_none());
        }
        let mut long = data.clone();
        long.resize(44 + 24000, 0);
        long[4..8].copy_from_slice(&24036u32.to_le_bytes());
        long[40..44].copy_from_slice(&24000u32.to_le_bytes());
        assert!(Wave::parse(&long).is_none());
    }
}
