use crate::{channel::grow, pool::Pool};
use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    ptr::{self, NonNull},
};
const C_ALIGNMENT: usize = 16;

struct Heap(UnsafeCell<Pool<'static>>);

unsafe impl Sync for Heap {}

#[global_allocator]
static HEAP: Heap = Heap(UnsafeCell::new(Pool::new()));

pub unsafe fn init(address: *mut u8, len: usize) {
    if !unsafe { (*HEAP.0.get()).init(address, len) } {
        crate::channel::fail(9);
    }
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

fn c_layout(size: usize) -> Option<Layout> {
    Layout::from_size_align(size.max(1).checked_add(C_ALIGNMENT)?, C_ALIGNMENT).ok()
}

unsafe fn payload(base: *mut u8, size: usize) -> *mut u8 {
    if base.is_null() {
        return base;
    }

    unsafe {
        base.cast::<usize>().write(size.max(1));
        base.add(C_ALIGNMENT)
    }
}

#[no_mangle]
pub extern "C" fn malloc(bytes: usize) -> *mut u8 {
    let Some(layout) = c_layout(bytes) else {
        return ptr::null_mut();
    };

    unsafe { payload(HEAP.alloc(layout), bytes) }
}

#[no_mangle]
pub extern "C" fn calloc(count: usize, bytes: usize) -> *mut u8 {
    let Some(size) = count.checked_mul(bytes) else {
        return ptr::null_mut();
    };
    let Some(layout) = c_layout(size) else {
        return ptr::null_mut();
    };

    unsafe { payload(HEAP.alloc_zeroed(layout), size) }
}

#[no_mangle]
pub unsafe extern "C" fn _msize(addr: *mut u8) -> usize {
    if addr.is_null() {
        return 0;
    }

    unsafe { addr.sub(C_ALIGNMENT).cast::<usize>().read() }
}

#[no_mangle]
pub unsafe extern "C" fn free(addr: *mut u8) {
    if !addr.is_null() {
        unsafe {
            let p = NonNull::new_unchecked(addr.sub(C_ALIGNMENT));
            (*HEAP.0.get()).deallocate(p, C_ALIGNMENT);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn realloc(addr: *mut u8, size: usize) -> *mut u8 {
    if addr.is_null() {
        return malloc(size);
    }
    if size == 0 {
        unsafe {
            free(addr);
        }
        return ptr::null_mut();
    }
    let Some(layout) = c_layout(size) else {
        return ptr::null_mut();
    };

    unsafe {
        let p = NonNull::new_unchecked(addr.sub(C_ALIGNMENT));
        let next = (*HEAP.0.get()).reallocate(p, layout, grow);
        payload(next.map_or(ptr::null_mut(), NonNull::as_ptr), size)
    }
}
