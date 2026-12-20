use super::{blend, Canvas, Rect};
mod channels;
mod photo;
mod strip;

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

#[derive(Clone, Copy)]
struct Scan {
    axis: Axis,
    left: i32,
    width: i32,
    height: i32,
    radius: i32,
}

impl Scan {
    fn new(axis: Axis, left: i32, rect: Rect, radius: u8) -> Self {
        Self {
            axis,
            left,
            width: rect.w,
            height: rect.h,
            radius: i32::from(radius).min(rect.w.min(rect.h) / 2),
        }
    }

    #[inline]
    fn straight(self, y: i32, columns: usize) -> bool {
        y.min(self.height - y - 1) >= self.radius
            || (self.left >= self.radius && self.left + columns as i32 <= self.width - self.radius)
    }

    #[inline]
    fn paint(self, pixels: &mut [u32], y: i32, shade: impl Fn(usize, u8, u32) -> u32) {
        let start = self.axis.center(self.left as usize);
        self.composite(pixels, y, |i, bg| {
            let (sx, fx) = self.axis.sample(start + i as u64 * self.axis.step);
            shade(sx, fx, bg)
        });
    }

    #[inline]
    fn composite(self, pixels: &mut [u32], y: i32, shade: impl Fn(usize, u32) -> u32) {
        let edge = y.min(self.height - y - 1);
        let radius = self.radius;
        if self.straight(y, pixels.len()) {
            for (i, pixel) in pixels.iter_mut().enumerate() {
                *pixel = shade(i, *pixel);
            }
            return;
        }
        let dy = 2 * (radius - edge) - 1;
        let limit = 4 * radius * radius - dy * dy;
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let x = self.left + i as i32;
            let inset = x.min(self.width - x - 1);
            let coverage = if inset >= radius {
                255
            } else {
                let dx = 2 * (radius - inset) - 1;
                (128 + (limit - dx * dx) * 32 / radius).clamp(0, 255) as u8
            };
            if coverage != 0 {
                let color = shade(i, *pixel);
                *pixel = if coverage == 255 {
                    color
                } else {
                    blend(*pixel, color, coverage)
                };
            }
        }
    }
}

