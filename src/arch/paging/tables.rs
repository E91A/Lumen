use super::{Arena, ADDRESS, ENTRIES, LARGE, LARGE_BYTES, NX, PAGE, PRESENT, USER, WRITE};
use core::ptr;

pub(super) trait TableSource {
    fn take(&mut self) -> Table;
}

pub(super) struct KernelTables<'a> {
    pub(super) arena: &'a mut Arena,
    pub(super) used: usize,
}

impl<'a> KernelTables<'a> {
    pub(super) fn new(arena: &'a mut Arena) -> Self {
        Self { arena, used: 0 }
    }
}

impl TableSource for KernelTables<'_> {
    fn take(&mut self) -> Table {
        assert!(self.used < 160, "kernel page table limit");
        self.used += 1;
        Table(self.arena.bytes(PAGE).as_mut_ptr().cast())
    }
}

pub(super) struct Pool {
    start: *mut u8,
    pub(super) used: usize,
    count: usize,
}

impl Pool {
    pub(super) fn capacity_bytes(&self) -> usize {
        self.count * PAGE
    }

    pub(super) fn reserve(arena: &mut Arena, count: usize) -> Option<Self> {
        Some(Self {
            start: arena.scratch(count * PAGE)?.as_mut_ptr(),
            used: 0,
            count,
        })
    }

    pub(super) fn release(self, arena: &mut Arena) {
        use zeroize::Zeroize;
        let bytes = unsafe { core::slice::from_raw_parts_mut(self.start, self.capacity_bytes()) };
        bytes.zeroize();
        arena.release(bytes);
    }
}

impl TableSource for Pool {
    fn take(&mut self) -> Table {
        assert!(self.used < self.count, "page table pool exhausted");

        let page = unsafe { self.start.add(PAGE * self.used) };
        self.used += 1;
        unsafe {
            ptr::write_bytes(page, 0, PAGE);
        }
        Table(page.cast())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Table(pub(super) *mut u64);

impl Table {
    pub(super) fn address(self) -> u64 {
        self.0 as u64
    }

    pub(super) fn set(self, slot: usize, value: u64) {
        assert!(slot < ENTRIES);

        unsafe {
            self.0.add(slot).write_volatile(value);
        }
    }

    pub(super) fn get(self, slot: usize) -> u64 {
        assert!(slot < ENTRIES);
        unsafe { self.0.add(slot).read_volatile() }
    }

    fn child(self, slot: usize, pool: &mut impl TableSource) -> Self {
        let entry = self.get(slot);
        if entry & PRESENT != 0 {
            assert_eq!(entry & LARGE, 0, "overlap with a large data page");
            return Self((entry & ADDRESS) as *mut u64);
        }
        let next = pool.take();

        self.set(slot, next.address() | PRESENT | WRITE | USER);
        next
    }

    fn directory(self, pool: &mut impl TableSource, va: usize) -> Self {
        self.child((va >> 39) & 511, pool)
            .child((va >> 30) & 511, pool)
    }

    pub(super) fn leaf(self, pool: &mut impl TableSource, va: usize) -> Self {
        self.directory(pool, va).child((va >> 21) & 511, pool)
    }

    pub(super) fn map(self, pool: &mut impl TableSource, va: usize, pa: usize, flags: u64) {
        assert!((va | pa).is_multiple_of(PAGE));
        assert!(flags & WRITE == 0 || flags & NX != 0, "write + execute");
        self.leaf(pool, va)
            .set((va >> 12) & 511, pa as u64 | flags | PRESENT);
    }

    pub(super) fn map_pages(
        self,
        pool: &mut impl TableSource,
        mut va: usize,
        mut pa: usize,
        bytes: usize,
        flags: u64,
    ) {
        assert!((va | pa | bytes).is_multiple_of(PAGE));
        assert!(flags & WRITE == 0 || flags & NX != 0, "write + execute");
        let end = va + bytes;
        while va < end {
            let leaf = self.leaf(pool, va);
            let slot = (va >> 12) & 511;
            let count = ((end - va) / PAGE).min(ENTRIES - slot);
            for index in slot..slot + count {
                leaf.set(index, pa as u64 | flags | PRESENT);
                pa += PAGE;
            }
            va += count * PAGE;
        }
    }

    pub(super) fn identity(
        self,
        pool: &mut KernelTables<'_>,
        start: usize,
        bytes: usize,
        flags: u64,
    ) {
        let base = start & !(PAGE - 1);
        let end = (start + bytes).next_multiple_of(PAGE);
        assert!(base >= PAGE && end <= 1 << 40);
        self.map_pages(pool, base, base, end - base, flags);
    }

    pub(super) fn ram(self, pool: &mut KernelTables<'_>, base: usize, bytes: usize, flags: u64) {
        let end = base + bytes;
        assert!(base >= PAGE && end <= 1 << 40);
        assert!((base | bytes).is_multiple_of(PAGE));
        assert!(flags & WRITE == 0 || flags & NX != 0, "write + execute");
        let mut address = base.next_multiple_of(LARGE_BYTES).min(end);
        self.map_pages(pool, base, base, address - base, flags);
        while end - address >= LARGE_BYTES {
            let directory = self.directory(pool, address);
            let slot = (address >> 21) & 511;
            assert_eq!(directory.get(slot) & PRESENT, 0);
            directory.set(slot, address as u64 | flags | LARGE | PRESENT);
            address += LARGE_BYTES;
        }
        self.map_pages(pool, address, address, end - address, flags);
    }
}
