use crate::{BootKind, Record, Region, Video, BOOT_BANKS, PAGE};

const MIB: usize = 1024 * 1024;
const UNLOCK_BYTES: usize = 19 * MIB;
pub const TARGET_BYTES: usize = 96 * MIB;

const MIN_BANK: usize = 256 * 1024;
const LOW: usize = 1024 * 1024;
const HIGH: usize = 1 << 32;
const CACHE_MODES: u64 = 0x1f;
const WRITE_BACK: u64 = 0x8;
const NO_EXECUTE: u64 = 0x4000;
const MORE_RELIABLE: u64 = 0x10000;

pub fn initial_budget(image_bytes: usize) -> usize {
    76 * MIB + image_bytes.saturating_sub(16 * MIB)
}

pub struct Workspace {
    pub source: usize,
    pub address: usize,
    pub retained: usize,
}

pub fn workspace(banks: &[Region], record: &Record, video: Video) -> Option<Workspace> {
    let banks = banks.get(..BOOT_BANKS)?;
    let needed = record.bytes.checked_next_multiple_of(PAGE)?;
    let (source, bank) = banks
        .iter()
        .enumerate()
        .filter(|(_, bank)| bank.bytes >= needed)
        .min_by_key(|(_, bank)| bank.bytes)?;
    let keep = record.kind == BootKind::Setup && banks.iter().any(|b| b.bytes >= UNLOCK_BYTES);
    let held = if keep { needed } else { 0 };
    let mut total = 0usize;
    let mut largest = 0;
    for (i, region) in banks.iter().enumerate() {
        total = total.checked_add(region.bytes)?;
        largest = largest.max(region.bytes - if i == source { held } else { 0 });
    }
    let pixels = video.width.checked_mul(video.height)?;
    let frame = pixels.checked_mul(4)?.checked_next_multiple_of(PAGE)?;
    let pixel_bytes = if total >= 36 * MIB { 8 } else { 4 };
    if total - held < pixels.checked_mul(pixel_bytes)?.checked_add(8 * MIB)?
        || largest < frame.checked_add(MIB)?
    {
        return None;
    }
    let offset = if keep { bank.bytes - held } else { 0 };
    Some(Workspace {
        source,
        address: bank.base.checked_add(offset)?,
        retained: if keep { record.bytes } else { 0 },
    })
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
        if next.bytes == 0 {
            break;
        }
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
    Some(limit(best, budget))
}

fn limit<const N: usize>(mut best: [Region; N], budget: usize) -> [Region; N] {
    let mut remaining = budget / PAGE * PAGE;
    for r in &mut best {
        r.bytes = r.bytes.min(remaining);
        if r.bytes < MIN_BANK {
            *r = Region::default();
        }
        remaining -= r.bytes;
    }
    best
}

fn available(raw: Region) -> Option<(usize, usize)> {
    let start = raw.base.clamp(LOW, HIGH).next_multiple_of(PAGE);
    let end = raw.base.saturating_add(raw.bytes).min(HIGH) & !(PAGE - 1);
    (start < end).then_some((start, end))
}

fn exclude(best: &mut [Region], mut cursor: usize, end: usize, protected: &[Region]) {
    while cursor < end {
        let mut stop = end;
        let mut resume = end;
        for r in protected {
            if r.bytes == 0 || r.base >= stop {
                continue;
            }
            let after = r
                .base
                .saturating_add(r.bytes)
                .min(end)
                .next_multiple_of(PAGE);
            if after > cursor {
                stop = r.base & !(PAGE - 1);
                resume = after;
            }
        }
        if stop > cursor {
            remember(
                best,
                Region {
                    base: cursor,
                    bytes: stop - cursor,
                },
            );
        }
        cursor = resume;
    }
}

