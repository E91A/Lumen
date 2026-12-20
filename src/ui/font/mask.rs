use super::{Canvas, Color, Coverage, Glyph, Rect, ATLAS};
use crate::ui::blend;

#[inline]
fn paint(row: &mut [Color], mask: &[u8], color: Color) {
    for (pixel, &alpha) in row.iter_mut().zip(mask) {
        if alpha != 0 {
            *pixel = blend(*pixel, color, alpha);
        }
    }
}

fn packed(row: &mut [Color], mut data: &[u8], start: usize, color: Color) {
    let end = start + row.len();
    let mut x = 0;
    while x < end {
        let token = data[0];
        data = &data[1..];
        let literal = token < 128;
        let count = usize::from(if literal { token } else { token & 63 }) + 1;
        let next = x + count;
        if next > start {
            let first = x.max(start);
            let target = &mut row[first - start..next.min(end) - start];
            if literal {
                paint(target, &data[first - x..count], color);
            } else if token >= 192 {
                target.fill(color);
            }
        }
        if literal {
            data = &data[count..];
        }
        x = next;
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
    let start = (bounds.x - left) as usize;
    let skip = (bounds.y - top) as usize;
    let width = bounds.w as usize;
    let mut data = &ATLAS[glyph.offset..];
    let encoded = matches!(glyph.coverage, Coverage::Packed);
    if encoded {
        for _ in 0..skip {
            data = &data[1 + data[0] as usize..];
        }
    } else {
        data = &data[skip * glyph.width as usize..];
    }
    for y in bounds.y..bounds.bottom() {
        let index = y as usize * c.stride + bounds.x as usize;
        let row = &mut c.pixels[index..index + width];
        if encoded {
            let (line, rest) = data.split_at(1 + data[0] as usize);
            packed(row, &line[1..], start, color);
            data = rest;
        } else {
            paint(row, &data[start..start + width], color);
            data = &data[glyph.width as usize..];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_runs_match_uncompressed_pixels() {
        let data = [129, 2, 1, 50, 183, 197, 128, 0, 27];
        let raw = [0, 0, 1, 50, 183, 255, 255, 255, 255, 255, 255, 0, 27];
        let mut reference = [0x235216; 13];
        paint(&mut reference, &raw, 0xa68013);
        for start in 0..13 {
            for end in start + 1..=13 {
                let mut row = [0x235216; 13];
                packed(&mut row[start..end], &data, start, 0xa68013);
                assert_eq!(row[start..end], reference[start..end]);
            }
        }
    }
}
