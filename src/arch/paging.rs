use super::descriptors;
use crate::hal::{
    arena::{Arena, PAGE},
    graphics::Driver,
    pci::Bus,
    uefi::Boot,
};
use core::{arch::asm, ptr};

const PRESENT: u64 = 1;
const WRITE: u64 = 2;
const USER: u64 = 4;
const NX: u64 = 1 << 63;
const ADDRESS: u64 = 0x000f_ffff_ffff_f000;
const DATA: u64 = WRITE | NX;
const LARGE: u64 = 1 << 7;
const LARGE_BYTES: usize = 2 * 1024 * 1024;
const ENTRIES: usize = PAGE / 8;
const ENTRY_SLOT: usize = descriptors::ENTRY >> 39;
#[cfg(feature = "diagnostics")]
pub const ENTRY_ADDRESS: usize = descriptors::ENTRY;
const _: () = assert!(ENTRY_SLOT > 1 && ENTRY_SLOT < 256);

#[derive(Clone, Copy)]
struct Table(*mut u64);

impl Table {
    fn address(self) -> u64 {
        self.0 as u64
    }

    fn set(self, slot: usize, value: u64) {
        assert!(slot < ENTRIES);

        unsafe {
            self.0.add(slot).write_volatile(value);
        }
    }

    fn get(self, slot: usize) -> u64 {
        assert!(slot < ENTRIES);
        unsafe { self.0.add(slot).read_volatile() }
    }

    fn child(self, slot: usize, pool: &mut Pool) -> Self {
        let entry = self.get(slot);
        if entry & PRESENT != 0 {
            assert_eq!(entry & LARGE, 0, "overlap with a large data page");
            return Self((entry & ADDRESS) as *mut u64);
        }
        let next = pool.take();

        self.set(slot, next.address() | PRESENT | WRITE | USER);
        next
    }

    fn map(self, pool: &mut Pool, va: usize, pa: usize, flags: u64) {
        assert!((va | pa).is_multiple_of(PAGE));
        assert!(flags & WRITE == 0 || flags & NX != 0, "write + execute");
        let mut table = self;
        for shift in [39, 30, 21] {
            table = table.child((va >> shift) & 511, pool);
        }
        table.set((va >> 12) & 511, pa as u64 | flags | PRESENT);
    }

    fn identity(self, pool: &mut Pool, start: usize, bytes: usize, flags: u64) {
        let base = start & !(PAGE - 1);
        assert!(base >= PAGE && start + bytes <= 1 << 40);
        for p in (base..start + bytes).step_by(PAGE) {
            self.map(pool, p, p, flags);
        }
    }

    fn data_pool(self, pool: &mut Pool, base: usize, len: usize) {
        assert!(base >= PAGE && (base | len).is_multiple_of(PAGE));
        let end = base
            .checked_add(len)
            .filter(|&v| v <= 1 << 32)
            .expect("physical pool range");
        let mut address = base;
        while address < end {
            if address.is_multiple_of(LARGE_BYTES) && end - address >= LARGE_BYTES {
                let pd = self
                    .child((address >> 39) & 511, pool)
                    .child((address >> 30) & 511, pool);
                let slot = (address >> 21) & 511;
                assert_eq!(pd.get(slot) & PRESENT, 0);
                pd.set(slot, address as u64 | DATA | LARGE | PRESENT);
                address += LARGE_BYTES;
            } else {
                self.map(pool, address, address, DATA);
                address += PAGE;
            }
        }
    }

    fn map_entry(self, pool: &mut Pool, entry: &descriptors::Entry) {
        use descriptors::{CONFIG, EMERGENCY, ENTRY, INTERRUPTS, STACK, STACK_PAGES};
        assert_eq!(self.get(ENTRY_SLOT), 0);
        self.map(pool, ENTRY, entry.code, 0);
        self.map(pool, CONFIG, entry.config, DATA);
        self.map(pool, INTERRUPTS, entry.interrupts, NX);
        for offset in (0..STACK_PAGES * PAGE).step_by(PAGE) {
            self.map(pool, STACK + offset, entry.stack + offset, DATA);
            self.map(pool, EMERGENCY + offset, entry.emergency + offset, DATA);
        }
        self.set(ENTRY_SLOT, self.get(ENTRY_SLOT) & !USER);
    }