pub fn carve_free<const N: usize>(
    free_ranges: &[Region],
    protected: &[Region],
    budget: usize,
) -> [Region; N] {
    let mut best = [Region::default(); N];
    let mut cursor = LOW;
    while let Some((first, mut end)) = free_ranges
        .iter()
        .copied()
        .filter_map(available)
        .filter(|&(_, end)| end > cursor)
        .min_by_key(|&(start, _)| start)
    {
        loop {
            let previous = end;
            for (start, last) in free_ranges.iter().copied().filter_map(available) {
                if start <= end {
                    end = end.max(last);
                }
            }
            if previous == end {
                break;
            }
        }
        exclude(&mut best, first, end, protected);
        cursor = end;
    }
    limit(best, budget)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carve_free_subtracts_protected_regions_cleanly() {
        let free = [Region {
            base: 0x0010_0000,
            bytes: 64 * 1024 * 1024,
        }];
        let protected = [
            Region {
                base: 0x0020_0000,
                bytes: 2 * 1024 * 1024,
            },
            Region {
                base: 0x0100_0000,
                bytes: 16 * 1024 * 1024,
            },
        ];
        let carved = carve_free::<4>(&free, &protected, 96 * 1024 * 1024);
        assert_eq!(
            carved[0],
            Region {
                base: 0x0200_0000,
                bytes: 33 * 1024 * 1024,
            }
        );
        assert_eq!(
            carved[1],
            Region {
                base: 0x0040_0000,
                bytes: 12 * 1024 * 1024,
            }
        );
        assert_eq!(
            carved[2],
            Region {
                base: 0x0010_0000,
                bytes: 1024 * 1024,
            }
        );
    }

    #[test]
    fn unsorted_overlaps_are_not_allocated_twice() {
        let free = [
            Region {
                base: LOW + 4 * MIN_BANK,
                bytes: 4 * MIN_BANK,
            },
            Region {
                base: LOW,
                bytes: 6 * MIN_BANK,
            },
            Region {
                base: usize::MAX,
                bytes: PAGE,
            },
        ];
        let protected = [
            Region {
                base: LOW + MIN_BANK * 3,
                bytes: MIN_BANK,
            },
            Region {
                base: LOW + MIN_BANK * 2,
                bytes: MIN_BANK + 7,
            },
            Region {
                base: LOW + MIN_BANK * 7,
                bytes: usize::MAX,
            },
        ];
        let best = carve_free::<3>(&free, &protected, usize::MAX);
        assert_eq!(
            best[0],
            Region {
                base: LOW + MIN_BANK * 4,
                bytes: MIN_BANK * 3
            }
        );
        assert_eq!(
            best[1],
            Region {
                base: LOW,
                bytes: MIN_BANK * 2
            }
        );
        assert_eq!(best[2], Region::default());
    }

    #[test]
    fn retains_largest_bank_after_many_exclusions() {
        let protected: [Region; 20] = core::array::from_fn(|i| Region {
            base: LOW + (i * 2 + 1) * MIN_BANK,
            bytes: MIN_BANK,
        });
        let free = [Region {
            base: LOW,
            bytes: 50 * MIN_BANK,
        }];
        let best = carve_free::<2>(&free, &protected, 5 * MIN_BANK + 10);
        assert_eq!(
            best[0],
            Region {
                base: LOW + 40 * MIN_BANK,
                bytes: 5 * MIN_BANK
            }
        );
        assert_eq!(best[1], Region::default());
    }

    #[test]
    fn setup_payload_is_pinned_at_the_end_of_the_smallest_fitting_bank() {
        let video = Video {
            address: HIGH,
            width: 1280,
            height: 800,
            stride: 1280,
            format: crate::PixelFormat::Bgrx,
        };
        let mut kernel = [0; 513];
        kernel[..2].copy_from_slice(b"MZ");
        let mut record = Record::new(BootKind::Setup, [1; 16], &kernel).unwrap();
        let mut banks = [Region::default(); BOOT_BANKS];
        banks[0] = Region {
            base: LOW,
            bytes: 32 * MIB,
        };
        banks[1] = Region {
            base: 64 * MIB,
            bytes: 4 * MIB,
        };
        let setup = workspace(&banks, &record, video).unwrap();
        assert_eq!(
            (setup.source, setup.address, setup.retained),
            (1, 68 * MIB - PAGE, kernel.len())
        );
        record.kind = BootKind::Installed;
        let installed = workspace(&banks, &record, video).unwrap();
        assert_eq!(
            (installed.source, installed.address, installed.retained),
            (1, 64 * MIB, 0)
        );
        banks[0].bytes = 7 * MIB;
        assert!(workspace(&banks, &record, video).is_none());
    }
}
