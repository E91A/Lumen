mod image;
mod tables;

use super::descriptors;
use crate::hal::{
    arena::{Arena, PAGE},
    graphics::Driver,
    pci::Bus,
    uefi::Boot,
};
use core::arch::asm;
use tables::{KernelTables, Pool, Table, TableSource};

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

impl Table {
    fn map_entry(self, pool: &mut KernelTables<'_>, entry: &descriptors::Entry) {
        use descriptors::{CONFIG, EMERGENCY, ENTRY, INTERRUPTS, STACK, STACK_PAGES};
        assert_eq!(self.get(ENTRY_SLOT), 0);
        self.map(pool, ENTRY, entry.code, 0);
        self.map(pool, CONFIG, entry.config, DATA);
        self.map(pool, INTERRUPTS, entry.interrupts, NX);
        self.map_pages(pool, STACK, entry.stack, STACK_PAGES * PAGE, DATA);
        self.map_pages(pool, EMERGENCY, entry.emergency, STACK_PAGES * PAGE, DATA);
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
        let mut pool = KernelTables::new(arena);
        let root = pool.take();
        for bank in boot.banks.iter().filter(|r| r.bytes != 0) {
            assert!((bank.base | bank.bytes).is_multiple_of(PAGE));
            assert!(bank
                .base
                .checked_add(bank.bytes)
                .is_some_and(|end| end <= 1 << 32));
            root.ram(&mut pool, bank.base, bank.bytes, DATA);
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

        image::map(boot, root, &mut pool);
        let entry = descriptors::Entry::new(pool.arena, root.address());
        root.map_entry(&mut pool, &entry);
        root.activate();
        entry.activate();
        root.map(&mut pool, descriptors::CONFIG, entry.config, NX);
        asm!("invlpg [{}]", in(reg) descriptors::CONFIG, options(nostack, preserves_flags));
        #[cfg(feature = "diagnostics")]
        root.verify_entry(&entry);
        #[cfg(feature = "diagnostics")]
        for bank in boot.banks.iter().filter(|r| r.bytes != 0) {
            root.verify_pool(bank.base, bank.bytes);
        }
        let table_pages = pool.used;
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
    pub fn try_new(arena: &mut Arena) -> Option<Self> {
        Self::reserve(arena, false)
    }

    pub fn try_browser(arena: &mut Arena) -> Option<Self> {
        Self::reserve(arena, true)
    }

    fn reserve(arena: &mut Arena, web: bool) -> Option<Self> {
        const LEAVES: usize = lumen::compat::memory::SIZE.div_ceil(LARGE_BYTES) + 1;
        const HEAP_TABLES: usize = 2 + lumen_page_wire::MAX_HEAP.div_ceil(LARGE_BYTES);
        let mut pool = Pool::reserve(arena, 4 + LEAVES + if web { HEAP_TABLES } else { 0 })?;
        let root = pool.take();
        Some(Self { pool, root, web })
    }

    pub fn release(self, arena: &mut Arena) {
        self.pool.release(arena);
    }

    pub fn backing_bytes(&self) -> usize {
        self.pool.capacity_bytes()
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
        self.root.map_pages(
            &mut self.pool,
            WEB_HEAP + offset,
            physical,
            memory.len(),
            USER | DATA,
        );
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
        if !lumen::compat::abi::Abi::X64.allowed(base as u64) {
            return false;
        }
        self.pool.used = 0;
        self.root = self.pool.take();
        let entry = kernel.root.get(ENTRY_SLOT);
        if entry & (PRESENT | USER | LARGE) != PRESENT {
            return false;
        }
        self.root.set(ENTRY_SLOT, entry);
        let mut leaf = self.root;
        let mut cached = usize::MAX;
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
                Backing::SharedImage(bytes) => {
                    if is_low
                        || !matches!(access, Access::Code | Access::Read)
                        || bytes.len() != PAGE
                    {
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
            assert!(flags & WRITE == 0 || flags & NX != 0, "write + execute");
            let va = base + off;
            if va / LARGE_BYTES != cached {
                leaf = self.root.leaf(&mut self.pool, va);
                cached = va / LARGE_BYTES;
            }
            leaf.set((va >> 12) & 511, address as u64 | flags | PRESENT);
        }
        true
    }

    pub(super) fn address(&self) -> u64 {
        self.root.address()
    }
}
