use super::arena::Arena;
use core::mem::{align_of, size_of};

pub struct Buffer {
    data: *mut u8,
    len: usize,
}

impl Buffer {
    pub fn new(arena: &mut Arena, len: usize) -> Self {
        Self::try_new(arena, len).expect("DMA allocation failed")
    }

    pub fn try_new(arena: &mut Arena, len: usize) -> Option<Self> {
        if len < 4 {
            return None;
        }
        let data = arena.zeroed(len)?.as_mut_ptr();
        assert!(data as usize + len <= 1_usize << 32);
        Some(Self { data, len })
    }

    pub fn region(&self, offset: usize, bytes: usize) -> Option<(u32, u32)> {
        if bytes == 0 || offset.checked_add(bytes)? > self.len {
            return None;
        }
        Some((
            self.address().checked_add(u32::try_from(offset).ok()?)?,
            u32::try_from(bytes).ok()?,
        ))
    }

    pub fn address(&self) -> u32 {
        self.data as u32
    }

    fn slot<T>(&self, offset: usize) -> *mut T {
        assert!(offset <= self.len - size_of::<T>() && offset.is_multiple_of(align_of::<T>()));
        self.data.wrapping_add(offset).cast()
    }

    pub fn byte(&self, offset: usize) -> u8 {
        unsafe { self.slot::<u8>(offset).read_volatile() }
    }

    pub fn word(&self, offset: usize) -> u16 {
        unsafe { self.slot::<u16>(offset).read_volatile() }
    }

    pub fn dword(&self, offset: usize) -> u32 {
        unsafe { self.slot::<u32>(offset).read_volatile() }
    }

    pub fn set_word(&mut self, offset: usize, value: u16) {
        unsafe {
            self.slot::<u16>(offset).write_volatile(value);
        }
    }

    pub fn set(&mut self, offset: usize, value: u32) {
        unsafe {
            self.slot::<u32>(offset).write_volatile(value);
        }
    }

    pub fn copy_from(&mut self, offset: usize, data: &[u8]) {
        assert!(offset <= self.len && data.len() <= self.len - offset);

        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), self.data.add(offset), data.len());
        }
        core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::Release);
    }

    pub fn copy_into(&self, offset: usize, output: &mut [u8]) {
        assert!(offset <= self.len && output.len() <= self.len - offset);

        core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::Acquire);

        unsafe {
            core::ptr::copy_nonoverlapping(
                self.data.add(offset),
                output.as_mut_ptr(),
                output.len(),
            );
        }
    }
}
