use super::Arena;
use core::{
    alloc::{GlobalAlloc, Layout},
    ptr::{self, NonNull},
    sync::atomic::{compiler_fence, Ordering},
};
use lumen_internet::{Client, Heap, LockedHeap};

const CONTROL: usize = 512 * 1024;
const TRANSFER: usize = 6 * 1024 * 1024 - CONTROL;

#[global_allocator]
static HEAP: Allocator = Allocator {
    control: LockedHeap::empty(),
    transfer: LockedHeap::empty(),
};

struct Allocator {
    control: LockedHeap,
    transfer: LockedHeap,
}

fn acquire(pool: &LockedHeap, layout: Layout) -> Option<NonNull<u8>> {
    let mut heap = pool.lock();
    if heap.bottom().is_null() {
        return None;
    }
    heap.allocate_first_fit(layout).ok()
}

unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        acquire(&self.control, layout)
            .or_else(|| acquire(&self.transfer, layout))
            .map_or(ptr::null_mut(), NonNull::as_ptr)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        let pointer = unsafe { NonNull::new_unchecked(pointer) };
        let mut control = self.control.lock();
        let base = control.bottom() as usize;
        if base != 0 && (pointer.as_ptr() as usize).wrapping_sub(base) < CONTROL {
            unsafe {
                control.deallocate(pointer, layout);
            }
        } else {
            drop(control);
            unsafe {
                self.transfer.lock().deallocate(pointer, layout);
            }
        }
    }
}

#[derive(Default)]
struct Region<const BYTES: usize> {
    base: Option<NonNull<u8>>,
}

impl<const BYTES: usize> Region<BYTES> {
    fn attach(&mut self, arena: &mut Arena, pool: &LockedHeap) -> bool {
        if self.base.is_some() {
            return true;
        }
        let Some(bytes) = arena.scratch(BYTES) else {
            return false;
        };
        let address = NonNull::from(&mut *bytes).cast::<u8>();
        let mut heap = pool.lock();
        assert!(heap.bottom().is_null());

        unsafe {
            heap.init(address.as_ptr(), BYTES);
        }
        self.base = Some(address);
        true
    }

    fn detach(&mut self, arena: &mut Arena, pool: &LockedHeap) -> bool {
        let Some(address) = self.base else {
            return false;
        };
        let mut heap = pool.lock();
        if heap.used() != 0 {
            return false;
        }
        assert_eq!(heap.bottom(), address.as_ptr());
        *heap = Heap::empty();
        self.base = None;
        drop(heap);

        let bytes = unsafe {
            address.as_ptr().write_bytes(0, BYTES);
            compiler_fence(Ordering::SeqCst);
            core::slice::from_raw_parts_mut(address.as_ptr(), BYTES)
        };
        arena.release(bytes);
        true
    }

    fn size(&self) -> usize {
        if self.base.is_some() {
            BYTES
        } else {
            0
        }
    }
}

#[derive(Default)]
pub(super) struct NetworkHeap {
    control: Region<CONTROL>,
    transfer: Region<TRANSFER>,
}

impl NetworkHeap {
    pub fn enable(&mut self, arena: &mut Arena) -> bool {
        let ok = self.control.attach(arena, &HEAP.control);
        if ok {
            crate::log!("NETWORK ready_kib={}", self.size_kib());
        }
        ok
    }

    pub fn prepare(&mut self, client: &mut Client, arena: &mut Arena) -> bool {
        if !client.needs_transfer()
            || (self.active() && self.transfer.attach(arena, &HEAP.transfer))
        {
            return true;
        }
        client.cancel();
        false
    }

    pub fn idle(&mut self, arena: &mut Arena) {
        if self.transfer.detach(arena, &HEAP.transfer) {
            crate::log!("NETWORK idle_kib={}", self.size_kib());
        }
    }

    pub fn disable(&mut self, arena: &mut Arena) {
        let size = self.size_kib();
        self.transfer.detach(arena, &HEAP.transfer);
        self.control.detach(arena, &HEAP.control);
        if size != 0 {
            crate::log!(
                "NETWORK released_kib={} remaining_kib={}",
                size - self.size_kib(),
                self.size_kib()
            );
        }
    }

    pub fn size_kib(&self) -> usize {
        (self.control.size() + self.transfer.size()) / 1024
    }

    pub fn active(&self) -> bool {
        self.control.base.is_some()
    }
}
