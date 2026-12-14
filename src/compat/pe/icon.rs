use super::resources::{dword, word, Key, Table};

pub const ICON_SIDE: usize = 20;
pub const ICON_PIXELS: usize = ICON_SIDE * ICON_SIDE;

struct Dib<'a> {
    width: usize,
    bits: usize,
    stride: usize,
    colors: &'a [u8],
    pixels: &'a [u8],
    mask: &'a [u8],
    alpha: bool,
}

impl<'a> Dib<'a> {
    fn parse(data: &'a [u8], side: usize) -> Option<Self> {
        if !(1..=256).contains(&side)
            || dword(data, 0)? != 40
            || dword(data, 4)? != side
            || dword(data, 8)? != side * 2
            || word(data, 12)? != 1
            || dword(data, 16)? != 0
        {
            return None;
        }
        let bits = word(data, 14)?;
        if !matches!(bits, 1 | 4 | 8 | 24 | 32) {
            return None;
        }
        let count = dword(data, 32)?;
        let colors = if bits <= 8 {
            if count > 1 << bits {
                return None;
            }
            if count == 0 {
                1 << bits
            } else {
                count
            }
        } else if count == 0 {
            0
        } else {
            return None;
        };
        let stride = (side * bits).div_ceil(32) * 4;
        let start = 40 + colors * 4;
        let end = start + side * stride;
        let pixels = data.get(start..end)?;
        let alpha = bits == 32 && pixels.chunks_exact(4).any(|p| p[3] != 0);
        let mask = if alpha {
            &[][..]
        } else {
            data.get(end..end + side * side.div_ceil(32) * 4)?
        };
        Some(Self {
            width: side,
            bits,
            stride,
            colors: data.get(40..start)?,
            pixels,
            mask,
            alpha,
        })
    }

    fn pixel(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        let bottom = self.width - 1 - y;
        let row = &self.pixels[bottom * self.stride..];
        if !self.alpha
            && self.mask[bottom * self.width.div_ceil(32) * 4 + x / 8] & (0x80 >> (x % 8)) != 0
        {
            return Some([0; 4]);
        }
        let bytes = if self.bits <= 8 {
            let bit = x * self.bits;
            let index =
                (usize::from(row[bit / 8]) >> (8 - self.bits - bit % 8)) & ((1 << self.bits) - 1);
            self.colors.get(index * 4..index * 4 + 4)?
        } else {
            &row[x * self.bits / 8..]
        };
        Some([
            bytes[2],
            bytes[1],
            bytes[0],
            if self.alpha { bytes[3] } else { 255 },
        ])
    }

    fn draw(&self, dst: &mut [u32]) -> Option<()> {
        let n = self.width;
        for (i, pixel) in dst.iter_mut().enumerate() {
            let x0 = i % ICON_SIDE * n;
            let y0 = i / ICON_SIDE * n;
            let mut weight = 0u64;
            let mut rgb = [0u64; 3];
            for y in y0 / ICON_SIDE..(y0 + n).div_ceil(ICON_SIDE) {
                let dy = (y0 + n).min((y + 1) * ICON_SIDE) - y0.max(y * ICON_SIDE);
                for x in x0 / ICON_SIDE..(x0 + n).div_ceil(ICON_SIDE) {
                    let dx = (x0 + n).min((x + 1) * ICON_SIDE) - x0.max(x * ICON_SIDE);
                    let color = self.pixel(x, y)?;
                    let a = (dx * dy) as u64 * u64::from(color[3]);
                    weight += a;
                    for k in 0..3 {
                        rgb[k] += a * u64::from(color[k]);
                    }
                }
            }
            let area = (n * n) as u64;
            let alpha = ((weight + area / 2) / area) as u32;
            *pixel = if weight == 0 {
                0
            } else {
                rgb.into_iter()
                    .fold(alpha, |p, c| (p << 8) | ((c + weight / 2) / weight) as u32)
            };
        }
        Some(())
    }
}

fn choose<'a>(table: &Table<'a>) -> Option<Dib<'a>> {
    let group = table.get(Key::Id(14), Key::First)?.bytes;
    let count = word(group, 4)?;
    if word(group, 0)? != 0 || word(group, 2)? != 1 || !(1..=32).contains(&count) {
        return None;
    }
    let mut best = None;
    let mut score = usize::MAX;
    for frame in group.get(6..6 + count * 14)?.chunks_exact(14) {
        if frame[0] != frame[1] {
            continue;
        }
        let size = if frame[0] == 0 {
            256
        } else {
            frame[0] as usize
        };
        let Some(resource) = table.get(Key::Id(3), Key::Id(word(frame, 12)? as u16)) else {
            continue;
        };
        if resource.bytes.len() != dword(frame, 8)? {
            continue;
        }
        let Some(dib) = Dib::parse(resource.bytes, size) else {
            continue;
        };
        let cost =
            size.abs_diff(ICON_SIDE) * 128 + usize::from(size < ICON_SIDE) * 64 + 32 - dib.bits;
        if cost < score {
            best = Some(dib);
            score = cost;
        }
    }
    best
}

pub fn read_icon(file: &[u8], dst: &mut [u32]) -> bool {
    if dst.len() != ICON_PIXELS {
        return false;
    }
    let ok = Table::file(file)
        .and_then(|t| choose(&t))
        .and_then(|dib| dib.draw(dst))
        .is_some();
    if !ok {
        dst.fill(0);
    }
    ok && dst.iter().any(|pixel| pixel >> 24 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> [u8; 64] {
        let mut b = [0u8; 64];
        b[0] = 40;
        b[4] = 2;
        b[8] = 4;
        b[12] = 1;
        b[14] = 32;

        b[40..56].copy_from_slice(&[0, 255, 0, 255, 0, 0, 0, 0, 0, 0, 255, 255, 255, 0, 0, 128]);
        b
    }

    #[test]
    fn dib_orientation_alpha_and_legacy_mask() {
        let mut b = frame();
        let dib = Dib::parse(&b, 2).unwrap();
        let mut out = [0; ICON_PIXELS];
        dib.draw(&mut out).unwrap();
        assert_eq!(out[0], 0xffff0000);
        assert_eq!(out[19], 0x800000ff);
        assert_eq!(out[380], 0xff00ff00);
        assert_eq!(out[399], 0);
        for p in (43..56).step_by(4) {
            b[p] = 0;
        }
        b[60] = 0x80;
        let dib = Dib::parse(&b, 2).unwrap();
        assert_eq!(dib.pixel(0, 0), Some([0; 4]));
        assert_eq!(dib.pixel(1, 0), Some([0, 0, 255, 255]));
    }

    #[test]
    fn indexed_and_truncated_frames_fail_cleanly() {
        let mut b = frame();
        for n in 0..56 {
            assert!(Dib::parse(&b[..n], 2).is_none());
        }
        b[14] = 4;
        b[32] = 2;
        b[52] = 0x1f;
        let dib = Dib::parse(&b, 2).unwrap();
        assert_eq!(dib.pixel(0, 0), Some([0, 0, 0, 255]));
        assert_eq!(dib.pixel(1, 0), None);
        b[16] = 1;
        assert!(Dib::parse(&b, 2).is_none());
        assert!(Dib::parse(&b, usize::MAX).is_none());
        let mut pixels = [7; ICON_PIXELS];
        assert!(!read_icon(b"MZ", &mut pixels));
        assert_eq!(pixels, [0; ICON_PIXELS]);
    }
}
