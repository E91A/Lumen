use super::{blend, Canvas, Rect};
use lumen_page_wire::Shadow;

const TAIL: [u8; 49] = [
    128, 122, 115, 109, 103, 97, 91, 85, 79, 73, 68, 63, 58, 53, 49, 45, 41, 37, 33, 30, 27, 24,
    22, 19, 17, 15, 13, 12, 10, 9, 8, 7, 6, 5, 4, 4, 3, 3, 2, 2, 2, 1, 1, 1, 1, 1, 1, 0, 0,
];

struct Blur {
    tails: [u8; 72],
    reach: i32,
}

impl Blur {
    fn new(radius: u8) -> Self {
        let mut tails = [0; 72];
        let r = usize::from(radius.min(48));
        let reach = (3 * r).div_ceil(2);
        for (i, value) in tails[..reach].iter_mut().enumerate() {
            *value = TAIL[((2 * i + 1) * 16 + r / 2) / r];
        }
        Self {
            tails,
            reach: reach as i32,
        }
    }

    #[inline]
    fn integral(&self, x: i32) -> u32 {
        if x >= self.reach {
            256
        } else if x < -self.reach {
            0
        } else if x >= 0 {
            256 - u32::from(self.tails[x as usize])
        } else {
            u32::from(self.tails[(-x - 1) as usize])
        }
    }

    #[inline]
    fn span(&self, x: i32, start: i32, end: i32) -> u32 {
        self.integral(x - start) - self.integral(x - end)
    }
}

fn inset(rect: Rect, radius: i32, start: i32, end: i32) -> i32 {
    let edge = (start + end - 2 * rect.y).min(2 * rect.bottom() - start - end);
    let r = radius * 2;
    if edge >= r {
        return 0;
    }
    let chord = (r * r - (r - edge).pow(2)) as u32;
    radius - ((chord.isqrt() as i32 + 1) / 2)
}

#[derive(Clone, Copy, Default)]
struct Band {
    inset: i32,
    weight: u32,
}

struct Row {
    bands: [Band; 8],
    count: usize,
}

impl Row {
    fn new(blur: &Blur, rect: Rect, radius: i32, y: i32) -> Self {
        let mut row = Self {
            bands: [Band::default(); 8],
            count: 0,
        };
        let mut start = (y - blur.reach).max(rect.y);
        let limit = (y + blur.reach + 1).min(rect.bottom());
        let step = (limit - start + 7) / 8;
        while start < limit {
            let end = (start + step).min(limit);
            let weight = blur.span(y, start, end);
            if weight != 0 {
                let cut = inset(rect, radius, start, end);
                if row.count != 0 && row.bands[row.count - 1].inset == cut {
                    row.bands[row.count - 1].weight += weight;
                } else {
                    row.bands[row.count] = Band { inset: cut, weight };
                    row.count += 1;
                }
            }
            start = end;
        }
        row
    }

    fn coverage(&self, blur: &Blur, rect: Rect, x: i32) -> u32 {
        self.bands[..self.count]
            .iter()
            .map(|band| band.weight * blur.span(x, rect.x + band.inset, rect.right() - band.inset))
            .sum()
    }
}

impl Canvas<'_> {
    pub fn box_shadow(&mut self, r: Rect, shadow: Shadow) {
        let alpha = shadow.color >> 24;
        if r.empty() || alpha == 0 {
            return;
        }
        let spread = i32::from(shadow.spread);
        let [dx, dy] = shadow.offset.map(i32::from);
        let shape = r.move_by(dx, dy).inset(-spread);
        if shape.empty() {
            return;
        }
        let blur = Blur::new(shadow.blur);
        let area = self.clip.intersect(shape.inset(-blur.reach));
        if area.empty() {
            return;
        }
        let color = shadow.color & 0x00ff_ffff;
        let radius = i32::from(shadow.radius).min(r.w / 2).min(r.h / 2);
        let corner = if radius == 0 {
            0
        } else {
            (radius + spread).max(0).min(shape.w / 2).min(shape.h / 2)
        };
        let left = shape.x + corner + blur.reach;
        let right = (shape.right() - corner - blur.reach).max(left);
        for y in area.y..area.bottom() {
            let (start, end) = if y >= r.y && y < r.bottom() {
                let cut = inset(r, radius, y, y + 1);
                (r.x + cut, r.right() - cut)
            } else {
                (area.right(), area.right())
            };
            let mut bands = None;
            for (a, b) in [
                (area.x, start.min(area.right())),
                (area.x.max(end), area.right()),
            ] {
                if a >= b {
                    continue;
                }
                let lo = a.max(left);
                let hi = b.min(right);
                if lo < hi {
                    let opacity = (alpha * blur.span(y, shape.y, shape.bottom()) + 128) >> 8;
                    if opacity != 0 {
                        self.tint(Rect::new(lo, y, hi - lo, 1), color, opacity as u8);
                    }
                }
                for (from, to) in [(a, b.min(left)), (a.max(right), b)] {
                    if from >= to {
                        continue;
                    }
                    let row = bands.get_or_insert_with(|| Row::new(&blur, shape, corner, y));
                    let index = y as usize * self.stride;
                    let pixels = &mut self.pixels[index + from as usize..index + to as usize];
                    for (i, pixel) in pixels.iter_mut().enumerate() {
                        let amount = row.coverage(&blur, shape, from + i as i32);
                        let opacity = (alpha * amount + 32768) >> 16;
                        *pixel = blend(*pixel, color, opacity as u8);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    const WHITE: u32 = 0xffffff;
    const BASE: Shadow = Shadow {
        color: 0xff000000,
        radius: 0,
        offset: [0, 0],
        blur: 6,
        spread: 0,
    };

    #[test]
    fn translucent_border_box_keeps_its_interior_clear() {
        let mut pixels = vec![WHITE; 64 * 64];
        let mut surface = Canvas::new(&mut pixels, 64, 64, Rect::new(0, 0, 64, 64));
        surface.box_shadow(Rect::new(12, 12, 40, 40), BASE);
        let row = &pixels[32 * 64..33 * 64];
        assert_eq!(row[2], WHITE);
        assert!(row[3..12].windows(2).all(|v| v[1] <= v[0]));
        assert!((135..=155).contains(&(row[11] & 255)));
        assert!(row[12..52].iter().all(|v| *v == WHITE));
        assert_eq!(row[11], row[52]);
        assert!(pixels[11 * 64 + 11] > row[11]);
    }

    #[test]
    fn clipped_shifted_shadows_match_a_single_complete_draw() {
        let mut full = vec![WHITE; 78 * 52];
        let mut tiled = full.clone();
        let tile = Rect::new(14, 17, 61, 29);
        for (dx, dy, radius, blur, spread) in [
            (-7, 6, 9, 0, 2),
            (1, -3, 5, 5, -2),
            (-4, 3, 64, 48, 32),
            (8, 2, 1, 24, -32),
        ] {
            let s = Shadow {
                offset: [dx, dy],
                radius,
                blur,
                spread,
                ..BASE
            };
            let r = Rect::new(21, 12, 42, 26);
            full.fill(WHITE);
            tiled.fill(WHITE);
            Canvas::new(&mut full, 78, 52, Rect::new(0, 0, 78, 52)).box_shadow(r, s);
            Canvas::new(&mut tiled, 78, 52, tile).box_shadow(r, s);
            for (i, &color) in tiled.iter().enumerate() {
                let p = super::super::Point::new(i as i32 % 78, i as i32 / 78);
                assert_eq!(color, if tile.contains(p) { full[i] } else { WHITE });
            }
        }
    }
}