    #[cfg(feature = "diagnostics")]
    fn verify_entry(self, entry: &descriptors::Entry) {
        use descriptors::{CONFIG, EMERGENCY, ENTRY, INTERRUPTS, STACK, STACK_PAGES, STACK_TOP};
        let upper = self.get(ENTRY_SLOT);
        assert_eq!(upper & (PRESENT | USER | LARGE), PRESENT);
        let mut branch = Table((upper & ADDRESS) as *mut u64);
        for _ in 0..2 {
            for i in 1..ENTRIES {
                assert_eq!(branch.get(i), 0);
            }
            let link = branch.get(0);
            assert_eq!(link & (PRESENT | LARGE), PRESENT);
            branch = Table((link & ADDRESS) as *mut u64);
        }
        let mut count = 0;
        for i in 0..ENTRIES {
            let address = ENTRY + i * PAGE;
            let leaf = branch.get(i);
            let expected = match address {
                ENTRY => Some((entry.code, 0)),
                CONFIG => Some((entry.config, NX)),
                INTERRUPTS => Some((entry.interrupts, NX)),
                n if (STACK..STACK_TOP).contains(&n) => Some((entry.stack + (n - STACK), DATA)),
                n if (EMERGENCY..EMERGENCY + PAGE * STACK_PAGES).contains(&n) => {
                    Some((entry.emergency + (n - EMERGENCY), DATA))
                }
                _ => None,
            };
            if let Some((physical, flags)) = expected {
                assert_eq!(
                    leaf & (PRESENT | USER | WRITE | NX | ADDRESS),
                    physical as u64 | flags | PRESENT
                );
                count += 1;
            } else {
                assert_eq!(leaf, 0);
            }
        }
        crate::log!("TEST entry-map=pass pages={}", count);
    }

    #[cfg(feature = "diagnostics")]
    fn verify_pool(self, base: usize, len: usize) {
        let mut large = 0;
        for address in (base..base + len).step_by(PAGE) {
            let mut table = self;
            for shift in [39, 30, 21, 12] {
                let entry = table.get((address >> shift) & 511);
                assert_ne!(entry & PRESENT, 0);
                if shift == 12 || entry & LARGE != 0 {
                    assert!(matches!(shift, 12 | 21));
                    assert_eq!(entry & (USER | DATA), DATA);
                    let mask = (1u64 << shift) - 1;
                    assert_eq!(entry & ADDRESS & !mask, address as u64 & !mask);
                    if shift == 21 && address.is_multiple_of(LARGE_BYTES) {
                        assert!(address >= base && address + LARGE_BYTES <= base + len);
                        large += 1;
                    }
                    break;
                }
                table = Self((entry & ADDRESS) as *mut u64);
            }
        }
        crate::log!(
            "TEST kernel-pool=pass large={} checked={}",
            large,
            len / PAGE
        );
    }

    unsafe fn activate(self) {
        asm!("mov cr3, {}", in(reg) self.address(), options(nostack));
    }
}

struct Pool {
    start: *mut u8,
    used: usize,
    count: usize,
}

impl Pool {
    fn new(arena: &mut Arena, count: usize) -> Self {
        Self {
            start: arena
                .scratch(count * PAGE)
                .expect("page table workspace")
                .as_mut_ptr(),
            used: 0,
            count,
        }
    }

