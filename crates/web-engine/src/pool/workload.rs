use super::{transient::Pools, Pool, LIMIT, PAGE};
use core::{alloc::Layout, ptr::NonNull};
use std::vec;

struct Record {
    ptr: NonNull<u8>,
    layout: Layout,
    byte: u8,
}

impl Record {
    unsafe fn check(&self) {
        assert!((self.ptr.as_ptr() as usize).is_multiple_of(self.layout.align()));
        let data = unsafe { core::slice::from_raw_parts(self.ptr.as_ptr(), self.layout.size()) };
        assert!(data.iter().all(|&b| b == self.byte));
    }
}

fn storage(usable: usize) -> (std::vec::Vec<u8>, *mut u8) {
    let mut buffer = vec![0u8; usable + PAGE];
    let begin = buffer.as_mut_ptr();
    let base = begin.wrapping_add(begin.align_offset(PAGE));
    (buffer, base)
}

#[test]
fn mixed_sizes_keep_alignment_and_contents_during_reuse_and_exhaustion() {
    const CAP: usize = 256 * PAGE;
    let (_bytes, base) = storage(CAP);
    let mut pools = Pools::new();
    let mut objects: std::vec::Vec<Option<Record>> = (0..2048).map(|_| None).collect();
    let mut committed = 16 * PAGE;
    let mut grow = |n: usize| {
        committed = n.next_multiple_of(16 * PAGE).min(CAP);
        committed
    };
    let mut seed = 0xfe13_1fa7u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize
    };
    let sizes = [
        1, 7, 16, 17, 24, 31, 32, 33, 47, 48, 49, 56, 64, 65, 72, 79, 80, 81, 95, 96, 104, 112,
        113, 127, 128, 129, 256, 511, 4097, 8192,
    ];
    let mut failed = 0usize;
    unsafe {
        assert!(pools.init(base, 16 * PAGE));
        for turn in 1..=60000 {
            let at = next() % objects.len();
            let entry = &mut objects[at];
            let alignment = entry.as_ref().map_or_else(
                || {
                    if next() % 3 == 0 {
                        1 << (next() % 9)
                    } else {
                        16
                    }
                },
                |old| old.layout.align(),
            );
            let size = sizes[next() % sizes.len()];
            let layout = Layout::from_size_align(size, alignment).unwrap();
            let ptr = if let Some(old) = entry.take() {
                old.check();
                if next() % 4 == 0 {
                    pools.deallocate(old.ptr, alignment);
                    continue;
                }
                let Some(ptr) = pools.reallocate(old.ptr, layout, &mut grow) else {
                    failed += 1;
                    old.check();
                    *entry = Some(old);
                    continue;
                };
                let n = old.layout.size().min(size);
                let bytes = core::slice::from_raw_parts(ptr.as_ptr(), n);
                assert!(bytes.iter().all(|&b| b == old.byte));
                ptr
            } else if let Some(ptr) = pools.allocate(layout, &mut grow) {
                ptr
            } else {
                failed += 1;
                continue;
            };
            assert!((ptr.as_ptr() as usize).is_multiple_of(alignment));
            if alignment == 16 {
                assert!(Pool::usable_size(ptr) >= size);
            }
            let byte = turn as u8;
            ptr.as_ptr().write_bytes(byte, size);
            *entry = Some(Record { ptr, layout, byte });
        }
        assert!(failed > 0);
        for record in objects.into_iter().flatten() {
            record.check();
            pools.deallocate(record.ptr, record.layout.align());
        }
        let whole = Layout::from_size_align(CAP * 15 / 16, 16).unwrap();
        let recovered = pools.allocate(whole, &mut grow).unwrap();
        pools.deallocate(recovered, 16);
    }
}

#[test]
fn small_retained_blocks_survive_temporary_work_and_failed_reallocation() {
    const RETAINED: usize = 64 * PAGE;
    let (_bytes, base) = storage(2 * RETAINED);
    let mut pools = Pools::new();
    let layout = |size| Layout::from_size_align(size, 16).unwrap();
    let grow = |n: usize| {
        if n == 0 {
            2 * RETAINED
        } else {
            n.next_multiple_of(PAGE)
        }
    };
    unsafe {
        assert!(pools.init(base, RETAINED));
        let p = pools.allocate(layout(17), |_| panic!()).unwrap();
        let usable = Pool::usable_size(p);
        assert!(usable >= 17);
        p.as_ptr().write_bytes(0xad, usable);
        assert!(pools
            .reallocate(p, layout(LIMIT + 1), |_| panic!())
            .is_none());
        assert_eq!(Pool::usable_size(p), usable);
        assert!(pools.begin(PAGE, grow));
        let temp = pools.allocate(layout(36), grow).unwrap();
        let grown = pools.reallocate(p, layout(111), grow).unwrap();
        assert_eq!(pools.finish(), None);
        pools.deallocate(temp, 16);
        assert_eq!(pools.finish(), Some(RETAINED));
        assert!(core::slice::from_raw_parts(grown.as_ptr(), usable)
            .iter()
            .all(|&byte| byte == 0xad));
        pools.deallocate(grown, 16);
    }
}
