use crate::{
    channel::{grow, trim},
    pool::{Pool, Pools},
};
use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    ptr::{self, NonNull},
};
const C_ALIGNMENT: usize = 16;

struct Heap(UnsafeCell<Pools<'static>>);

unsafe impl Sync for Heap {}

#[global_allocator]
static HEAP: Heap = Heap(UnsafeCell::new(Pools::new()));

pub unsafe fn init(address: *mut u8, len: usize) {
    if !unsafe { (*HEAP.0.get()).init(address, len) } {
        crate::channel::fail(9);
    }
}

pub fn temporary(required: usize, work: impl FnOnce() -> Option<()>) -> Option<()> {
    if !unsafe { (*HEAP.0.get()).begin(required, grow) } {
        return None;
    }
    let result = work();
    let Some(retained) = (unsafe { (*HEAP.0.get()).finish() }) else {
        crate::channel::fail(9);
    };
    if !trim(retained) {
        crate::channel::fail(9)
    }
    result
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { (*self.0.get()).allocate(layout, grow) }.map_or(ptr::null_mut(), NonNull::as_ptr)
    }

    unsafe fn dealloc(&self, addr: *mut u8, layout: Layout) {
        if let Some(p) = NonNull::new(addr) {
            unsafe {
                (*self.0.get()).deallocate(p, layout.align());
            }
        }
    }

    unsafe fn realloc(&self, addr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let Some(p) = NonNull::new(addr) else {
            return ptr::null_mut();
        };
        let Ok(next) = Layout::from_size_align(size, layout.align()) else {
            return ptr::null_mut();
        };

        unsafe { (*self.0.get()).reallocate(p, next, grow) }
            .map_or(ptr::null_mut(), NonNull::as_ptr)
    }
}

fn c_layout(bytes: usize) -> Option<Layout> {
    Layout::from_size_align(bytes.max(1), C_ALIGNMENT).ok()
}

#[no_mangle]
pub extern "C" fn malloc(bytes: usize) -> *mut u8 {
    let Some(layout) = c_layout(bytes) else {
        return ptr::null_mut();
    };
    unsafe { HEAP.alloc(layout) }
}

#[no_mangle]
pub extern "C" fn calloc(count: usize, bytes: usize) -> *mut u8 {
    let Some(layout) = count.checked_mul(bytes).and_then(c_layout) else {
        return ptr::null_mut();
    };
    unsafe { HEAP.alloc_zeroed(layout) }
}

#[no_mangle]
pub unsafe extern "C" fn _msize(addr: *mut u8) -> usize {
    NonNull::new(addr).map_or(0, |p| unsafe { Pool::usable_size(p) })
}

#[no_mangle]
pub unsafe extern "C" fn free(addr: *mut u8) {
    if let Some(p) = NonNull::new(addr) {
        unsafe { (*HEAP.0.get()).deallocate(p, C_ALIGNMENT) }
    }
}

#[no_mangle]
pub unsafe extern "C" fn realloc(addr: *mut u8, size: usize) -> *mut u8 {
    let Some(p) = NonNull::new(addr) else {
        return malloc(size);
    };
    if size == 0 {
        unsafe {
            free(addr);
        }
        return ptr::null_mut();
    }
    let Some(layout) = c_layout(size) else {
        return ptr::null_mut();
    };
    unsafe { (*HEAP.0.get()).reallocate(p, layout, grow) }.map_or(ptr::null_mut(), NonNull::as_ptr)
}
