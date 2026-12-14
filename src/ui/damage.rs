use super::Rect;

const LIMIT: usize = 8;
const SETUP_PIXELS: u64 = 512;

#[derive(Default, Debug)]
pub struct Damage {
    boxes: [Rect; LIMIT],
    len: usize,
}

impl From<Rect> for Damage {
    fn from(rect: Rect) -> Self {
        let mut damage = Self::default();
        damage.add(rect);
        damage
    }
}

impl Damage {
    pub fn rectangles(&self) -> &[Rect] {
        &self.boxes[..self.len]
    }

    pub fn empty(&self) -> bool {
        self.len == 0
    }

    pub fn pixels(&self) -> u64 {
        self.rectangles().iter().map(|r| r.pixels()).sum()
    }

    pub fn add(&mut self, mut rect: Rect) {
        if rect.empty() {
            return;
        }
        let mut i = 0;
        while i < self.len {
            let prev = self.boxes[i];
            let both = prev.union(rect);
            if both == prev {
                return;
            }

            let work = prev.pixels() + rect.pixels();
            if both.pixels() <= work + work / 8 + SETUP_PIXELS {
                self.len -= 1;
                self.boxes[i] = self.boxes[self.len];
                rect = both;
                i = 0;
            } else {
                i += 1;
            }
        }
        if self.len == LIMIT {
            rect = self.rectangles().iter().copied().fold(rect, Rect::union);
            self.len = 0;
        }
        self.boxes[self.len] = rect;
        self.len += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Point;

    #[test]
    fn keeps_separate_text_and_footer_edits() {
        let mut damage = Damage::from(Rect::new(120, 40, 510, 25));
        damage.add(Rect::new(124, 40, 3, 5));
        damage.add(Rect::new(200, 595, 130, 23));
        assert_eq!(damage.rectangles().len(), 2);
        assert!(damage.pixels() < 16_000);
        damage.add(Rect::new(0, 0, 1024, 768));
        assert_eq!(damage.rectangles(), &[Rect::new(0, 0, 1024, 768)]);
    }

    #[test]
    fn overflow_and_overlaps_never_drop_pixels() {
        let mut expected = [[false; 512]; 128];
        let mut dirty = Damage::default();
        for n in 0..87 {
            let r = Rect::new((n * 149) % 491, (n * 31) % 110, (n + 4) % 20, 1 + n % 15);
            dirty.add(r);
            for y in r.y..r.bottom() {
                for x in r.x..r.right() {
                    expected[y as usize][x as usize] = true;
                }
            }
        }
        assert!(dirty.rectangles().len() <= LIMIT);
        for (y, row) in expected.iter().enumerate() {
            for (x, &set) in row.iter().enumerate() {
                if set {
                    let p = Point::new(x as i32, y as i32);
                    assert!(dirty.rectangles().iter().any(|r| r.contains(p)));
                }
            }
        }
    }
}
