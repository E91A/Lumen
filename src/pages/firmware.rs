const PAGE: usize = 4096;
const MIN_BANK: usize = 256 * 1024;
const LOW: usize = 1024 * 1024;
const HIGH: usize = 1 << 32;
const CACHE_MODES: u64 = 0x1f;
const WRITE_BACK: u64 = 0x8;
const NO_EXECUTE: u64 = 0x4000;
const MORE_RELIABLE: u64 = 0x10000;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Region {
    pub base: usize,
    pub bytes: usize,
}

#[derive(Clone, Copy)]
pub struct Descriptor {
    pub kind: u32,
    pub base: usize,
    pub pages: usize,
    pub attributes: u64,
}

impl Descriptor {
    fn reusable(self) -> bool {
        matches!(self.kind, 3 | 4 | 7)
            && self.attributes & WRITE_BACK != 0
            && self.attributes & !(CACHE_MODES | NO_EXECUTE | MORE_RELIABLE) == 0
    }
}

fn remember(best: &mut [Region], mut next: Region) {
    if next.bytes < MIN_BANK {
        return;
    }
    for region in best {
        if next.bytes > region.bytes {
            core::mem::swap(region, &mut next);
        }
    }
}

pub fn reusable<const N: usize>(
    descriptors: impl IntoIterator<Item = Descriptor>,
    protected: &[Region],
    budget: usize,
) -> Option<[Region; N]> {
    let mut best = [Region::default(); N];
    let mut free = Region::default();
    let mut previous_end = 0;
    for d in descriptors {
        if d.pages == 0 || !d.base.is_multiple_of(PAGE) || d.base < previous_end {
            return None;
        }
        let end = d.base.checked_add(d.pages.checked_mul(PAGE)?)?;
        previous_end = end;
        let first = d.base.max(LOW);
        let last = end.min(HIGH);
        if first >= last || !d.reusable() {
            continue;
        }
        if protected
            .iter()
            .any(|r| r.bytes != 0 && first < r.base.saturating_add(r.bytes) && r.base < last)
        {
            continue;
        }
        if free.base + free.bytes == first {
            free.bytes = last - free.base;
        } else {
            remember(&mut best, free);
            free = Region {
                base: first,
                bytes: last - first,
            };
        }
    }
    remember(&mut best, free);
    let mut remaining = budget / PAGE * PAGE;
    for r in &mut best {
        r.bytes = r.bytes.min(remaining);
        if r.bytes < MIN_BANK {
            *r = Region::default();
        }
        remaining -= r.bytes;
    }
    Some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(kind: u32, base: usize, pages: usize) -> Descriptor {
        Descriptor {
            kind,
            base: base * PAGE,
            pages,
            attributes: 0xf,
        }
    }

    #[test]
    fn joins_adjacent_volatile_boot_regions_and_keeps_largest_first() {
        let map = [
            memory(7, 0, 384),
            memory(1, 384, 128),
            memory(3, 512, 96),
            memory(4, 608, 128),
            memory(7, 736, 224),
            memory(10, 960, 64),
            memory(4, 1024, 96),
        ];
        let result = reusable::<2>(map, &[], 550 * PAGE + 317).unwrap();
        assert_eq!(
            result,
            [
                Region {
                    base: 512 * PAGE,
                    bytes: 448 * PAGE
                },
                Region {
                    base: LOW,
                    bytes: 102 * PAGE
                },
            ]
        );
    }

    #[test]
    fn excludes_runtime_persistent_reserved_and_special_memory() {
        for kind in [0, 1, 2, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, u32::MAX] {
            assert_eq!(
                reusable([memory(kind, 512, 512)], &[], HIGH),
                Some([Region::default()])
            );
        }
        for attributes in [
            0,
            1,
            8 | 0x80,
            8 | 0x1000,
            8 | 0x2000,
            8 | 0x8000,
            8 | 0x20000,
            8 | 0x40000,
            8 | 1u64 << 63,
        ] {
            let item = Descriptor {
                attributes,
                ..memory(4, 512, 512)
            };
            assert_eq!(reusable([item], &[], HIGH), Some([Region::default()]));
        }
    }

    #[test]
    fn does_not_clobber_the_image_mappings_or_pinned_buffers() {
        let map = [
            memory(7, 256, 256),
            memory(3, 512, 256),
            memory(4, 768, 256),
        ];
        let pinned = [Region {
            base: 512 * PAGE - 1,
            bytes: 2,
        }];
        let result = reusable::<1>(map, &pinned, HIGH).unwrap();
        assert_eq!(result[0].base, 768 * PAGE);
        assert_eq!(result[0].bytes, 256 * PAGE);
    }

    #[test]
    fn bounds_candidates_and_rejects_malformed_or_ambiguous_maps() {
        let high = HIGH / PAGE;
        let range = reusable::<1>([memory(7, high - 256, 512)], &[], HIGH).unwrap();
        assert_eq!(range[0].bytes, LOW);
        for bad in [
            memory(0, 511, 128),
            memory(3, 512, 0),
            memory(4, 512, usize::MAX),
            Descriptor {
                base: usize::MAX & !(PAGE - 1),
                ..memory(7, 512, 1)
            },
            Descriptor {
                base: 512 * PAGE + 1,
                ..memory(3, 512, 128)
            },
        ] {
            assert!(reusable::<4>([memory(3, 256, 256), bad], &[], HIGH).is_none());
        }
    }
}