impl Canvas<'_> {
    pub(crate) fn rgba(&mut self, rect: Rect, width: u16, height: u16, bytes: &[u8], radius: u8) {
        let visible = rect.intersect(self.clip);
        if visible.empty() || !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
            return;
        }
        let (w, h) = (usize::from(width), usize::from(height));
        if bytes.len() != w * h * 4 {
            return;
        }
        let (dw, dh) = (rect.w as usize, rect.h as usize);

        if radius == 0 && (w, h) == (dw, dh) {
            let offset = (visible.x - rect.x) as usize;
            let columns = visible.w as usize;
            for y in visible.y..visible.bottom() {
                let start = ((y - rect.y) as usize * w + offset) * 4;
                let input = &bytes[start..start + columns * 4];
                let line = y as usize * self.stride + visible.x as usize;
                for (src, dst) in input
                    .chunks_exact(4)
                    .zip(&mut self.pixels[line..line + columns])
                {
                    *dst = over(src, 0, *dst);
                }
            }
            return;
        }
        let x_axis = Axis::new(w, dw);
        let y_axis = Axis::new(h, dh);
        let scan = Scan::new(x_axis, visible.x - rect.x, rect, radius);
        let filled = if h == 1 && w > 1 {
            strip::rows(self, scan, rect.y, visible, bytes)
        } else {
            0..0
        };
        let columns = visible.w as usize;
        for y in visible.y..visible.bottom() {
            let dy = y - rect.y;
            let line = y as usize * self.stride + visible.x as usize;
            if filled.contains(&y) {
                continue;
            }
            let (sy, fy) = y_axis.sample(y_axis.center(dy as usize));
            let row = sy * w * 4;
            let pixels = &mut self.pixels[line..line + columns];
            if w == 1 && scan.straight(dy, columns) {
                strip::column(pixels, bytes, row, fy);
                continue;
            }
            scan.paint(pixels, dy, |sx, fx, bg| {
                let at = row + sx * 4;
                let top = horizontal(bytes, at, fx, bg);
                if fy == 0 {
                    top
                } else {
                    blend(top, horizontal(bytes, at + w * 4, fx, bg), fy)
                }
            });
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
        Canvas::new(&mut pixels, 3, 1, bounds).rgba(bounds, 2, 1, &source, 0);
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
    fn rounded_images_preserve_the_background_and_subpixel_edges() {
        let bounds = Rect::new(0, 0, 16, 16);
        let mut pixels = [0; 256];
        let white = [255; 4];
        Canvas::new(&mut pixels, 16, 16, bounds).rgba(bounds, 1, 1, &white, 64);
        assert_eq!(pixels[0], 0);
        assert_eq!(pixels[255], 0);
        assert_eq!(pixels[128 + 8], 0xffffff);
        assert!(pixels.iter().any(|&p| p > 0 && p < 0xffffff));
        for x in 0..16 {
            for y in 0..16 {
                assert_eq!(pixels[y * 16 + x], pixels[(15 - x) * 16 + y]);
            }
        }
    }

    #[test]
    fn horizontal_strips_preserve_different_rows_behind_translucent_pixels() {
        let bounds = Rect::new(0, 0, 57, 17);
        let dst = Rect::new(-1, -3, 54, 19);
        for alpha in [0, 123, 255] {
            let strip = [99, 18, 30, 255, 68, 34, 17, alpha, 102, 91, 4, 255];
            let mut expanded = [0; 19 * 12];
            for row in expanded.chunks_exact_mut(12) {
                row.copy_from_slice(&strip);
            }
            for radius in [0, 5, 64] {
                let mut expected = core::array::from_fn::<u32, { 57 * 17 }, _>(|i| {
                    (31771 * i as u32) & 0x00ffffff
                });
                let mut actual = expected;
                Canvas::new(&mut expected, 57, 17, bounds).rgba(dst, 3, 19, &expanded, radius);
                for y in (0..17).step_by(7) {
                    for x in (0..57).step_by(5) {
                        Canvas::new(&mut actual, 57, 17, Rect::new(x, y, 5, 7))
                            .rgba(dst, 3, 1, &strip, radius);
                    }
                }
                assert_eq!(expected, actual);
            }
        }
    }

    #[test]
    fn rounded_vertical_strips_match_full_textures_with_partial_repaints() {
        let strip = [
            [80, 90, 100, 255],
            [6, 125, 23, 255],
            [80, 32, 54, 72],
            [18, 19, 20, 0],
            [240, 120, 25, 0],
            [221, 12, 8, 255],
        ];
        let bounds = Rect::new(0, 0, 39, 43);
        for dst in [bounds, Rect::new(-8, -3, 41, 47), Rect::new(5, 6, 23, 31)] {
            let mut expanded = [0; 41 * 6 * 4];
            let size = dst.w as usize * 6 * 4;
            for (i, dst_pixel) in expanded[..size].chunks_exact_mut(4).enumerate() {
                dst_pixel.copy_from_slice(&strip[i / dst.w as usize]);
            }
            for radius in [0, 4, 64] {
                let mut expected = core::array::from_fn::<u32, { 39 * 43 }, _>(|i| {
                    (31771 * i as u32) & 0x00ffffff
                });
                let mut actual = expected;
                Canvas::new(&mut expected, 39, 43, bounds).rgba(
                    dst,
                    dst.w as u16,
                    6,
                    &expanded[..size],
                    radius,
                );
                for y in (0..43).step_by(7) {
                    for x in (0..39).step_by(5) {
                        Canvas::new(&mut actual, 39, 43, Rect::new(x, y, 5, 7)).rgba(
                            dst,
                            1,
                            6,
                            strip.as_flattened(),
                            radius,
                        );
                    }
                }
                assert_eq!(expected, actual);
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
        Canvas::new(&mut full, 11, 7, bounds).rgba(destination, 2, 2, &src, 0);
        for x in 0..11 {
            Canvas::new(&mut pieces, 11, 7, Rect::new(x, 0, 1, 7)).rgba(destination, 2, 2, &src, 0);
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
            canvas.rgba(destination, w, h, &src, 0);
        }
        assert_eq!(pieces, full);
    }
}
