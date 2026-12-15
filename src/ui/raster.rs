use super::{blend, Canvas, Rect};

const UNIT: u64 = 1 << 24;

#[derive(Clone, Copy)]
struct Axis {
    step: u64,
    last: u64,
}

impl Axis {
    fn new(source: usize, target: usize) -> Self {
        Self {
            step: (source as u64 * UNIT + target as u64 / 2) / target as u64,
            last: (source - 1) as u64 * UNIT,
        }
    }

    fn center(self, offset: usize) -> u64 {
        self.step * offset as u64 + self.step / 2
    }

    fn sample(self, center: u64) -> (usize, u8) {
        let position = center.saturating_sub(UNIT / 2).min(self.last);
        let rounded = (position + (1 << 15)) >> 16;
        ((rounded >> 8) as usize, rounded as u8)
    }
}

#[inline]
fn over(bytes: &[u8], at: usize, bg: u32) -> u32 {
    let color = u32::from_be_bytes([0, bytes[at], bytes[at + 1], bytes[at + 2]]);
    blend(bg, color, bytes[at + 3])
}

#[inline]
fn horizontal(bytes: &[u8], at: usize, weight: u8, bg: u32) -> u32 {
    let left = over(bytes, at, bg);
    if weight == 0 {
        left
    } else {
        blend(left, over(bytes, at + 4, bg), weight)
    }
}

impl Canvas<'_> {
    pub(crate) fn rgba(&mut self, rect: Rect, width: u16, height: u16, bytes: &[u8]) {
        let visible = rect.intersect(self.clip);
        if visible.empty() || !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
            return;
        }
        let (w, h) = (usize::from(width), usize::from(height));
        if bytes.len() != w * h * 4 {
            return;
        }
        let (dw, dh) = (rect.w as usize, rect.h as usize);

        let x_axis = Axis::new(w, dw);
        let y_axis = Axis::new(h, dh);
        let start = x_axis.center((visible.x - rect.x) as usize);
        for y in visible.y..visible.bottom() {
            let (sy, fy) = y_axis.sample(y_axis.center((y - rect.y) as usize));
            let row = sy * w * 4;
            let line = y as usize * self.stride + visible.x as usize;
            let mut u = start;
            for pixel in &mut self.pixels[line..line + visible.w as usize] {
                let (sx, fx) = x_axis.sample(u);
                let at = row + sx * 4;
                let top = horizontal(bytes, at, fx, *pixel);
                *pixel = if fy == 0 {
                    top
                } else {
                    blend(top, horizontal(bytes, at + w * 4, fx, *pixel), fy)
                };
                u += x_axis.step;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_interpolates_over_the_destination_without_color_bleed() {
        let source = [255, 0, 0, 255, 0, 0, 255, 0];
        let bounds = Rect::new(0, 0, 3, 1);
        let mut pixels = [0x00ff00; 3];
        Canvas::new(&mut pixels, 3, 1, bounds).rgba(bounds, 2, 1, &source);
        assert_eq!(pixels, [0xff0000, 0x7f7f00, 0x00ff00]);
    }

    #[test]
    fn sample_neighbors_stay_inside_the_raster_at_extreme_scales() {
        for source in [1, 2, 3, 127, 2048] {
            for target in [1, 2, 3, 99, 2048, 8192, 65535] {
                let axis = Axis::new(source, target);
                for i in 0..target {
                    let (base, weight) = axis.sample(axis.center(i));
                    assert!(base + usize::from(weight != 0) < source);
                    if source == target {
                        assert_eq!((base, weight), (i, 0));
                    }
                }
            }
        }
    }

    #[test]
    fn clipped_and_full_composites_match_at_fractional_scale() {
        let src = [
            252, 0, 0, 255, 0, 250, 0, 0, 0, 0, 248, 128, 200, 210, 220, 255,
        ];
        let bounds = Rect::new(0, 0, 11, 7);
        let destination = Rect::new(-1, -2, 11, 8);
        let mut full = [0xabcdef; 77];
        let mut pieces = full;
        Canvas::new(&mut full, 11, 7, bounds).rgba(destination, 2, 2, &src);
        for x in 0..11 {
            Canvas::new(&mut pieces, 11, 7, Rect::new(x, 0, 1, 7)).rgba(destination, 2, 2, &src);
        }
        assert_eq!(pieces, full);
        let blue = blend(0xabcdef, 248, 128);
        assert_eq!(full[0], blend(0xfc0000, blue, 32));
        assert_eq!(full[8], blend(0xabcdef, 0xc8d2dc, 32));
        assert_eq!(full[33], blend(0xfc0000, blue, 224));
        assert_eq!(full[54], 0xabcdef);
        assert_eq!(full[64], 0xc8d2dc);
        let mut canvas = Canvas::new(&mut pieces, 11, 7, bounds);
        for (w, h) in [(0, 2), (2, 0), (2, 7), (u16::MAX, 10)] {
            canvas.rgba(destination, w, h, &src);
        }
        assert_eq!(pieces, full);
    }
}
