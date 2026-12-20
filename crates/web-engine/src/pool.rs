mod transient;
#[cfg(test)]
mod workload;

use core::{
    alloc::Layout,
    ptr::{self, NonNull},
};
use rlsf::Tlsf;
#[cfg(not(test))]
pub(crate) use transient::Pools;

type TlsfPool<'a> = Tlsf<'a, u64, u32, 64, 32>;
const PAGE: usize = 4096;
const LIMIT: usize = lumen_page_wire::MAX_HEAP;

pub(super) struct Pool<'a> {
    inner: TlsfPool<'a>,
    base: *mut u8,
    committed: usize,
}

impl<'a> Pool<'a> {
    pub const fn new() -> Self {
        Self {
            inner: TlsfPool::new(),
            base: ptr::null_mut(),
            committed: 0,
        }
    }

    pub unsafe fn init(&mut self, base: *mut u8, len: usize) -> bool {
        if self.committed != 0
            || len == 0
            || len > LIMIT
            || !len.is_multiple_of(PAGE)
            || !(base as usize).is_multiple_of(PAGE)
        {
            return false;
        }
        let Some(block) = NonNull::new(ptr::slice_from_raw_parts_mut(base, len)) else {
            return false;
        };

        if unsafe { self.inner.insert_free_block_ptr(block) }.is_none_or(|n| n.get() != len) {
            return false;
        }
        self.base = base;
        self.committed = len;
        true
    }

    unsafe fn grow(&mut self, extend: &mut impl FnMut(usize) -> usize) -> bool {
        if self.committed == 0 || self.committed >= LIMIT {
            return false;
        }
        let total = extend(self.committed + 1);
        if total <= self.committed || total > LIMIT || !total.is_multiple_of(PAGE) {
            return false;
        }
        let delta = total - self.committed;

        let first = self.base.wrapping_add(self.committed);
        let Some(block) = NonNull::new(ptr::slice_from_raw_parts_mut(first, delta)) else {
            return false;
        };
        let consumed = unsafe { self.inner.append_free_block_ptr(block) };

        self.committed += consumed;
        consumed == delta
    }

    pub unsafe fn allocate(
        &mut self,
        layout: Layout,
        mut extend: impl FnMut(usize) -> usize,
    ) -> Option<NonNull<u8>> {
        if layout.size() > LIMIT {
            return None;
        }
        loop {
            if let Some(p) = self.inner.allocate(layout) {
                return Some(p);
            }

            if !unsafe { self.grow(&mut extend) } {
                return None;
            }
        }
    }

    pub unsafe fn usable_size(ptr: NonNull<u8>) -> usize {
        unsafe { TlsfPool::allocation_usable_size(ptr) }
    }

    pub unsafe fn reallocate(
        &mut self,
        ptr: NonNull<u8>,
        layout: Layout,
        mut extend: impl FnMut(usize) -> usize,
    ) -> Option<NonNull<u8>> {
        if layout.size() > LIMIT {
            return None;
        }
        loop {
            if let Some(p) = unsafe { self.inner.reallocate(ptr, layout) } {
                return Some(p);
            }
            if !unsafe { self.grow(&mut extend) } {
                return None;
            }
        }
    }

    pub unsafe fn deallocate(&mut self, ptr: NonNull<u8>, alignment: usize) {
        unsafe {
            self.inner.deallocate(ptr, alignment);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    fn setup(len: usize) -> (std::vec::Vec<u8>, Pool<'static>) {
        let mut bytes = vec![0; len + PAGE];
        let base = bytes.as_mut_ptr();
        let aligned = base.wrapping_add(base.align_offset(PAGE));
        let mut pool = Pool::new();

        assert!(unsafe { pool.init(aligned, PAGE) });
        (bytes, pool)
    }

    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size, 16).unwrap()
    }

    #[test]
    fn usable_size_survives_rounding_reuse_and_reallocation() {
        let (_storage, mut pool) = setup(16 * PAGE);
        let mut grow = |n: usize| n.next_power_of_two().min(16 * PAGE);
        for n in [1, 15, 16, 17, 47, 48, 49, 1024, 4095, 8192] {
            unsafe {
                let p = pool.allocate(layout(n), &mut grow).unwrap();
                assert_eq!(p.as_ptr() as usize % 16, 0);
                let extra = Pool::usable_size(p);
                assert!(extra >= n && extra <= 16 * PAGE);
                p.as_ptr().write_bytes(0xd3, extra);
                let next = pool.reallocate(p, layout(extra + 128), &mut grow).unwrap();
                assert!(Pool::usable_size(next) >= extra + 128);
                assert!(core::slice::from_raw_parts(next.as_ptr(), extra)
                    .iter()
                    .all(|&b| b == 0xd3));
                pool.deallocate(next, 16);
            }
        }
    }

    #[test]
    fn large_object_crosses_appended_ranges_and_survives_pressure() {
        let (_storage, mut pool) = setup(32 * PAGE);
        let mut commits = 0;
        let mut grow = |minimum: usize| {
            commits += 1;
            minimum.next_power_of_two().min(32 * PAGE)
        };
        unsafe {
            let first = pool.allocate(layout(512), &mut grow).unwrap();
            first.as_ptr().write_bytes(0x71, 512);
            let block = pool.allocate(layout(10 * PAGE), &mut grow).unwrap();
            block.as_ptr().write_bytes(0x82, 10 * PAGE);
            let block = pool
                .reallocate(block, layout(24 * PAGE), &mut grow)
                .unwrap();
            assert!(pool
                .reallocate(block, layout(34 * PAGE), &mut grow)
                .is_none());
            assert!(core::slice::from_raw_parts(block.as_ptr(), 10 * PAGE)
                .iter()
                .all(|&b| b == 0x82));
            assert!(core::slice::from_raw_parts(first.as_ptr(), 512)
                .iter()
                .all(|&b| b == 0x71));
            pool.deallocate(block, 16);
            pool.deallocate(first, 16);
            let reused = pool
                .allocate(layout(31 * PAGE), |_| panic!("unnecessary growth"))
                .unwrap();
            pool.deallocate(reused, 16);
        }
        assert_eq!(commits, 6);
    }

    #[test]
    fn zero_misaligned_and_over_limit_replies_end_the_request() {
        let (_storage, mut pool) = setup(PAGE);
        for bad in [0, PAGE, PAGE + 1, LIMIT + PAGE, usize::MAX] {
            assert!(unsafe { pool.allocate(layout(8 * PAGE), |_| bad) }.is_none());
            assert_eq!(pool.committed, PAGE);
        }
        let small = unsafe { pool.allocate(layout(512), |_| panic!()) }.unwrap();
        unsafe {
            pool.deallocate(small, 16);
        }
    }
}
