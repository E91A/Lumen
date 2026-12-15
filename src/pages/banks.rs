use super::Pages;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub bank: usize,
    pub page: usize,
}

pub struct Banks<const N: usize> {
    pools: [Pages; N],
    peak: usize,
}

impl<const N: usize> Banks<N> {
    pub fn new(counts: [usize; N], pinned: Option<(usize, usize)>) -> Self {
        let mut pools = counts.map(Pages::new);
        let mut peak = 0;
        if let Some((bank, pages)) = pinned {
            let pool = &mut pools[bank];
            assert!(pages > 0 && pages <= pool.capacity);
            pool.available -= pages;
            pool.free[0].end = pool.available;
            pool.count = usize::from(pool.available != 0);
            pool.peak = pages;
            peak = pages;
        }
        Self { pools, peak }
    }

    pub fn attach(&mut self, bank: usize, pages: usize) -> bool {
        let Some(pool) = self.pools.get_mut(bank) else {
            return false;
        };
        if pool.capacity != 0 || pages == 0 {
            return false;
        }
        *pool = Pages::new(pages);
        true
    }

    pub fn used(&self) -> usize {
        self.pools.iter().map(Pages::used).sum()
    }

    pub fn peak(&self) -> usize {
        self.peak
    }

    pub fn available(&self) -> usize {
        self.pools.iter().map(Pages::available).sum()
    }

    pub fn largest(&self, reserve: usize) -> usize {
        let mut first = 0;
        let mut second = 0;
        for pool in &self.pools {
            for extent in &pool.free[..pool.count] {
                let n = extent.count();
                if n > first {
                    second = first;
                    first = n;
                } else {
                    second = second.max(n);
                }
            }
        }
        if first < reserve {
            0
        } else if second >= reserve {
            first
        } else {
            (first - reserve).max(second)
        }
    }

