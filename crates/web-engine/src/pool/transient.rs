use super::{Pool, LIMIT};
use core::{
    alloc::Layout,
    ptr::{self, NonNull},
};

pub(crate) struct Pools<'a> {
    retained: Pool<'a>,
    temporary: Pool<'a>,
}

impl<'a> Pools<'a> {
    pub const fn new() -> Self {
        Self {
            retained: Pool::new(),
            temporary: Pool::new(),
        }
    }

    pub unsafe fn init(&mut self, base: *mut u8, len: usize) -> bool {
        unsafe { self.retained.init(base, len) }
    }

    pub unsafe fn begin(
        &mut self,
        required: usize,
        mut extend: impl FnMut(usize) -> usize,
    ) -> bool {
        let at = self.retained.committed;
        if at == 0
            || required == 0
            || self.temporary.committed != 0
            || required > extend(0).min(LIMIT).saturating_sub(at)
        {
            return false;
        }
        let total = extend(at + 1);
        if total <= at || total > LIMIT {
            return false;
        }
        let base = self.retained.base.wrapping_add(at);
        unsafe { self.temporary.init(base, total - at) }
    }

    pub fn finish(&mut self) -> Option<usize> {
        let transient = &self.temporary;
        if transient.committed == 0 {
            return None;
        }
        let bytes = NonNull::new(ptr::slice_from_raw_parts_mut(
            transient.base,
            transient.committed,
        ))?;
        if unsafe { transient.inner.iter_blocks(bytes) }.any(|block| block.is_occupied()) {
            return None;
        }
        self.temporary = Pool::new();
        Some(self.retained.committed)
    }

    fn transient(&self, ptr: NonNull<u8>) -> bool {
        let start = self.temporary.base as usize;
        (ptr.as_ptr() as usize).wrapping_sub(start) < self.temporary.committed
    }

    pub unsafe fn allocate(
        &mut self,
        layout: Layout,
        mut extend: impl FnMut(usize) -> usize,
    ) -> Option<NonNull<u8>> {
        if self.temporary.committed == 0 {
            return unsafe { self.retained.allocate(layout, extend) };
        }
        let at = self.retained.committed;
        unsafe {
            self.temporary
                .allocate(layout, |n| extend(at + n).min(LIMIT).saturating_sub(at))
        }
    }

    pub unsafe fn reallocate(
        &mut self,
        ptr: NonNull<u8>,
        layout: Layout,
        mut extend: impl FnMut(usize) -> usize,
    ) -> Option<NonNull<u8>> {
        if self.temporary.committed == 0 {
            return unsafe { self.retained.reallocate(ptr, layout, extend) };
        }
        let at = self.retained.committed;
        if self.transient(ptr) {
            unsafe {
                self.temporary.reallocate(ptr, layout, |n| {
                    extend(at + n).min(LIMIT).saturating_sub(at)
                })
            }
        } else {
            unsafe { self.retained.reallocate(ptr, layout, |_| at) }
        }
    }

    pub unsafe fn deallocate(&mut self, ptr: NonNull<u8>, alignment: usize) {
        let owner = if self.transient(ptr) {
            &mut self.temporary
        } else {
            &mut self.retained
        };
        unsafe { owner.deallocate(ptr, alignment) }
    }
}

#[cfg(test)]
mod tests {
    use super::super::PAGE;
    use super::*;
    use std::vec;

    fn layout(bytes: usize) -> Layout {
        Layout::from_size_align(bytes, 16).unwrap()
    }

    #[test]
    fn temporary_work_can_be_discarded_only_when_all_its_allocations_are_gone() {
        let mut bytes = vec![0u8; 17 * PAGE];
        let offset = bytes.as_ptr().align_offset(PAGE);
        let base = bytes[offset..].as_mut_ptr();
        let mut pools = Pools::new();
        let mut committed = PAGE;
        let mut grow = |requested: usize| {
            if requested == 0 {
                return 16 * PAGE;
            }
            if requested <= 16 * PAGE {
                committed = requested.next_multiple_of(PAGE);
            }
            committed
        };
        unsafe {
            assert!(pools.init(base, PAGE));
            let original = pools.allocate(layout(512), &mut grow).unwrap();
            original.as_ptr().write_bytes(0xb7, 512);
            assert!(!pools.begin(16 * PAGE, &mut grow));
            for _ in 0..3 {
                assert!(pools.begin(9 * PAGE, &mut grow));
                assert!(!pools.begin(PAGE, &mut grow));
                let block = pools.allocate(layout(PAGE * 4), &mut grow).unwrap();
                assert!(pools.transient(block));
                block.as_ptr().write_bytes(0x71, PAGE * 4);
                let block = pools
                    .reallocate(block, layout(PAGE * 9), &mut grow)
                    .unwrap();
                assert!(core::slice::from_raw_parts(block.as_ptr(), PAGE * 4)
                    .iter()
                    .all(|&b| b == 0x71));
                assert_eq!(pools.finish(), None);
                assert!(pools
                    .reallocate(original, layout(PAGE * 3), &mut grow)
                    .is_none());
                pools.deallocate(block, 16);
                assert_eq!(pools.finish(), Some(PAGE));
                assert_eq!(pools.finish(), None);
                assert!(core::slice::from_raw_parts(original.as_ptr(), 512)
                    .iter()
                    .all(|&b| b == 0xb7));
            }
            pools.deallocate(original, 16);
            let block = pools.allocate(layout(PAGE * 11), &mut grow).unwrap();
            assert!(!pools.transient(block));
            pools.deallocate(block, 16);
        }
    }

    #[test]
    fn failed_temporary_growth_leaves_the_retained_heap_usable() {
        let mut bytes = vec![0u8; 2 * PAGE];
        let offset = bytes.as_ptr().align_offset(PAGE);
        let mut pools = Pools::new();
        unsafe {
            assert!(pools.init(bytes[offset..].as_mut_ptr(), PAGE));
            assert!(!pools.begin(1, |n| if n == 0 { PAGE * 2 } else { PAGE }));
            assert_eq!(pools.finish(), None);
            let block = pools.allocate(layout(32), |_| panic!()).unwrap();
            pools.deallocate(block, 16);
        }
    }
}
