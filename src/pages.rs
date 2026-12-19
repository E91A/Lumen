mod banks;
pub mod firmware;
mod window;
pub use banks::{Banks, Location};
pub use window::PageWindow;

const FREE_RANGES: usize = 64;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Extent {
    start: usize,
    end: usize,
}

impl Extent {
    fn count(self) -> usize {
        self.end - self.start
    }
}

pub struct Pages {
    free: [Extent; FREE_RANGES],
    count: usize,
    capacity: usize,
    available: usize,
    peak: usize,
}

impl Pages {
    pub fn new(count: usize) -> Self {
        let mut free = [Extent::default(); FREE_RANGES];
        free[0].end = count;
        Self {
            free,
            count: usize::from(count != 0),
            capacity: count,
            available: count,
            peak: 0,
        }
    }

    pub fn available(&self) -> usize {
        self.available
    }

    pub fn used(&self) -> usize {
        self.capacity - self.available
    }

    pub fn peak(&self) -> usize {
        self.peak
    }

    pub fn largest(&self) -> usize {
        self.free[..self.count]
            .iter()
            .map(|range| range.count())
            .max()
            .unwrap_or(0)
    }

    fn remove(&mut self, i: usize) {
        self.free.copy_within(i + 1..self.count, i);
        self.count -= 1;
    }

    pub fn take(&mut self, pages: usize) -> Option<usize> {
        self.take_preserving(pages, 0)
    }

    pub fn take_preserving(&mut self, pages: usize, reserve: usize) -> Option<usize> {
        if pages == 0 || pages > self.available.saturating_sub(reserve) {
            return None;
        }
        let (_, index) = Self::best_fit(core::slice::from_ref(self), pages, reserve)?;
        Some(self.consume(index, pages))
    }

    fn best_fit(pools: &[Self], pages: usize, reserve: usize) -> Option<(usize, usize)> {
        let mut selected = None;
        let mut best = usize::MAX;
        let mut spare = 0;
        for (bank, pool) in pools.iter().enumerate() {
            if pool.available < pages && (spare >= reserve || pool.available < reserve) {
                continue;
            }
            for (index, range) in pool.free[..pool.count].iter().enumerate() {
                let size = range.count();
                if size >= pages && (selected.is_none() || size < best) {
                    if selected.is_some() {
                        spare = spare.max(best);
                    }
                    selected = Some((bank, index));
                    best = size;
                } else {
                    spare = spare.max(size);
                }
                if best == pages && spare >= reserve {
                    return selected;
                }
            }
        }
        selected.filter(|_| spare >= reserve || best - pages >= reserve)
    }

    fn consume(&mut self, index: usize, pages: usize) -> usize {
        debug_assert!(pages > 0 && pages <= self.free[index].count());
        let start = self.free[index].start;
        self.free[index].start += pages;
        if self.free[index].count() == 0 {
            self.remove(index);
        }
        self.available -= pages;
        self.peak = self.peak.max(self.used());
        start
    }

    pub fn release(&mut self, start: usize, pages: usize) -> bool {
        let Some(end) = start.checked_add(pages) else {
            return false;
        };
        if pages == 0 || end > self.capacity {
            return false;
        }
        let next = self.free[..self.count].partition_point(|r| r.start < start);
        if next != 0 && self.free[next - 1].end > start
            || next < self.count && self.free[next].start < end
        {
            return false;
        }
        let joins_previous = next != 0 && self.free[next - 1].end == start;
        let joins_next = next < self.count && self.free[next].start == end;
        match (joins_previous, joins_next) {
            (true, true) => {
                self.free[next - 1].end = self.free[next].end;
                self.remove(next);
            }
            (true, false) => self.free[next - 1].end = end,
            (false, true) => self.free[next].start = start,
            (false, false) => {
                if self.count == FREE_RANGES {
                    return false;
                }
                self.free.copy_within(next..self.count, next + 1);
                self.free[next] = Extent { start, end };
                self.count += 1;
            }
        }
        self.available += pages;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn release_coalesces_both_neighbors_and_denies_double_returns() {
        let mut p = Pages::new(12);
        for n in [0, 4, 8] {
            assert_eq!(p.take(4), Some(n));
        }
        assert_eq!(p.take(1), None);
        assert!(p.release(0, 4));
        assert!(p.release(8, 4));
        assert!(!p.release(0, 4));
        assert!(!p.release(4, 5));
        assert!(!p.release(usize::MAX, 1));
        assert!(p.release(4, 4));
        assert_eq!((p.available(), p.largest(), p.peak()), (12, 12, 12));
        assert_eq!(p.take(12), Some(0));
    }

    #[test]
    fn large_contiguous_reserve_survives_fragmentation() {
        let mut p = Pages::new(32);
        assert_eq!(p.take(8), Some(0));
        assert_eq!(p.take(4), Some(8));
        assert!(p.release(0, 8));
        assert_eq!(p.take_preserving(9, 16), None);
        assert_eq!(p.take_preserving(8, 16), Some(0));
        assert_eq!(p.take_preserving(4, 16), Some(12));
        assert_eq!(p.take_preserving(1, 16), None);
        assert_eq!(p.take(16), Some(16));
    }

    #[test]
    fn repeated_process_lifetimes_match_a_reference_bitmap() {
        let mut pages = Pages::new(512);
        let mut occupied = [false; 512];
        let mut allocations = Vec::<(usize, usize)>::new();
        let mut seed = 0x5ab1_f460u32;
        for _ in 0..8000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            if !allocations.is_empty() && (seed >> 28 < 7 || allocations.len() == 48) {
                let (base, len) = allocations.swap_remove(seed as usize % allocations.len());
                assert!(pages.release(base, len));
                occupied[base..base + len].fill(false);
            } else {
                let len = 1 + (seed as usize % 64);
                if let Some(base) = pages.take(len) {
                    assert!(occupied[base..base + len].iter().all(|used| !*used));
                    occupied[base..base + len].fill(true);
                    allocations.push((base, len));
                } else {
                    assert!(!occupied.windows(len).any(|s| s.iter().all(|&b| !b)));
                }
            }
            assert_eq!(pages.used(), occupied.iter().filter(|&&b| b).count());
        }
        for (start, len) in allocations {
            assert!(pages.release(start, len));
        }
        assert_eq!(pages.largest(), 512);
    }
}
