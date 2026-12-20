use super::{
    channels::{amount, join, mix, reduce, separate},
    Canvas, Rect, Scan,
};
use core::ops::Range;

const TILE: usize = 128;

#[derive(Clone, Copy, Default)]
struct Pair {
    left_color: u64,
    right_color: u64,
    left_background: u16,
    right_background: u16,
    weight: u16,
    preserve_high: u8,
}

impl Pair {
    fn new(bytes: &[u8], at: usize, weight: u8) -> Self {
        let color = |i| {
            let rgb = u32::from_be_bytes([0, bytes[i], bytes[i + 1], bytes[i + 2]]);
            let alpha = amount(bytes[i + 3]);
            (separate(rgb) * u64::from(alpha), 256 - alpha)
        };
        let (left_color, left_background) = color(at);
        let (right_color, right_background) = if weight == 0 {
            (left_color, left_background)
        } else {
            color(at + 4)
        };
        let preserve_high =
            if weight == 0 && left_background == 256 || weight == 255 && right_background == 256 {
                255
            } else {
                0
            };
        Self {
            left_color,
            right_color,
            left_background,
            right_background,
            weight: amount(weight),
            preserve_high,
        }
    }

    fn opaque(self) -> bool {
        self.left_background == 0 && self.right_background == 0
    }

    #[inline]
    fn shade(self, bg: u32) -> u32 {
        let base = separate(bg);
        let left = reduce(base * u64::from(self.left_background) + self.left_color);
        let right = reduce(base * u64::from(self.right_background) + self.right_color);
        join(mix(left, right, self.weight)) | bg & (u32::from(self.preserve_high) << 24)
    }
}

pub(super) fn column(pixels: &mut [u32], bytes: &[u8], row: usize, weight: u8) {
    let pair = Pair::new(bytes, row, weight);
    if pair.opaque() {
        pixels.fill(pair.shade(0));
    } else {
        for pixel in pixels {
            *pixel = pair.shade(*pixel);
        }
    }
}

pub(super) fn rows(
    canvas: &mut Canvas,
    scan: Scan,
    top: i32,
    visible: Rect,
    bytes: &[u8],
) -> Range<i32> {
    let mut rows = visible.y..visible.bottom();
    if !scan.straight(0, visible.w as usize) {
        rows.start = rows.start.max(top + scan.radius);
        rows.end = rows.end.min(top + scan.height - scan.radius);
    }
    if rows.end - rows.start < 4 {
        return 0..0;
    }
    let stride = canvas.stride;
    let mut u = scan.axis.center(scan.left as usize);
    let mut tile = [Pair::default(); TILE];
    for x in (visible.x..visible.right()).step_by(TILE) {
        let count = TILE.min((visible.right() - x) as usize);
        let mut opaque = true;
        for pair in &mut tile[..count] {
            let (index, weight) = scan.axis.sample(u);
            *pair = Pair::new(bytes, index * 4, weight);
            opaque &= pair.opaque();
            u += scan.axis.step;
        }
        let start = rows.start as usize * stride + x as usize;
        for y in rows.clone() {
            let line = y as usize * stride + x as usize;
            if opaque && line != start {
                canvas.pixels.copy_within(start..start + count, line);
            } else {
                let pixels = &mut canvas.pixels[line..line + count];
                for (pixel, pair) in pixels.iter_mut().zip(&tile) {
                    *pixel = pair.shade(*pixel);
                }
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::raster::horizontal;

    #[test]
    fn precomputed_weights_match_two_source_over_operations_then_interpolation() {
        for alpha in 0..=u8::MAX {
            let other = alpha.wrapping_mul(71).wrapping_add(15);
            let bytes = [54, 222, 29, alpha, 251, 8, 193, other];
            for weight in 0..=u8::MAX {
                let pair = Pair::new(&bytes, 0, weight);
                for bg in [0, 0x7f4e3a9c, 0xffffff, u32::MAX] {
                    let expected = horizontal(&bytes, 0, weight, bg);
                    assert_eq!(
                        pair.shade(bg),
                        expected,
                        "{alpha}, {other}, {weight}, {bg:x}"
                    );
                }
            }
        }
    }

    #[test]
    fn tiled_repaint_matches_each_sample_across_the_last_partial_tile() {
        let bytes = [255, 0, 100, 255, 52, 200, 125, 255, 66, 122, 18, 245];
        let width = TILE * 5 + 13;
        let mut pixels =
            core::array::from_fn::<u32, { (TILE * 5 + 13) * 5 }, _>(|i| i as u32 * 283);
        let mut expected = pixels;
        let visible = Rect::new(4, 1, width as i32 - 6, 4);
        let bounds = Rect::new(-8, -9, width as i32 + 13, 30);
        let axis = super::super::Axis::new(3, bounds.w as usize);
        for y in visible.y..visible.bottom() {
            for x in visible.x..visible.right() {
                let (index, weight) = axis.sample(axis.center((x - bounds.x) as usize));
                let pixel = &mut expected[y as usize * width + x as usize];
                *pixel = horizontal(&bytes, index * 4, weight, *pixel);
            }
        }
        Canvas::new(&mut pixels, width, 5, visible).rgba(bounds, 3, 1, &bytes, 11);
        assert_eq!(pixels, expected);
    }
}