    fn finish(self, arena: &mut Arena) -> usize {
        if self.used < self.count {
            let free = unsafe {
                core::slice::from_raw_parts_mut(
                    self.start.add(PAGE * self.used),
                    PAGE * (self.count - self.used),
                )
            };
            arena.release(free);
        }
        self.used
    }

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

pub struct KernelMap {
    root: Table,
    pub table_pages: usize,
    #[cfg(any(feature = "diagnostics", feature = "trace-apps"))]
    stack: usize,
    pub storage: crate::hal::storage::Controllers,
    pub usb: Option<crate::hal::usb::Registers>,
    pub hda: Option<crate::hal::audio::Registers>,
    pub lan: Option<crate::hal::network::Mapping>,
    pub gpu: Option<crate::hal::graphics::Registers>,
    pub fifo: Option<crate::hal::graphics::Fifo>,
}

impl KernelMap {
    pub unsafe fn install(
        boot: &'static Boot,
        arena: &mut Arena,
        display: &Driver,
        bus: &Bus,
    ) -> Self {
        let mut pool = Pool::new(arena, 160);
        let root = pool.take();
        for bank in boot.banks.iter().filter(|r| r.bytes != 0) {
            root.data_pool(&mut pool, bank.base, bank.bytes);
        }
        root.identity(
            &mut pool,
            boot.stack + PAGE,
            super::super::hal::uefi::STACK_PAGES * PAGE,
            DATA,
        );
        root.identity(
            &mut pool,
            boot as *const _ as usize,
            core::mem::size_of::<Boot>(),
            NX,
        );
        let v = boot.video;
        let aperture = display.mapped_bytes();
        root.identity(&mut pool, v.address, aperture, DATA);
        let mut reserved = [None; 8];
        let mut map_registers = |address: Option<usize>, size: usize| {
            let base = address?;

            let clear =
                |address: usize, bytes: usize| base + size <= address || address + bytes <= base;
            if !clear(v.address, aperture)
                || !clear(boot.image, boot.image_bytes)
                || boot.banks.iter().any(|r| !clear(r.base, r.bytes))
                || !clear(boot.stack, (crate::hal::uefi::STACK_PAGES + 1) * PAGE)
                || !clear(boot as *const _ as usize, core::mem::size_of::<Boot>())
                || reserved
                    .iter()
                    .flatten()
                    .any(|&(address, length)| !clear(address, length))
            {
                return None;
            }

            root.identity(&mut pool, base, size, DATA | (1 << 4) | (1 << 3));
            *reserved.iter_mut().find(|r| r.is_none())? = Some((base, size));
            Some(base)
        };
        let hda = map_registers(
            bus.audio
                .filter(|f| f.is_hda())
                .and_then(|f| f.memory_base(0x4000)),
            0x4000,
        )
        .map(|base| crate::hal::audio::Registers::from_mapping(base));
        let lan = bus.network.and_then(|card| {
            use crate::hal::{
                network::{Mapping, Registers},
                virtio,
            };
            if card.is_intel_lan() {
                let base = map_registers(card.memory_base(0x20000), 0x20000)?;
                Some(Mapping::Intel(Registers::from_mapping(base)))
            } else if card.is_virtio_network() {
                let base =
                    map_registers(card.virtio_registers(), lumen::devices::pci::VIRTIO_BYTES)?;
                Some(Mapping::Virtio(virtio::Registers::from_mapping(base)))
            } else {
                None
            }
        });
        let fifo = map_registers(display.fifo_address(), 65536)
            .map(|base| crate::hal::graphics::Fifo::from_mapping(base));
        let sata = map_registers(bus.ahci.and_then(|f| f.sata_base()), 4096)
            .map(|base| crate::hal::storage::Hba::from_mapping(base));
        let nvme = map_registers(bus.nvme.and_then(|f| f.nvme_base()), 8192)
            .map(|base| crate::hal::storage::NvmeRegisters::from_mapping(base));
        let block = map_registers(
            bus.block.and_then(|card| card.virtio_registers()),
            lumen::devices::pci::VIRTIO_BYTES,
        )
        .map(|base| crate::hal::virtio::Registers::from_mapping(base));
        let storage = crate::hal::storage::Controllers { sata, nvme, block };
        let usb = map_registers(
            bus.xhci.and_then(|f| f.xhci_base()),
            crate::hal::usb::APERTURE,
        )
        .map(|base| crate::hal::usb::Registers::from_mapping(base));

        let gpu = map_registers(
            bus.display.and_then(|card| card.virtio_registers()),
            lumen::devices::pci::VIRTIO_BYTES,
        )
        .map(|base| crate::hal::graphics::Registers::from_mapping(base));

        root.identity(&mut pool, boot.image, boot.image_bytes, NX);
        let read32 = |at: usize| {
            assert!(at + 4 <= boot.image_bytes);
            ptr::read_unaligned((boot.image + at) as *const u32) as usize
        };
        let pe = read32(0x3c);
        assert_eq!(read32(pe), 0x4550);
        let sections = read32(pe + 4) >> 16;
        let first = pe + 24 + (read32(pe + 20) & 65535);
        for i in 0..sections {
            let at = first + i * 40;
            let size = read32(at + 8);
            let va = read32(at + 12);
            let attr = read32(at + 36);
            assert!(va + size <= boot.image_bytes && va.is_multiple_of(PAGE));
            let x = attr & 0x2000_0000 != 0;
            let w = attr & 0x8000_0000 != 0;
            let flags = (if w { WRITE } else { 0 }) | (if x { 0 } else { NX });
            root.identity(&mut pool, boot.image + va, size, flags);
        }
        let entry = descriptors::Entry::new(arena, root.address());
        root.map_entry(&mut pool, &entry);
        root.activate();
        entry.activate();
        root.map(&mut pool, descriptors::CONFIG, entry.config, NX);
        root.activate();
        #[cfg(feature = "diagnostics")]
        root.verify_entry(&entry);
        #[cfg(feature = "diagnostics")]
        for bank in boot.banks.iter().filter(|r| r.bytes != 0) {
            root.verify_pool(bank.base, bank.bytes);
        }
        let table_pages = pool.finish(arena);
        arena.activate_firmware_pages();
        Self {
            root,
            storage,
            usb,
            table_pages,
            hda,
            lan,
            gpu,
            fifo,
            #[cfg(any(feature = "diagnostics", feature = "trace-apps"))]
            stack: boot.stack + PAGE,
        }
    }

