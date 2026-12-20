use super::{SharedImage, HEAP, HEAP_SIZE, IMAGE_LIMIT, INITIAL_STACK, PAGE, SIZE, STACK};
use core::ops::Range;

#[derive(Clone, Copy, Debug, Default)]
pub(super) enum Layout {
    #[default]
    Linear,
    Packed {
        image: usize,
        shared: usize,
        records: usize,
        stack: usize,
        heap: usize,
    },
}

impl Layout {
    pub fn new(image: usize, records: usize) -> Option<Self> {
        if image > IMAGE_LIMIT
            || records > HEAP - IMAGE_LIMIT
            || image == 0
            || !image.is_multiple_of(PAGE)
            || !records.is_multiple_of(PAGE)
        {
            return None;
        }
        Some(Self::Packed {
            image,
            shared: 0,
            records,
            stack: INITIAL_STACK,
            heap: 0,
        })
    }

    pub fn capacity(self) -> usize {
        match self {
            Self::Linear => HEAP_SIZE,
            Self::Packed { heap, .. } => heap,
        }
    }

    pub fn required(self) -> usize {
        match self {
            Self::Linear => SIZE,
            Self::Packed {
                image,
                shared,
                records,
                stack,
                heap,
            } => image - shared + records + stack + heap,
        }
    }

    pub fn share(self, len: usize) -> Option<Self> {
        let Self::Packed {
            image,
            shared: 0,
            records,
            stack,
            heap,
        } = self
        else {
            return None;
        };
        if len == 0 || !len.is_multiple_of(PAGE) || len > image - PAGE {
            return None;
        }
        Some(Self::Packed {
            image,
            shared: len,
            records,
            stack,
            heap,
        })
    }

    pub fn grow(self, needed: usize) -> Option<Self> {
        let Self::Packed {
            image,
            shared,
            records,
            stack,
            heap,
        } = self
        else {
            return None;
        };
        if needed <= heap || needed > HEAP_SIZE {
            return None;
        }

        let heap = if needed <= 128 * PAGE {
            needed.next_power_of_two().max(16 * PAGE)
        } else {
            needed.next_multiple_of(64 * PAGE).min(HEAP_SIZE)
        };
        Some(Self::Packed {
            image,
            shared,
            records,
            stack,
            heap,
        })
    }

    pub fn stack_start(self) -> usize {
        match self {
            Self::Linear => STACK,
            Self::Packed { stack, .. } => SIZE - stack,
        }
    }

    pub fn grow_stack(self, at: usize, floor: usize) -> Option<Self> {
        let Self::Packed {
            image,
            shared,
            records,
            stack,
            heap,
        } = self
        else {
            return None;
        };
        if !(floor..SIZE - stack).contains(&at) {
            return None;
        }
        let extent = SIZE - at;
        let stack = if extent > SIZE - STACK {
            extent.next_multiple_of(32 * PAGE)
        } else {
            extent.next_power_of_two()
        };
        if floor < HEAP + HEAP_SIZE + PAGE || stack > SIZE - floor {
            return None;
        }
        Some(Self::Packed {
            image,
            shared,
            records,
            stack,
            heap,
        })
    }

    pub fn offset(self, at: usize, source: &SharedImage) -> Option<usize> {
        if at >= SIZE {
            return None;
        }
        let Self::Packed {
            image,
            shared,
            records,
            stack,
            heap,
        } = self
        else {
            return Some(at);
        };
        if at < image {
            if shared == 0 {
                Some(at)
            } else {
                source.private_offset(at)
            }
        } else if at >= IMAGE_LIMIT && at < IMAGE_LIMIT + records {
            Some(image - shared + (at - IMAGE_LIMIT))
        } else if at >= SIZE - stack {
            Some(image - shared + records + (at - (SIZE - stack)))
        } else if at >= HEAP && at < HEAP + heap {
            Some(image - shared + records + stack + (at - HEAP))
        } else {
            None
        }
    }

    pub fn range(self, from: usize, to: usize, source: &SharedImage) -> Option<Range<usize>> {
        if from >= SIZE || to > SIZE || from > to {
            return None;
        }
        if from == to {
            return Some(0..0);
        }
        let start = self.offset(from, source)?;
        let end = self.offset(to - 1, source)? + 1;
        if end != start + (to - from) {
            return None;
        }
        Some(start..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    #[test]
    fn large_commits_stay_close_to_the_actual_request() {
        let mut layout = Layout::new(4 * PAGE, PAGE).unwrap();
        for n in [1, 65_537, 500_000, 524_289, 2_097_153, 4_194_305, HEAP_SIZE] {
            layout = layout.grow(n).unwrap();
            assert!(layout.capacity() >= n && layout.capacity() - n < 64 * PAGE);
            assert!(layout.required().is_multiple_of(PAGE));
        }
    }

    #[test]
    fn disjoint_frames_keep_all_guard_ranges_unbacked() {
        let private = SharedImage::default();
        for n in [1, 32, 1024] {
            let l = Layout::new(n * PAGE, 19 * PAGE)
                .unwrap()
                .grow(321_000)
                .unwrap();
            let mut used = vec![false; l.required() / PAGE];
            for va in (0..SIZE).step_by(PAGE) {
                if let Some(frame) = l.offset(va, &private) {
                    assert!(frame.is_multiple_of(PAGE));
                    assert!(!used[frame / PAGE]);
                    used[frame / PAGE] = true;
                }
            }
            assert!(used.into_iter().all(|u| u));
            assert_eq!(l.offset(HEAP - 1, &private), None);
            assert_eq!(l.offset(STACK - 1, &private), None);
            assert_eq!(l.range(HEAP, SIZE, &private), None);
            assert_eq!(l.range(0, usize::MAX, &private), None);
            assert_eq!(l.range(SIZE, SIZE, &private), None);
            assert!(l.grow(HEAP_SIZE + 1).is_none());
        }
    }
}
