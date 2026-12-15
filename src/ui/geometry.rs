#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(self) -> i32 {
        self.y + self.h
    }

    pub fn center(self) -> Point {
        Point::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub fn pixels(self) -> u64 {
        self.w.max(0) as u64 * self.h.max(0) as u64
    }

    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }

    pub fn move_by(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub fn inset(self, d: i32) -> Self {
        Self::new(self.x + d, self.y + d, self.w - 2 * d, self.h - 2 * d)
    }

    pub fn at(self, x: i32, y: i32, w: i32, h: i32) -> Self {
        Self::new(self.x + x, self.y + y, w, h)
    }

    pub fn intersect(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self::new(
            x,
            y,
            (self.right().min(other.right()) - x).max(0),
            (self.bottom().min(other.bottom()) - y).max(0),
        )
    }

    pub fn outside(self, cover: Self) -> impl Iterator<Item = Self> {
        let cut = self.intersect(cover);
        let empty = Self::default();
        let parts = if cut.empty() {
            [self, empty, empty, empty]
        } else {
            [
                Self::new(self.x, self.y, self.w, cut.y - self.y),
                Self::new(self.x, cut.bottom(), self.w, self.bottom() - cut.bottom()),
                Self::new(self.x, cut.y, cut.x - self.x, cut.h),
                Self::new(cut.right(), cut.y, self.right() - cut.right(), cut.h),
            ]
        };
        parts.into_iter().filter(|r| !r.empty())
    }

    pub fn union(self, other: Self) -> Self {
        if self.empty() {
            return other;
        }
        if other.empty() {
            return self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtraction_only_paints_each_uncovered_pixel_once() {
        let area = Rect::new(0, 0, 9, 7);
        for y in -6..12 {
            for x in -12..12 {
                for w in [0, 2, 7, 18] {
                    let cover = Rect::new(x, y, w, 8);
                    let parts = area.outside(cover).collect::<std::vec::Vec<_>>();
                    for row in 0..7 {
                        for col in 0..9 {
                            let p = Point::new(col, row);
                            assert_eq!(
                                parts.iter().filter(|r| r.contains(p)).count(),
                                usize::from(!cover.contains(p))
                            );
                        }
                    }
                    assert!(parts.iter().all(|r| area.intersect(*r) == *r && !r.empty()));
                }
            }
        }
    }

    #[test]
    fn edges_match_between_hit_testing_and_clipping() {
        let a = Rect::new(-3, 4, 10, 9);
        let b = Rect::new(0, 0, 9, 10);
        let c = a.intersect(b);
        assert_eq!(c, Rect::new(0, 4, 7, 6));
        for x in -5..20 {
            for y in -5..20 {
                let p = Point::new(x, y);
                assert_eq!(a.contains(p) && b.contains(p), c.contains(p));
            }
        }
    }
}
