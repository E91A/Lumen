use super::{Bounds, Item, DOCUMENT, MAX_HEIGHT};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const STEP: u32 = 360;
const SPAN: u32 = HEIGHT + STEP - 1;
const WINDOWS: usize = (MAX_HEIGHT / STEP) as usize + 1;
const LIMIT: u32 = 2_400_000;

#[derive(Clone, Copy, Default)]
pub(super) struct PaintCost {
    pixels: u64,
    text: usize,
}

fn corner_work(radius: u8) -> u64 {
    4 * u64::from(radius).pow(2)
}

fn shadow_work(area: Bounds, shadow: super::Shadow, limit: u32) -> u64 {
    let pad = i64::from(shadow.padding());
    let extent =
        |size: i32, bound: u32| (i64::from(size) + 2 * pad).clamp(0, i64::from(bound)) as u64;
    let outer = |offset: i8, length: u64| {
        let d = i64::from(offset);
        (((pad - d).max(0) + (pad + d).max(0)) as u64).min(length)
    };
    let w = extent(area.w, limit);
    let h = extent(area.h, HEIGHT);
    let columns = outer(shadow.offset[0], w);
    let rows = outer(shadow.offset[1], h);
    let corners = corner_work(shadow.radius);
    let band = w * rows + columns * (h - rows) + corners;
    let samples = 8 * (band + h);
    (2 * w * h).min(samples) + corners
}

impl PaintCost {
    pub fn add(&mut self, width: u16, item: &Item<'_>) {
        let limit = u32::from(width).max(WIDTH);
        match *item {
            Item::Box { area, radius, .. } => {
                let w = area.w.clamp(0, limit as i32) as u64;
                let h = area.h.clamp(0, HEIGHT as i32) as u64;
                self.pixels += w * h + corner_work(radius);
            }
            Item::Outline {
                area,
                radius,
                width,
                ..
            } => {
                let w = area.w.clamp(0, limit as i32) as u64;
                let h = area.h.clamp(0, HEIGHT as i32) as u64;
                let edges = 2 * u64::from(width) * (w + h);
                self.pixels += edges.min(w * h) + corner_work(radius.max(width));
            }
            Item::Shadow { area, shadow } => {
                self.pixels += shadow_work(area, shadow, limit);
            }
            Item::Text { label, .. } | Item::Field { label, .. } => {
                self.text = self.text.saturating_add(label.len());
            }
            _ => (),
        }
    }

    pub fn fits(self) -> bool {
        self.pixels <= 24_000_000 && self.text <= 49_152
    }

    #[cfg(any(feature = "encode", test))]
    pub fn replace(self, start: Self, end: Self, payload: Self) -> Option<Self> {
        let cost = Self {
            pixels: self
                .pixels
                .checked_sub(end.pixels.checked_sub(start.pixels)?)?
                + payload.pixels,
            text: self
                .text
                .checked_sub(end.text.checked_sub(start.text)?)?
                .checked_add(payload.text)?,
        };
        cost.fits().then_some(cost)
    }
}

pub(super) struct RasterBudget {
    windows: [u32; WINDOWS],
    peak: u32,
    overlays: u32,
}

impl RasterBudget {
    pub fn new() -> Self {
        Self {
            windows: [0; WINDOWS],
            peak: 0,
            overlays: 0,
        }
    }

    #[cfg(any(feature = "encode", test))]
    pub fn fits(&self, layer: u8, area: Bounds) -> bool {
        if layer != DOCUMENT {
            return self
                .peak
                .saturating_add(self.overlays)
                .saturating_add(pixels(area))
                <= LIMIT;
        }
        costs(area).all(|(index, cost)| {
            self.windows[index]
                .saturating_add(self.overlays)
                .saturating_add(cost)
                <= LIMIT
        })
    }

    pub fn charge(&mut self, layer: u8, area: Bounds) -> bool {
        if layer == DOCUMENT {
            for (index, cost) in costs(area) {
                let value = self.windows[index].saturating_add(cost);
                self.windows[index] = value;
                self.peak = self.peak.max(value);
            }
        } else {
            self.overlays = self.overlays.saturating_add(pixels(area));
        }
        self.peak.saturating_add(self.overlays) <= LIMIT
    }
}

