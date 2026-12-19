//! Shared physical memory map filtering for UEFI memory maps and BIOS E820 tables.

use crate::handoff::{Region, PAGE};

const MIN_BANK: usize = 256 * 1024;
const LOW: usize = 1024 * 1024;
const HIGH: usize = 1 << 32;
const CACHE_MODES: u64 = 0x1f;
const WRITE_BACK: u64 = 0x8;
const NO_EXECUTE: u64 = 0x4000;
const MORE_RELIABLE: u64 = 0x10000;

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

/// Carves non-overlapping usable sub-regions out of sorted/unsorted E820 free ranges below 4 GiB,
/// subtracting `protected` intervals and returning up to `N` largest aligned regions.
pub fn carve_free<const N: usize>(
    free_ranges: &[Region],
    protected: &[Region],
    budget: usize,
) -> [Region; N] {
    let mut best = [Region::default(); N];
    for &raw in free_ranges {
        if raw.bytes == 0 {
            continue;
        }
        let start = raw.base.max(LOW).next_multiple_of(PAGE);
        let end = raw.base.saturating_add(raw.bytes).min(HIGH) & !(PAGE - 1);
        if start >= end {
            continue;
        }
        // Maintain up to 16 active pieces after subtracting protected intervals.
        let mut pieces = [Region::default(); 16];
        pieces[0] = Region {
            base: start,
            bytes: end - start,
        };
        let mut count = 1usize;

        for &p in protected {
            if p.bytes == 0 {
                continue;
            }
            let p_start = p.base & !(PAGE - 1);
            let p_end = p.base.saturating_add(p.bytes).next_multiple_of(PAGE);
            let mut next_pieces = [Region::default(); 16];
            let mut next_count = 0usize;
            for piece in &pieces[..count] {
                let s = piece.base;
                let e = s + piece.bytes;
                if p_end <= s || p_start >= e {
                    if next_count < next_pieces.len() {
                        next_pieces[next_count] = *piece;
                        next_count += 1;
                    }
                } else {
                    if p_start > s && next_count < next_pieces.len() {
                        next_pieces[next_count] = Region {
                            base: s,
                            bytes: p_start - s,
                        };
                        next_count += 1;
                    }
                    if p_end < e && next_count < next_pieces.len() {
                        next_pieces[next_count] = Region {
                            base: p_end,
                            bytes: e - p_end,
                        };
                        next_count += 1;
                    }
                }
            }
            pieces = next_pieces;
            count = next_count;
        }

        for piece in &pieces[..count] {
            remember(&mut best, *piece);
        }
    }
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
}
