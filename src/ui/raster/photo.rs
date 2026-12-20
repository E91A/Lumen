use super::{
    channels::{amount, join, mix, separate},
    Axis, Canvas, Rect, Scan,
};
use core::ops::Range;
use lumen_page_wire::{photo::IMAGE_EDGE, Photo};

const TILE: usize = IMAGE_EDGE / 2;

#[inline]
fn interpolate(left: u32, right: u32, weight: u16) -> u32 {
    join(mix(separate(left), separate(right), weight))
}

struct Rows {
    decoded: [u32; IMAGE_EDGE],
    scaled: [[u32; TILE]; 2],
}

impl Rows {
    fn load(
        &mut self,
        view: Photo,
        columns: Range<usize>,
        index: usize,
        scan: Scan,
        count: usize,
    ) -> Option<()> {
        view.row(index, &mut self.decoded[columns])?;
        let mut u = scan.axis.center(scan.left as usize);
        for pixel in &mut self.scaled[index & 1][..count] {
            let (sx, fx) = scan.axis.sample(u);
            *pixel = if fx == 0 {
                self.decoded[sx]
            } else {
                interpolate(self.decoded[sx], self.decoded[sx + 1], amount(fx))
            };
            u += scan.axis.step;
        }
        Some(())
    }

    fn draw(&self, pixels: &mut [u32], y: i32, scan: Scan, sy: usize, fy: u8) {
        let upper = &self.scaled[sy & 1][..pixels.len()];
        let lower = &self.scaled[(sy + 1) & 1][..pixels.len()];
        let factor = amount(fy);
        if scan.straight(y, pixels.len()) {
            if fy == 0 {
                pixels.copy_from_slice(upper);
            } else {
                for ((p, &a), &b) in pixels.iter_mut().zip(upper).zip(lower) {
                    *p = interpolate(a, b, factor);
                }
            }
        } else {
            scan.composite(pixels, y, |i, _| {
                if fy == 0 {
                    upper[i]
                } else {
                    interpolate(upper[i], lower[i], factor)
                }
            });
        }
    }
}

impl Canvas<'_> {
    pub(crate) fn photo(&mut self, rect: Rect, image: Photo<'_>, radius: u8) {
        let visible = rect.intersect(self.clip);
        if visible.empty() {
            return;
        }
        let [w, h] = image.dimensions();
        let x_axis = Axis::new(w, rect.w as usize);
        let y_axis = Axis::new(h, rect.h as usize);
        let mut rows = Rows {
            decoded: [0; IMAGE_EDGE],
            scaled: [[0; TILE]; 2],
        };
        for x in (visible.x..visible.right()).step_by(TILE) {
            let count = TILE.min((visible.right() - x) as usize);
            let scan = Scan::new(x_axis, x - rect.x, rect, radius);
            let (first, _) = x_axis.sample(x_axis.center(scan.left as usize));
            let (last, weight) = x_axis.sample(x_axis.center(scan.left as usize + count - 1));
            let columns = first..last + 1 + usize::from(weight != 0);
            let Some(view) = image.columns(columns.clone()) else {
                return;
            };
            let mut cached = [usize::MAX; 2];
            for y in visible.y..visible.bottom() {
                let (sy, fy) = y_axis.sample(y_axis.center((y - rect.y) as usize));
                for index in sy..=sy + usize::from(fy != 0) {
                    let slot = index & 1;
                    if cached[slot] != index {
                        if rows
                            .load(view, columns.clone(), index, scan, count)
                            .is_none()
                        {
                            return;
                        }
                        cached[slot] = index;
                    }
                }
                let line = y as usize * self.stride + x as usize;
                rows.draw(
                    &mut self.pixels[line..line + count],
                    y - rect.y,
                    scan,
                    sy,
                    fy,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_across_tiles_matches_the_uncompressed_reference() {
        let data = core::array::from_fn::<u8, 160, _>(|i| (i * 43 + 89) as u8);
        let photo = Photo::new([39, 8], [1, 0, 38, 7], 0, &data).unwrap();
        let mut source = std::vec::Vec::new();
        for y in 0..7 {
            let mut row = [0; 37];
            photo.row(y, &mut row).unwrap();
            for rgb in row {
                source.extend_from_slice(&((rgb << 8) | 255).to_be_bytes());
            }
        }
        let width = TILE * 2 + 19;
        let dst = Rect::new(-8, -2, width as i32, 23);
        let clip = Rect::new(1, 0, width as i32, 21);
        let mut expected = std::vec![0x4ab120; width * 21];
        let mut actual = expected.clone();
        Canvas::new(&mut expected, width, 21, clip).rgba(dst, 37, 7, &source, 11);
        Canvas::new(&mut actual, width, 21, clip).photo(dst, photo, 11);
        assert_eq!(expected, actual);
    }

    #[test]
    fn cropped_photo_matches_rgba_across_clipped_rows_at_fractional_scales() {
        let data = core::array::from_fn::<u8, 48, _>(|i| (i * 21 + 110) as u8);
        let image = Photo::new([10, 7], [1, 2, 9, 7], 70, &data).unwrap();
        let mut pixels = [0; 8 * 5 * 4];
        for y in 0..5 {
            let mut row = [0; 8];
            image.row(y, &mut row).unwrap();
            for (x, color) in row.into_iter().enumerate() {
                let at = (y * 8 + x) * 4;
                pixels[at..at + 4].copy_from_slice(&((color << 8) | 255).to_be_bytes());
            }
        }
        let bounds = Rect::new(0, 0, 29, 21);
        for dst in [
            Rect::new(-5, 2, 32, 19),
            Rect::new(2, 1, 4, 3),
            Rect::new(1, 2, 8, 5),
        ] {
            for radius in [0, 3, 64] {
                let mut expected = [0xabcdef; 29 * 21];
                let mut actual = expected;
                Canvas::new(&mut expected, 29, 21, bounds).rgba(dst, 8, 5, &pixels, radius);
                for y in (0..21).step_by(4) {
                    for x in (0..29).step_by(9) {
                        Canvas::new(&mut actual, 29, 21, Rect::new(x, y, 9, 4))
                            .photo(dst, image, radius);
                    }
                }
                assert_eq!(expected, actual);
            }
        }
    }
}
