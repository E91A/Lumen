use super::Rect;

pub type Color = u32;

#[inline]
pub fn blend(bg: Color, fg: Color, a: u8) -> Color {
    if a == 255 {
        return fg;
    }
    if a == 0 {
        return bg;
    }
    let n = a as u32;
    let rb = ((bg & 0x00ff00ff) * (256 - n) + (fg & 0x00ff00ff) * n) >> 8;
    let g = ((bg & 0x0000ff00) * (256 - n) + (fg & 0x0000ff00) * n) >> 8;
    (rb & 0x00ff00ff) | (g & 0x0000ff00)
}

pub struct Canvas<'a> {
    pub(super) pixels: &'a mut [Color],
    pub(super) stride: usize,
    pub(super) clip: Rect,
}

impl<'a> Canvas<'a> {
    pub fn new(pixels: &'a mut [Color], width: usize, height: usize, damage: Rect) -> Self {
        assert_eq!(pixels.len(), width * height);
        let clip = damage.intersect(Rect::new(0, 0, width as i32, height as i32));
        Self {
            pixels,
            stride: width,
            clip,
        }
    }

    pub(crate) fn damage(&self) -> Rect {
        self.clip
    }

    pub(crate) fn suspend(&mut self) {
        self.clip = Rect::default();
    }

    pub(crate) fn resume(&mut self, clip: Rect) {
        self.clip = clip.intersect(Rect::new(
            0,
            0,
            self.stride as i32,
            (self.pixels.len() / self.stride) as i32,
        ));
    }

    pub fn clipped(&mut self, rect: Rect, paint: impl FnOnce(&mut Self)) {
        let old = self.clip;
        self.clip = rect.intersect(old);
        if !self.clip.empty() {
            paint(self);
        }
        self.clip = old;
    }

    pub fn visible(&self, r: Rect) -> bool {
        !self.clip.intersect(r).empty()
    }

    pub fn fill(&mut self, rect: Rect, c: Color) {
        self.tint(rect, c, 255);
    }

    pub fn tint(&mut self, rect: Rect, c: Color, alpha: u8) {
        let r = self.clip.intersect(rect);
        if r.empty() {
            return;
        }
        for y in r.y..r.bottom() {
            let start = y as usize * self.stride + r.x as usize;
            let row = &mut self.pixels[start..start + r.w as usize];
            if alpha == 255 {
                row.fill(c);
            } else {
                for pixel in row {
                    *pixel = blend(*pixel, c, alpha);
                }
            }
        }
    }

    pub fn round(&mut self, r: Rect, radius: i32, c: Color) {
        self.glass(r, radius, c, 255);
    }

    pub fn dot(&mut self, x: i32, y: i32, r: i32, c: Color) {
        self.round(Rect::new(x - r, y - r, 2 * r, 2 * r), r, c);
    }

    pub fn border(&mut self, rect: Rect, radius: i32, stroke: Color, fill: Color) {
        if !self.visible(rect) {
            return;
        }
        let edge = radius.max(1);

        if rect.w > 96 && rect.h > 2 * edge + 48 && rect.w > 2 * edge {
            self.clipped(rect.at(0, 0, rect.w, edge), |c| {
                c.round(rect, radius, stroke)
            });
            self.clipped(rect.at(0, rect.h - edge, rect.w, edge), |c| {
                c.round(rect, radius, stroke)
            });
            self.fill(rect.at(0, edge, 1, rect.h - edge * 2), stroke);
            self.fill(rect.at(rect.w - 1, edge, 1, rect.h - edge * 2), stroke);
        } else {
            self.round(rect, radius, stroke);
        }
        self.round(rect.inset(1), (radius - 1).max(0), fill);
    }

