use core::mem::{align_of, size_of};

pub struct Registers<const SIZE: usize>(usize);

impl<const SIZE: usize> Registers<SIZE> {
    pub unsafe fn from_mapping(base: usize) -> Self {
        assert!(SIZE >= 4 && SIZE.is_power_of_two() && base.is_multiple_of(SIZE));
        Self(base)
    }

    pub fn windows<const STRIDE: usize, const COUNT: usize>(
        self,
        offset: usize,
    ) -> [Registers<STRIDE>; COUNT] {
        assert!(STRIDE >= 4 && STRIDE.is_power_of_two() && offset.is_multiple_of(STRIDE));
        assert!(offset <= SIZE && COUNT <= (SIZE - offset) / STRIDE);
        core::array::from_fn(|i| Registers(self.0 + offset + i * STRIDE))
    }

    fn at<T>(&self, offset: usize) -> *mut T {
        assert!(offset <= SIZE - size_of::<T>() && offset.is_multiple_of(align_of::<T>()));
        (self.0 + offset) as *mut T
    }

    pub fn read8(&self, offset: usize) -> u8 {
        unsafe { self.at::<u8>(offset).read_volatile() }
    }

    pub fn read16(&self, offset: usize) -> u16 {
        unsafe { self.at::<u16>(offset).read_volatile() }
    }

    pub fn read32(&self, offset: usize) -> u32 {
        unsafe { self.at::<u32>(offset).read_volatile() }
    }

    pub fn write8(&self, offset: usize, value: u8) {
        unsafe {
            self.at::<u8>(offset).write_volatile(value);
        }
    }

    pub fn write16(&self, offset: usize, value: u16) {
        unsafe {
            self.at::<u16>(offset).write_volatile(value);
        }
    }

    pub fn write32(&self, offset: usize, value: u32) {
        unsafe {
            self.at::<u32>(offset).write_volatile(value);
        }
    }

    pub fn wait16(&self, offset: usize, mask: u16, bits: u16) -> bool {
        for _ in 0..1024 {
            if self.read16(offset) & mask == bits {
                return true;
            }
            core::hint::spin_loop();
        }
        false
    }
}
