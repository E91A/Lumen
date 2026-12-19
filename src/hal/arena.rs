use super::uefi::{Boot, Region, BOOT_BANKS, MAX_BANKS};
use core::{
    mem::{align_of, size_of, MaybeUninit},
    ops::{Deref, DerefMut},
};
use lumen::{
    pages::{Banks, Location},
    profile::vault::{Block, MEMORY_KIB},
};
use zeroize::Zeroize;

pub const PAGE: usize = 4096;
const UNLOCK_BYTES: usize = MEMORY_KIB * size_of::<Block>();
const UNLOCK_PAGES: usize = UNLOCK_BYTES / PAGE;
const _: () = assert!(UNLOCK_BYTES.is_multiple_of(PAGE) && align_of::<Block>() <= PAGE);

#[must_use]
pub struct OwnedPin<T: 'static> {
    value: &'static mut T,
    at: Location,
}

impl<T> Deref for OwnedPin<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.value
    }
}

impl<T> DerefMut for OwnedPin<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.value
    }
}

pub struct Arena {
    banks: [Region; MAX_BANKS],
    pool: Banks<MAX_BANKS>,
    source: usize,
    installer: usize,
    initialized: [usize; MAX_BANKS],
    protected: usize,
}

impl Arena {
    pub unsafe fn from_boot(boot: &Boot) -> Self {
        let banks = boot.banks;
        let counts = core::array::from_fn(|i| {
            let bank = banks[i];
            assert!(bank.base.is_multiple_of(PAGE) && bank.bytes.is_multiple_of(PAGE));
            if i < BOOT_BANKS {
                bank.bytes / PAGE
            } else {
                0
            }
        });
        let source = boot.source_bank;
        let pinned = (boot.source_bytes > 0).then_some((source, boot.source_bytes.div_ceil(PAGE)));
        let pool = Banks::new(counts, pinned);
        let mut initialized = [0; MAX_BANKS];
        if pinned.is_none() && boot.record.bytes <= banks[source].bytes {
            let prefix = boot.record.bytes.next_multiple_of(PAGE);
            assert!(prefix <= banks[source].bytes);
            if prefix > boot.record.bytes {
                let end = banks[source].base + boot.record.bytes;
                unsafe {
                    (end as *mut u8).write_bytes(0, prefix - boot.record.bytes);
                }
            }
            initialized[source] = prefix;
        }
        Self {
            banks,
            pool,
            source,
            installer: boot.source_bytes,
            initialized,
            protected: 0,
        }
    }

    pub unsafe fn activate_firmware_pages(&mut self) {
        for (index, bank) in self.banks.iter().enumerate().skip(BOOT_BANKS) {
            if bank.bytes != 0 {
                assert!(self.pool.attach(index, bank.bytes / PAGE));
            }
        }
        crate::log!(
            "KERNEL page pool={}KiB banks={}",
            (self.available() + self.allocated()) / 1024,
            self.banks.iter().filter(|r| r.bytes > 0).count()
        );
    }

    pub fn installer(&self) -> &[u8] {
        if self.installer == 0 {
            return &[];
        }
        let bank = self.banks[self.source];
        let offset = bank.bytes - self.installer.next_multiple_of(PAGE);

        unsafe { core::slice::from_raw_parts((bank.base + offset) as *const u8, self.installer) }
    }

    pub fn finish_setup(&mut self) {
        if self.installer != 0 {
            let bank = self.source;
            let pages = self.installer.div_ceil(PAGE);
            let page = self.banks[bank].bytes / PAGE - pages;
            assert!(self.pool.release(Location { bank, page }, pages));
            self.installer = 0;
        }
    }

    pub fn can_install(&self) -> bool {
        let held = self.installer.div_ceil(PAGE);
        self.pool.available() + held >= UNLOCK_PAGES + 256
            && self.pool.largest_after_tail(self.source, held) >= UNLOCK_PAGES
    }