    pub fn glass(&mut self, r: Rect, radius: i32, c: Color, alpha: u8) {
        if r.empty() || !self.visible(r) {
            return;
        }
        let k = radius.min(r.w / 2).min(r.h / 2).max(0);
        let visible = r.intersect(self.clip);
        if (visible.y >= r.y + k && visible.bottom() <= r.bottom() - k)
            || (visible.x >= r.x + k && visible.right() <= r.right() - k)
        {
            self.tint(visible, c, alpha);
            return;
        }
        self.tint(r.at(0, k, r.w, r.h - 2 * k), c, alpha);
        self.tint(r.at(k, 0, r.w - 2 * k, k), c, alpha);
        self.tint(r.at(k, r.h - k, r.w - 2 * k, k), c, alpha);
        for oy in 0..k {
            let y = 2 * (k - oy) - 1;
            for ox in 0..k {
                let x = 2 * (k - ox) - 1;

                let a = (((2 * k + 1) * (2 * k + 1) - x * x - y * y) * 255 / (8 * k)).clamp(0, 255);
                if a == 0 {
                    continue;
                }
                let a = ((a * alpha as i32 + 127) / 255) as u8;
                for py in [r.y + oy, r.bottom() - 1 - oy] {
                    for px in [r.x + ox, r.right() - 1 - ox] {
                        self.pixel(px, py, c, a);
                    }
                }
            }
        }
    }

    pub fn outline(&mut self, r: Rect, radius: i32, width: i32, color: Color, alpha: u8) {
        if r.empty() || !self.visible(r) || width <= 0 || alpha == 0 {
            return;
        }
        let k = radius.clamp(0, 64).min(r.w / 2).min(r.h / 2);
        if r.w <= 2 * width || r.h <= 2 * width {
            self.glass(r, k, color, alpha);
            return;
        }
        let edge = k.max(width);
        self.tint(r.at(edge, 0, r.w - 2 * edge, width), color, alpha);
        self.tint(r.at(edge, r.h - width, r.w - 2 * edge, width), color, alpha);
        self.tint(r.at(0, edge, width, r.h - 2 * edge), color, alpha);
        self.tint(r.at(r.w - width, edge, width, r.h - 2 * edge), color, alpha);
        let coverage = |x: i32, y: i32, radius: i32| {
            if radius == 0 || x >= radius || y >= radius {
                return 255;
            }
            let dx = 2 * (radius - x) - 1;
            let dy = 2 * (radius - y) - 1;
            (((2 * radius + 1).pow(2) - dx * dx - dy * dy) * 255 / (8 * radius)).clamp(0, 255)
        };
        for y in 0..edge {
            for x in 0..edge {
                let outer = coverage(x, y, k);
                let inner = if x >= width && y >= width {
                    coverage(x - width, y - width, (k - width).max(0))
                } else {
                    0
                };
                let a = ((outer - inner).max(0) * i32::from(alpha) + 127) / 255;
                if a == 0 {
                    continue;
                }
                for px in [r.x + x, r.right() - 1 - x] {
                    for py in [r.y + y, r.bottom() - 1 - y] {
                        self.pixel(px, py, color, a as u8);
                    }
                }
            }
        }
    }

    pub fn shadow(&mut self, r: Rect, radius: i32) {
        let shifted = r.move_by(0, 7);
        let area = shifted.inset(-26).intersect(self.clip);
        if area.empty() {
            return;
        }
        let core = shifted.inset(radius);
        for y in area.y..area.bottom() {
            let dy = (core.y - y).max(y - core.bottom()).max(0);
            let left = if core.w > 0 { core.x } else { area.right() };
            let right = if core.w > 0 {
                core.right()
            } else {
                area.right()
            };
            for (from, to) in [
                (area.x, left.min(area.right())),
                (right.max(area.x), area.right()),
            ] {
                for x in from..to {
                    let dx = (core.x - x).max(x - core.right()).max(0);
                    let d = (dx * dx + dy * dy - radius * radius).max(0);
                    let w = (1450 - d).clamp(0, 1450);
                    if w > 0 {
                        self.pixel(x, y, 0x080d26, (w * w * 70 / 2102500) as u8);
                    }
                }
            }
            if dy >= radius || y >= r.bottom() {
                let d = (dy * dy - radius * radius).max(0);
                let w = (1450 - d).clamp(0, 1450);
                let alpha = (w * w * 70 / 2102500) as u8;
                if alpha != 0 {
                    self.tint(Rect::new(core.x, y, core.w, 1), 0x080d26, alpha);
                }
            }
        }
    }

    #[inline]
    pub(super) fn pixel(&mut self, x: i32, y: i32, c: Color, a: u8) {
        if !self.clip.contains(super::Point::new(x, y)) {
            return;
        }
        let i = y as usize * self.stride + x as usize;
        self.pixels[i] = blend(self.pixels[i], c, a);
    }
}