    #[cfg(any(feature = "diagnostics", feature = "trace-apps"))]
    pub fn stack_high_water(&self) -> usize {
        const ACCESSED: u64 = 1 << 5;
        let capacity = crate::hal::uefi::STACK_PAGES * PAGE;
        for offset in (0..capacity).step_by(PAGE) {
            let address = self.stack + offset;
            let mut table = self.root;
            for shift in [39, 30, 21] {
                let entry = table.get((address >> shift) & 511);
                assert_eq!(entry & (LARGE | PRESENT), PRESENT);
                table = Table((entry & ADDRESS) as *mut u64);
            }
            if table.get((address >> 12) & 511) & ACCESSED != 0 {
                return capacity - offset;
            }
        }
        0
    }
}

pub const WEB_HEAP: usize = 1 << 39;

pub struct ProcessMap {
    pool: Pool,
    root: Table,
    web: bool,
}

impl ProcessMap {
    pub fn new(arena: &mut Arena) -> Self {
        Self::reserve(arena, false)
    }

    pub fn browser(arena: &mut Arena) -> Self {
        Self::reserve(arena, true)
    }

    fn reserve(arena: &mut Arena, web: bool) -> Self {
        const LEAVES: usize = lumen::compat::memory::SIZE.div_ceil(LARGE_BYTES) + 1;
        const HEAP_TABLES: usize = 2 + lumen_page_wire::MAX_HEAP.div_ceil(LARGE_BYTES);
        let mut pool = Pool::new(arena, 4 + LEAVES + if web { HEAP_TABLES } else { 0 });
        let root = pool.take();
        Self { pool, root, web }
    }

    pub fn map_heap(&mut self, offset: usize, memory: &mut [u8]) -> bool {
        let physical = memory.as_mut_ptr() as usize;
        if !self.web
            || memory.is_empty()
            || !(offset | physical | memory.len()).is_multiple_of(PAGE)
            || offset
                .checked_add(memory.len())
                .is_none_or(|end| end > lumen_page_wire::MAX_HEAP)
        {
            return false;
        }
        for at in (0..memory.len()).step_by(PAGE) {
            self.root.map(
                &mut self.pool,
                WEB_HEAP + offset + at,
                physical + at,
                USER | WRITE | NX,
            );
        }
        true
    }

    pub fn unmap_heap(&mut self, start: usize, end: usize) -> bool {
        if !self.web
            || start >= end
            || !(start | end).is_multiple_of(PAGE)
            || end > lumen_page_wire::MAX_HEAP
        {
            return false;
        }
        let mut address = WEB_HEAP + start;
        while address < WEB_HEAP + end {
            let mut table = self.root;
            for shift in [39, 30, 21] {
                let link = table.get((address >> shift) & 511);
                if link & (PRESENT | USER | LARGE) != PRESENT | USER {
                    return false;
                }
                table = Table((link & ADDRESS) as *mut u64);
            }
            let count = ((WEB_HEAP + end - address) / PAGE).min(ENTRIES - ((address >> 12) & 511));
            for _ in 0..count {
                let slot = (address >> 12) & 511;
                if table.get(slot) & (PRESENT | USER | DATA) != PRESENT | USER | DATA {
                    return false;
                }
                table.set(slot, 0);
                address += PAGE;
            }
        }
        true
    }

    pub fn rebuild(
        &mut self,
        kernel: &KernelMap,
        base: usize,
        region: &mut [u8],
        pages: impl Iterator<
            Item = (
                usize,
                lumen::compat::memory::Backing,
                lumen::compat::memory::Access,
            ),
        >,
    ) -> bool {
        use lumen::compat::memory::{Access, Backing, SIZE};
        let is_low = base < 1 << 32;
        if base < 0x10000
            || !base.is_multiple_of(0x10000)
            || (is_low && base > (1 << 26) - SIZE)
            || base > (1 << 39) - SIZE
        {
            return false;
        }
        self.pool.used = 0;
        self.root = self.pool.take();
        let entry = kernel.root.get(ENTRY_SLOT);
        if entry & (PRESENT | USER | LARGE) != PRESENT {
            return false;
        }
        self.root.set(ENTRY_SLOT, entry);
        for (off, frame, access) in pages {
            if off >= SIZE || !off.is_multiple_of(PAGE) {
                return false;
            }
            let address = match frame {
                Backing::Private(n) => {
                    if n >= region.len() || region.len() - n < PAGE {
                        return false;
                    }
                    region.as_ptr() as usize + n
                }
                Backing::SharedCode(bytes) => {
                    if is_low || access != Access::Code || bytes.len() != PAGE {
                        return false;
                    }
                    bytes.as_ptr() as usize
                }
            };
            if !address.is_multiple_of(PAGE) {
                return false;
            }
            let flags = match access {
                Access::None => return false,
                Access::Data => USER | WRITE | NX,
                Access::Read => USER | NX,
                Access::Code => USER,
            };
            self.root.map(&mut self.pool, base + off, address, flags);
        }
        true
    }

    pub(super) fn address(&self) -> u64 {
        self.root.address()
    }
}