    fn address(&self, at: Location) -> *mut u8 {
        (self.banks[at.bank].base + at.page * PAGE) as *mut u8
    }

    fn mark_initialized(&mut self, at: Location, capacity: usize) {
        let end = at.page * PAGE + capacity;
        self.initialized[at.bank] = self.initialized[at.bank].max(end);
    }

    fn allocate(&mut self, bytes: usize, clear: bool) -> Option<&'static mut [u8]> {
        let at = self.pool.take(bytes.div_ceil(PAGE), self.protected)?;
        Some(self.initialize(at, bytes, clear))
    }

    fn initialize(&mut self, at: Location, bytes: usize, clear: bool) -> &'static mut [u8] {
        let capacity = bytes.next_multiple_of(PAGE);
        let address = self.address(at);
        let skip = if clear {
            0
        } else {
            self.initialized[at.bank]
                .saturating_sub(at.page * PAGE)
                .min(capacity)
        };
        unsafe {
            if skip < capacity {
                address.add(skip).write_bytes(0, capacity - skip);
            }
            self.mark_initialized(at, capacity);
            core::slice::from_raw_parts_mut(address, bytes)
        }
    }

    pub fn zeroed(&mut self, len: usize) -> Option<&'static mut [u8]> {
        self.allocate(len, true)
    }

    pub fn bytes(&mut self, len: usize) -> &'static mut [u8] {
        self.zeroed(len).expect("boot arena exhausted")
    }

    pub fn attachment(&mut self, len: usize) -> Option<&'static mut [u8]> {
        let bytes = len.checked_next_multiple_of(PAGE)?;
        if bytes.checked_add(56 * 1024 * 1024)? > self.available() {
            return None;
        }
        let installable = self.can_install();
        let pages = bytes / PAGE;
        let at = self.pool.take(pages, self.protected)?;
        if self.remaining() < 8 * 1024 * 1024 || (installable && !self.can_install()) {
            assert!(self.pool.release(at, pages));
            return None;
        }
        Some(self.initialize(at, bytes, true))
    }

    pub fn scratch(&mut self, len: usize) -> Option<&'static mut [u8]> {
        self.allocate(len, false)
    }

    fn location<T>(&self, storage: &mut [T]) -> Location {
        let bytes = core::mem::size_of_val(storage);

        assert!(bytes.is_multiple_of(PAGE));
        let address = storage.as_mut_ptr() as usize;
        let (bank, r) = self
            .banks
            .iter()
            .enumerate()
            .find(|(_, r)| {
                address >= r.base
                    && address
                        .checked_add(bytes)
                        .is_some_and(|end| end <= r.base + r.bytes)
            })
            .expect("foreign pages");
        let offset = address - r.base;
        assert!(offset.is_multiple_of(PAGE));
        Location {
            bank,
            page: offset / PAGE,
        }
    }

    pub fn expand(&mut self, storage: &'static mut [u8], len: usize) -> &'static mut [u8] {
        let old = storage.len();
        if old == 0 || len <= old || !len.is_multiple_of(PAGE) {
            return storage;
        }
        let at = self.location(storage);
        if !self
            .pool
            .extend(at, old / PAGE, (len - old) / PAGE, self.protected)
        {
            return storage;
        }
        let end = at.page * PAGE + len;
        let bank = at.bank;
        let base = self.banks[bank].base;
        let initialized = self.initialized[bank];

        unsafe {
            if end > initialized {
                assert!(initialized >= at.page * PAGE + old);
                ((base + initialized) as *mut u8).write_bytes(0, end - initialized);
                self.initialized[bank] = end;
            }
            core::slice::from_raw_parts_mut((base + at.page * PAGE) as *mut u8, len)
        }
    }

    fn give_back<T>(&mut self, storage: &'static mut [T]) {
        if storage.is_empty() {
            return;
        }
        let at = self.location(storage);
        assert!(self
            .pool
            .release(at, core::mem::size_of_val(storage) / PAGE));
    }

    pub fn release(&mut self, storage: &'static mut [u8]) {
        self.give_back(storage);
    }

    pub fn release_pixels(&mut self, storage: &'static mut [u32]) {
        self.give_back(storage);
    }

    pub fn try_pixels(&mut self, count: usize) -> Option<&'static mut [u32]> {
        let bytes = self.allocate(count.checked_mul(4)?, true)?;

        Some(unsafe { core::slice::from_raw_parts_mut(bytes.as_mut_ptr().cast(), count) })
    }

    pub fn frame(&mut self, count: usize) -> Option<&'static mut [u32]> {
        self.try_pixels(count.checked_next_multiple_of(PAGE / 4)?)
    }

    pub fn icon_storage(&mut self, count: usize) -> Option<&'static mut [u32]> {
        let pixels = count.checked_next_multiple_of(PAGE / 4)?;
        if self.remaining().saturating_sub(4 * 1024 * 1024) < pixels.checked_mul(4)? {
            return None;
        }
        self.try_pixels(pixels)
    }

    pub fn pixels(&mut self, count: usize) -> &'static mut [u32] {
        self.try_pixels(count).expect("boot display too large")
    }

    pub fn unlock_with<T>(&mut self, operation: impl FnOnce(&mut [Block]) -> T) -> Option<T> {
        let at = self.pool.take(UNLOCK_PAGES, 0)?;
        let start = self.address(at).cast::<Block>();
        let blocks = unsafe {
            for i in 0..MEMORY_KIB {
                start.add(i).write(Block::default());
            }
            core::slice::from_raw_parts_mut(start, MEMORY_KIB)
        };
        self.mark_initialized(at, UNLOCK_BYTES);
        let result = operation(blocks);
        assert!(self.pool.release(at, UNLOCK_PAGES));
        Some(result)
    }

    pub fn protect_unlock(&mut self) {
        self.protected = UNLOCK_PAGES;
        assert!(self.pool.largest(0) >= self.protected);
    }

    pub fn pin<T: 'static>(&mut self, value: T) -> &'static mut T {
        self.try_pin(value).expect("boot arena exhausted")
    }

    pub fn try_pin<T: 'static>(&mut self, value: T) -> Option<&'static mut T> {
        Some(self.try_pin_owned(value)?.value)
    }

    pub fn try_pin_owned<T: 'static>(&mut self, value: T) -> Option<OwnedPin<T>> {
        assert!(align_of::<T>() <= PAGE && size_of::<T>() > 0);
        let pages = size_of::<T>().div_ceil(PAGE);
        let at = self.pool.take(pages, self.protected)?;
        let slot = self.address(at).cast::<T>();
        unsafe {
            slot.write(value);
            self.mark_initialized(at, pages * PAGE);
            Some(OwnedPin {
                value: &mut *slot,
                at,
            })
        }
    }

    pub fn release_pin<T>(&mut self, owned: OwnedPin<T>) {
        let OwnedPin { value, at } = owned;
        let pages = size_of::<T>().div_ceil(PAGE);
        let address = self.address(at);
        assert_eq!(address.cast::<T>(), core::ptr::from_mut(value));
        unsafe {
            core::ptr::drop_in_place(value);
            core::slice::from_raw_parts_mut(address.cast::<MaybeUninit<u8>>(), pages * PAGE)
                .zeroize();
        }
        assert!(self.pool.release(at, pages));
    }

    pub fn cache_wallpaper(&self) -> bool {
        self.banks.iter().map(|b| b.bytes).sum::<usize>() >= 36 * 1024 * 1024
    }

    pub fn available(&self) -> usize {
        self.pool.available().saturating_sub(self.protected) * PAGE
    }

    pub fn remaining(&self) -> usize {
        self.pool.largest(self.protected) * PAGE
    }

    pub fn allocated(&self) -> usize {
        self.pool.used() * PAGE
    }

    pub fn peak(&self) -> usize {
        self.pool.peak() * PAGE
    }
}
