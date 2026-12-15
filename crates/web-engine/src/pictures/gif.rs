#[cfg(test)]
mod tests;

use super::{buffer, Bitmap, ColorSpace, MAX_EDGE, MAX_INPUT, MAX_PIXELS};
use alloc::vec::Vec;
use weezl::{decode::Decoder, BitOrder, LzwStatus};

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(data)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn short(&mut self) -> Option<usize> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?) as usize)
    }

    fn palette(&mut self, flags: u8) -> Option<&'a [u8]> {
        let entries = if flags & 0x80 == 0 {
            0
        } else {
            2usize << (flags & 7)
        };
        self.take(entries * 3)
    }

    fn block(&mut self) -> Option<&'a [u8]> {
        let len = self.byte()? as usize;
        self.take(len)
    }

    fn frame(&mut self) -> Option<Option<u8>> {
        let mut transparent = None;
        for _ in 0..128 {
            match self.byte()? {
                0x2c => return Some(transparent),
                0x21 => match self.byte()? {
                    0xf9 => {
                        let control = self.block()?;
                        if control.len() != 4 || self.byte()? != 0 {
                            return None;
                        }
                        transparent = (control[0] & 1 != 0).then_some(control[3]);
                    }
                    0xff | 0xfe => while !self.block()?.is_empty() {},
                    _ => return None,
                },
                _ => return None,
            }
        }
        None
    }

    fn indices(&mut self, pixels: usize) -> Option<Vec<u8>> {
        let bits = self.byte()?;
        if !(2..=8).contains(&bits) {
            return None;
        }
        let mut decoder = Decoder::new(BitOrder::Lsb, bits);
        let mut output = Vec::new();
        output.try_reserve_exact(pixels + 1).ok()?;
        output.resize(pixels + 1, 0);
        let mut pos = 0;
        loop {
            let mut input = self.block()?;
            let final_block = input.is_empty();
            while !input.is_empty() || (final_block && !decoder.has_ended()) {
                if decoder.has_ended() {
                    return None;
                }
                let state = decoder.decode_bytes(input, output.get_mut(pos..)?);
                if matches!(state.status.ok()?, LzwStatus::NoProgress)
                    || state.consumed_in + state.consumed_out == 0
                {
                    return None;
                }
                pos += state.consumed_out;
                if pos > pixels {
                    return None;
                }
                input = input.get(state.consumed_in..)?;
            }
            if final_block {
                break;
            }
        }
        if !decoder.has_ended() || pos != pixels || !matches!(self.byte()?, 0x21 | 0x2c | 0x3b) {
            return None;
        }
        output.truncate(pixels);
        Some(output)
    }
}

fn color(palette: &[u8], index: u8) -> Option<[u8; 4]> {
    let start = usize::from(index) * 3;
    let [r, g, b] = *palette.get(start..start + 3)?.first_chunk::<3>()?;
    Some([r, g, b, 255])
}

pub(super) fn decode(data: &[u8]) -> Option<Bitmap> {
    if data.len() > MAX_INPUT {
        return None;
    }
    let mut reader = Reader(data);
    if !matches!(reader.take(6)?, b"GIF87a" | b"GIF89a") {
        return None;
    }
    let width = reader.short()?;
    let height = reader.short()?;
    if !(1..=MAX_EDGE).contains(&width)
        || !(1..=MAX_EDGE).contains(&height)
        || width * height > MAX_PIXELS
    {
        return None;
    }
    let flags = reader.byte()?;
    let background = reader.byte()?;
    reader.byte()?;
    let global = reader.palette(flags)?;
    let transparent = reader.frame()?;
    let x = reader.short()?;
    let y = reader.short()?;
    let w = reader.short()?;
    let h = reader.short()?;
    if w == 0 || h == 0 || x + w > width || y + h > height {
        return None;
    }
    let descriptor = reader.byte()?;
    let local = reader.palette(descriptor)?;
    let palette = if local.is_empty() { global } else { local };
    if palette.is_empty() {
        return None;
    }
    let indices = reader.indices(w * h)?;
    let mut image = buffer((width, height), width * height * 4, ColorSpace::RGBA)?;
    if transparent.is_none() && (w < width || h < height) {
        if let Some(bg) = color(global, background) {
            for pixel in image.samples.chunks_exact_mut(4) {
                pixel.copy_from_slice(&bg)
            }
        }
    }
    let passes: &[(usize, usize)] = if descriptor & 0x40 != 0 {
        &[(0, 8), (4, 8), (2, 4), (1, 2)]
    } else {
        &[(0, 1)]
    };
    let mut rows = indices.chunks_exact(w);
    for &(start, step) in passes {
        for row in (start..h).step_by(step) {
            let offset = ((y + row) * width + x) * 4;
            let target = image.samples.get_mut(offset..offset + w * 4)?;
            for (&index, pixel) in rows.next()?.iter().zip(target.chunks_exact_mut(4)) {
                if Some(index) != transparent {
                    pixel.copy_from_slice(&color(palette, index)?);
                }
            }
        }
    }
    Some(image)
}
