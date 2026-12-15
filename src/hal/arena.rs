use super::uefi::{Boot, Region, BOOT_BANKS, MAX_BANKS};
use lumen::{
    pages::{Banks, Location},
    profile::vault::{Block, MEMORY_KIB},
};

pub const PAGE: usize = 4096;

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
        let needed = MEMORY_KIB * core::mem::size_of::<Block>() / PAGE;
        let held = self.installer.div_ceil(PAGE);
        self.pool.largest_after_tail(self.source, held) >= needed
            && self.pool.available() + held >= needed + 256
    }

    fn allocate(&mut self, bytes: usize, clear: bool) -> Option<&'static mut [u8]> {
        let pages = bytes.div_ceil(PAGE);
        let Location { bank, page } = self.pool.take(pages, self.protected)?;
        let offset = page * PAGE;
        let capacity = pages * PAGE;
        let address = (self.banks[bank].base + offset) as *mut u8;

        let skip = if clear {
            0
        } else {
            self.initialized[bank].saturating_sub(offset).min(capacity)
        };
        self.initialized[bank] = self.initialized[bank].max(offset + capacity);

        unsafe {
            address.add(skip).write_bytes(0, capacity - skip);
            Some(core::slice::from_raw_parts_mut(address, bytes))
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
        let storage = self.zeroed(bytes)?;
        if self.remaining() < 8 * 1024 * 1024 || (installable && !self.can_install()) {
            self.release(storage);
            return None;
        }
        Some(storage)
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

    pub fn pixels(&mut self, count: usize) -> &'static mut [u32] {
        self.try_pixels(count).expect("boot display too large")
    }

    pub fn unlock_with<T>(&mut self, operation: impl FnOnce(&mut [Block]) -> T) -> Option<T> {
        let protected = core::mem::take(&mut self.protected);
        let work = self.scratch(MEMORY_KIB * core::mem::size_of::<Block>());
        self.protected = protected;
        let bytes = work?;
        let start = bytes.as_mut_ptr().cast::<Block>();
        assert!(start.is_aligned());

        let result = unsafe {
            for i in 0..MEMORY_KIB {
                start.add(i).write(Block::default());
            }
            operation(core::slice::from_raw_parts_mut(start, MEMORY_KIB))
        };
        self.release(bytes);
        Some(result)
    }

    pub fn protect_unlock(&mut self) {
        self.protected = (MEMORY_KIB * core::mem::size_of::<Block>()).div_ceil(PAGE);
        assert!(self.pool.largest(0) >= self.protected);
    }

    pub fn pin<T: 'static>(&mut self, value: T) -> &'static mut T {
        self.try_pin(value).expect("boot arena exhausted")
    }

    pub fn try_pin<T: 'static>(&mut self, value: T) -> Option<&'static mut T> {
        assert!(core::mem::align_of::<T>() <= PAGE && core::mem::size_of::<T>() > 0);
        let slot = self
            .zeroed(core::mem::size_of::<T>())?
            .as_mut_ptr()
            .cast::<T>();

        unsafe {
            slot.write(value);
            Some(&mut *slot)
        }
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