fn pixels(area: Bounds) -> u32 {
    area.w.clamp(0, WIDTH as i32) as u32 * area.h.clamp(0, HEIGHT as i32) as u32
}

fn costs(area: Bounds) -> impl Iterator<Item = (usize, u32)> {
    let width = area.w.clamp(0, WIDTH as i32) as u32;
    let top = area.y.max(0) as u32;
    let bottom = area.y.saturating_add(area.h).max(0) as u32;
    let first = top.saturating_sub(SPAN - 1).div_ceil(STEP);
    let end = bottom.div_ceil(STEP).min(WINDOWS as u32);
    (first..end).map(move |index| {
        let start = index * STEP;
        let height = bottom.min(start + SPAN).saturating_sub(top.max(start));
        (index as usize, width * height.min(HEIGHT))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FIRST_REGION, FIXED};

    const HERO: Bounds = Bounds {
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
    };

    #[test]
    fn shifted_outer_shadows_cover_every_exposed_pixel_when_clipped() {
        let area = Bounds {
            x: 25,
            y: 120,
            w: 2400,
            h: 1500,
        };
        let overlap = |a: i32, b: i32, lo: i32, hi: i32| (b.min(hi) - a.max(lo)).max(0) as u64;
        for spread in [-32, -4, 0, 4, 32] {
            for blur in [0, 1, 13, 48] {
                for offset in [[-128, -60], [-1, 1], [0, 0], [92, 127]] {
                    let shadow = super::super::Shadow {
                        color: u32::MAX,
                        radius: 0,
                        offset,
                        blur,
                        spread,
                    };
                    let estimate = shadow_work(area, shadow, WIDTH);
                    let extent = shadow.extent(area);
                    for y in [-240, 0, 240, 540, 1024, 1520] {
                        for x in [-512, 0, 512, 1700] {
                            let l = extent.x.max(x);
                            let r = (extent.x + extent.w).min(x + WIDTH as i32);
                            let t = extent.y.max(y);
                            let b = (extent.y + extent.h).min(y + HEIGHT as i32);
                            let full = (r - l).max(0) as u64 * (b - t).max(0) as u64;
                            let inside = overlap(l, r, area.x, area.x + area.w)
                                * overlap(t, b, area.y, area.y + area.h);
                            assert!(estimate >= 2 * (full - inside));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn unrelated_screenfuls_can_each_have_a_large_image() {
        let mut budget = RasterBudget::new();
        for y in (0..119000).step_by(2300) {
            let at = Bounds { y, ..HERO };
            assert!(budget.fits(DOCUMENT, at));
            assert!(budget.charge(DOCUMENT, at));
            assert!(!budget.fits(DOCUMENT, at));
        }
        assert!(!budget.fits(FIXED, HERO));
        assert!(!budget.fits(FIRST_REGION, HERO));
    }

    #[test]
    fn every_scroll_offset_is_covered_by_a_full_viewport() {
        let mut budget = RasterBudget::new();
        let mut fields = alloc::vec::Vec::new();
        for i in 0..300 {
            let area = Bounds {
                x: 0,
                y: i * 416 - 160,
                w: (i * 43) % 2247 + 1,
                h: (i * 269) % 1340 + 1,
            };
            assert!(budget.charge(DOCUMENT, area) || budget.peak > LIMIT);
            fields.push(area);
        }
        for y in (0..=MAX_HEIGHT as i32).step_by(11) {
            let actual: u32 = fields
                .iter()
                .map(|area| {
                    let height = (area.y + area.h).min(y + HEIGHT as i32) - area.y.max(y);
                    area.w.min(WIDTH as i32) as u32 * height.max(0) as u32
                })
                .sum();
            assert!(actual <= budget.windows[y as usize / STEP as usize]);
        }
    }

    #[test]
    fn adjacent_edges_and_independent_overlays_share_the_limit() {
        for layer in [DOCUMENT, FIXED, FIRST_REGION] {
            let mut budget = RasterBudget::new();
            assert!(budget.charge(
                DOCUMENT,
                Bounds {
                    y: 359,
                    h: 700,
                    ..HERO
                }
            ));
            let overlap = Bounds {
                y: 736,
                h: 650,
                ..HERO
            };
            assert!(!budget.fits(layer, overlap));
            assert!(!budget.charge(layer, overlap));
        }
    }
}