    pub fn take(&mut self, pages: usize, reserve: usize) -> Option<Location> {
        if pages == 0 || pages > self.largest(reserve) {
            return None;
        }
        let (bank, _) = self
            .pools
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                p.free[..p.count]
                    .iter()
                    .map(|r| r.count())
                    .filter(|&n| n >= pages)
                    .min()
                    .map(|n| (i, n))
            })
            .min_by_key(|&(_, n)| n)?;
        let minimum = self.minimum(bank, reserve);
        let page = self.pools[bank].take_preserving(pages, minimum)?;
        self.peak = self.peak.max(self.used());
        Some(Location { bank, page })
    }

    fn minimum(&self, bank: usize, reserve: usize) -> usize {
        if reserve == 0
            || self
                .pools
                .iter()
                .enumerate()
                .any(|(i, p)| i != bank && p.largest() >= reserve)
        {
            0
        } else {
            reserve
        }
    }

    pub fn extend(
        &mut self,
        location: Location,
        owned: usize,
        extra: usize,
        reserve: usize,
    ) -> bool {
        let Some(end) = location.page.checked_add(owned) else {
            return false;
        };
        let minimum = self.minimum(location.bank, reserve);
        let Some(pool) = self.pools.get_mut(location.bank) else {
            return false;
        };
        if owned == 0 || end > pool.capacity {
            return false;
        }
        let index = pool.free[..pool.count].partition_point(|r| r.start < end);
        if index == pool.count
            || pool.free[index].start != end
            || index > 0 && pool.free[index - 1].end > location.page
        {
            return false;
        }
        if pool.consume(index, extra, minimum).is_none() {
            return false;
        }
        self.peak = self.peak.max(self.used());
        true
    }

    pub fn release(&mut self, location: Location, pages: usize) -> bool {
        self.pools
            .get_mut(location.bank)
            .is_some_and(|p| p.release(location.page, pages))
    }

    pub fn largest_after_tail(&self, bank: usize, pages: usize) -> usize {
        let pool = &self.pools[bank];
        let first = pool.capacity - pages;
        let extra = pool.free[..pool.count]
            .last()
            .filter(|r| r.end == first)
            .map_or(0, |r| r.count());
        self.largest(0).max(extra + pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attaching_a_new_bank_preserves_live_allocations_and_the_high_water_mark() {
        let mut banks = Banks::new([20, 0], Some((0, 5)));
        let first = banks.take(7, 0).unwrap();
        assert_eq!(banks.available(), 8);
        assert!(!banks.attach(0, 30));
        assert!(!banks.attach(2, 30));
        assert!(!banks.attach(1, 0));
        assert!(banks.attach(1, 20));
        assert_eq!(banks.available(), 28);
        assert_eq!(banks.peak(), 12);
        assert_eq!(banks.used(), 12);
        assert!(banks.release(first, 7));
        assert_eq!(banks.take(20, 15), Some(Location { bank: 1, page: 0 }));
    }

    #[test]
    fn growth_needs_a_disjoint_suffix_and_preserves_a_password_bank() {
        let mut banks = Banks::new([20, 13], None);
        let first = banks.take(5, 16).unwrap();
        let other = banks.take(4, 16).unwrap();
        assert_eq!(first, Location { bank: 1, page: 0 });
        assert!(!banks.extend(first, 5, 1, 16));
        assert!(banks.extend(other, 4, 4, 16));
        assert!(!banks.extend(other, 8, 1, 16));
        assert!(banks.release(other, 8));
        assert!(banks.extend(first, 5, 8, 16));
        let big = banks.take(2, 16).unwrap();
        assert!(!banks.extend(big, 2, 3, 16));
        assert!(!banks.extend(big, 2, 0, 16));
        assert!(!banks.extend(big, 2, usize::MAX, 0));
        assert!(banks.extend(big, 2, 2, 16));
        assert_eq!(banks.used(), 17);
        assert!(banks.release(big, 4));
        assert!(!banks.extend(big, 4, 1, 0));
        assert!(banks.release(first, 13));
        assert_eq!(banks.available(), 33);
        assert_eq!(banks.peak(), 17);
    }

    #[test]
    fn growth_rejects_released_prefix_and_pinned_installer() {
        let mut b = Banks::new([20], Some((0, 5)));
        let head = b.take(7, 0).unwrap();
        assert!(b.release(head, 1));
        assert!(!b.extend(head, 7, 1, 0));
        let live = Location { bank: 0, page: 1 };
        assert!(!b.extend(live, 6, 9, 0));
        assert!(b.extend(live, 6, 8, 0));
        assert!(!b.extend(live, usize::MAX, 1, 0));
        assert!(!b.extend(Location { bank: 1, page: 0 }, 1, 1, 0));
        assert_eq!(b.available(), 1);
    }

    #[test]
    fn separate_banks_preserve_kdf_and_reclaim_setup_media() {
        let mut set = Banks::new([28, 6, 2, 0], Some((0, 9)));
        assert_eq!(set.used(), 9);
        assert_eq!(set.largest(19), 6);
        assert_eq!(set.take(4, 19), Some(Location { bank: 1, page: 0 }));
        assert_eq!(set.take(3, 19), None);
        assert_eq!(set.peak(), 13);
        assert_eq!(set.take(4, 0), Some(Location { bank: 0, page: 0 }));
        assert_eq!(set.largest_after_tail(0, 9), 24);
        assert!(set.release(Location { bank: 0, page: 19 }, 9));
        assert_eq!(set.largest(19), 5);
        assert!(set.take(5, 19).is_some());
        assert_eq!(set.largest(0), 19);
        assert_eq!(set.largest(19), 2);
        assert_eq!(set.take(19, 0), Some(Location { bank: 0, page: 9 }));
        assert_eq!(set.available(), 4);
        assert_eq!(set.take(3, 0), None);
        assert_eq!(set.peak(), 32);
        assert!(!set.release(Location { bank: 9, page: 0 }, 1));
        assert!(!set.release(Location { bank: 1, page: 0 }, 7));
    }

    #[test]
    fn a_reserved_block_can_be_in_another_bank() {
        for reserve in 0..=17 {
            for request in 1..=21 {
                let sizes = [6usize, 9, 16, 2];
                let mut set = Banks::new(sizes, None);
                let limit = (1..=16)
                    .rev()
                    .find(|&n| {
                        (0..sizes.len()).any(|i| {
                            if sizes[i] < n {
                                return false;
                            }
                            let mut free = sizes;
                            free[i] -= n;
                            free.into_iter().any(|count| count >= reserve)
                        })
                    })
                    .unwrap_or(0);
                assert_eq!(set.largest(reserve), limit);
                let slot = set.take(request, reserve);
                assert_eq!(slot.is_some(), request <= limit);
                if let Some(slot) = slot {
                    assert!(set.largest(0) >= reserve);
                    assert!(set.release(slot, request));
                    assert_eq!(set.available(), 33);
                }
            }
        }
    }
}
