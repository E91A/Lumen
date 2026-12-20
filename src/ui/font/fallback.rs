use super::super::type_metrics::scale;
use super::{Canvas, Color, Coverage, Glyph, Rect};

const COUNT: usize = 0xd800 - 0x100 + 0xfffe - 0xf900;
const GROUP: usize = 16;
const RANKS: usize = 64;
const LOOKUP: usize = 256 * RANKS;
const INDEX: usize = LOOKUP + 4096;
const LENGTHS: usize = INDEX + 4 * COUNT.div_ceil(GROUP);
const DATA: usize = LENGTHS + COUNT;

const N: usize = include_bytes!("../../../assets/generated/unicode.bin").len();
static BITS: [u8; N] = *include_bytes!("../../../assets/generated/unicode.bin");
const M: usize = include_bytes!("../../../assets/generated/extended.bin").len();
static INTER: [u8; M] = *include_bytes!("../../../assets/generated/extended.bin");

fn word(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

fn unpack(index: usize, wide: bool) -> [u8; 32] {
    let base = index / GROUP;
    let mut at = DATA + word(&BITS, INDEX + base * 4) as usize;
    for &length in &BITS[LENGTHS + base * GROUP..LENGTHS + index] {
        at += length as usize;
    }
    let mut bytes = [0; 32];
    let (mut bit, mut previous) = (0, 0usize);
    for row in &mut bytes[..if wide { 32 } else { 16 }] {
        let bits = word(&BITS, at + bit / 8) >> (bit & 7);
        let entry = LOOKUP + 2 * (bits as usize & 2047);
        let rank = usize::from(BITS[entry]);
        let length = usize::from(BITS[entry + 1]);
        bit += length;
        *row = if rank == RANKS {
            bit += 8;
            (bits >> length) as u8
        } else {
            BITS[previous * RANKS + rank]
        };
        previous = usize::from(*row);
    }
    debug_assert_eq!(bit.div_ceil(8), usize::from(BITS[LENGTHS + index]));
    bytes
}

pub(super) fn bitmap(index: usize, advance: i32, size: i32) -> Glyph {
    let factor = if size >= 28 { 2 } else { 1 };
    Glyph {
        offset: index,
        advance,
        left: 0,
        top: -(size + 12 * factor) / 2,
        width: advance / 64,
        height: 16 * factor,
        coverage: Coverage::Bitmap,
    }
}

pub(super) fn extended(index: usize, advance: i32, size: i32) -> Glyph {
    let i = index * 8;
    let (w, h) = (INTER[i + 6], INTER[i + 7]);
    Glyph {
        offset: 1536 * 8 + word(&INTER, i) as usize,
        advance,
        left: scale(INTER[i + 4] as i8 as i32, size),
        top: scale(INTER[i + 5] as i8 as i32, size),
        width: scale(w as i32, size),
        height: scale(h as i32, size),
        coverage: Coverage::Extended(w, h),
    }
}

pub(super) fn draw(
    c: &mut Canvas<'_>,
    glyph: &Glyph,
    left: i32,
    top: i32,
    bounds: Rect,
    color: Color,
) {
    match glyph.coverage {
        Coverage::Bitmap => {
            let factor = glyph.height / 16;
            let data = unpack(glyph.offset, glyph.width == 16 * factor);
            for y in bounds.y..bounds.bottom() {
                let row = ((y - top) / factor) as usize;
                let bits = u16::from_be_bytes([data[row], data[row + 16]]);
                for x in bounds.x..bounds.right() {
                    let col = (x - left) / factor;
                    if bits & (0x8000 >> col) != 0 {
                        c.pixel(x, y, color, 255);
                    }
                }
            }
        }
        Coverage::Extended(w, h) => {
            let (w, h) = (usize::from(w), usize::from(h));
            let sample = |i: usize| {
                let mask = INTER[glyph.offset + i / 2];
                u32::from(((mask >> (4 * (i & 1))) & 15) * 17)
            };
            for y in bounds.y..bounds.bottom() {
                let (y0, y1, fy) = coordinate(y - top, h, glyph.height);
                for x in bounds.x..bounds.right() {
                    let (x0, x1, fx) = coordinate(x - left, w, glyph.width);
                    let row = |i| sample(i * w + x0) * (256 - fx) + sample(i * w + x1) * fx;
                    let alpha = ((row(y0) * (256 - fy) + row(y1) * fy + 32768) >> 16) as u8;
                    if alpha != 0 {
                        c.pixel(x, y, color, alpha);
                    }
                }
            }
        }
        Coverage::Primary | Coverage::Packed => unreachable!(),
    }
}

fn coordinate(index: i32, source: usize, display: i32) -> (usize, usize, u32) {
    let u = ((2 * index + 1) * source as i32 * 128 / display - 128).max(0) as usize;
    (
        (u / 256).min(source - 1),
        (u / 256 + 1).min(source - 1),
        (u & 255) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{
        type_metrics::{face, Face},
        Font,
    };

    #[test]
    fn each_packed_glyph_matches_its_source() {
        let mut raw = include_bytes!("../../../assets/generated/unicode.raw").as_slice();
        for index in 0..COUNT {
            let size = usize::from(raw[0]);
            assert_eq!(
                unpack(index, size == 32)[..size],
                raw[1..size + 1],
                "index {index}"
            );
            raw = &raw[size + 1..];
        }
        assert!(raw.is_empty());
    }

    #[test]
    fn metrics_and_ink_agree_on_clipped_multilingual_labels() {
        for ch in ['α', 'ő', 'ł', 'Ж', 'ї', 'ệ'] {
            assert!(matches!(face(ch, 14), Face::Extended { .. }));
        }
        for ch in ['語', '한', '日', '字', 'あ'] {
            assert!(matches!(face(ch, 14), Face::Bitmap { advance: 1024, .. }));
        }
        let mut full = [0u32; 320 * 48];
        let mut tiles = full;
        let message = "Español  日本語  中文  한국어  Čeština  Киев";
        for f in [Font::Small, Font::Medium, Font::Large, Font::Hero] {
            let view = Rect::new(0, 0, 320, 48);
            Canvas::new(&mut full, 320, 48, view).text(-14, 2, message, f, 0xffffff);
            for x in (0..320).step_by(13) {
                Canvas::new(&mut tiles, 320, 48, Rect::new(x, 0, 13, 48))
                    .text(-14, 2, message, f, 0xffffff);
            }
            assert!(full == tiles);
        }
    }
}
