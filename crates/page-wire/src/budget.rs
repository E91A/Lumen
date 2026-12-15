use super::{Bounds, DOCUMENT, MAX_HEIGHT};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const STEP: u32 = 360;
const SPAN: u32 = HEIGHT + STEP - 1;
const WINDOWS: usize = (MAX_HEIGHT / STEP) as usize + 1;
const LIMIT: u32 = 2_400_000;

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
