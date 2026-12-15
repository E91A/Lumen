use super::io;
use crate::log;
const ADDRESS: u16 = 0xcf8;
const DATA: u16 = 0xcfc;

#[derive(Clone, Copy)]
pub struct Function {
    location: u32,
    pub vendor: u16,
    pub product: u16,
    pub class: u8,
    pub subclass: u8,
}

impl Function {
    fn config(location: u32, offset: u8) -> u32 {
        io::write32(ADDRESS, location | (offset & 0xfc) as u32);
        io::read32(DATA)
    }

    fn probe(bus: u8, slot: u8, function: u8) -> Option<Self> {
        let location = 0x80000000
            | (u32::from(bus) << 16)
            | (u32::from(slot) << 11)
            | (u32::from(function) << 8);
        let id = Self::config(location, 0);
        if id as u16 == 0xffff {
            return None;
        }
        let kind = Self::config(location, 8);
        Some(Self {
            location,
            vendor: id as u16,
            product: (id >> 16) as u16,
            class: (kind >> 24) as u8,
            subclass: (kind >> 16) as u8,
        })
    }

    pub fn config32(self, offset: u8) -> u32 {
        Self::config(self.location, offset)
    }

    pub fn is_virtio_vga(self) -> bool {
        matches!(
            (self.vendor, self.product, self.class, self.subclass),
            (0x1af4, 0x1050, 3, 0)
        )
    }

    pub fn is_virtio_network(self) -> bool {
        matches!(
            (self.vendor, self.product, self.class, self.subclass),
            (0x1af4, 0x1000 | 0x1041, 2, 0)
        )
    }

    pub fn is_virtio_disk(self) -> bool {
        matches!(
            (self.vendor, self.product, self.class, self.subclass),
            (0x1af4, 0x1001 | 0x1042, 1, 0 | 0x80)
        )
    }

    pub fn virtio_bar(self) -> Option<u8> {
        if self.is_virtio_vga() {
            Some(2)
        } else if self.is_virtio_network() || self.is_virtio_disk() {
            Some(4)
        } else {
            None
        }
    }

    pub fn virtio_registers(self) -> Option<usize> {
        let bar = self.virtio_bar()?;
        use core::arch::x86_64::__cpuid;
        if __cpuid(0x80000000).eax < 0x80000008 {
            return None;
        }
        let width = __cpuid(0x80000008).eax as u8;
        lumen::devices::pci::virtio_aperture(self.bar(bar), self.bar(bar + 1), width)
    }

    pub fn bar(self, index: u8) -> u32 {
        assert!(index < 6);
        Self::config(self.location, 0x10 + 4 * index)
    }

    pub fn io_base(self, index: u8, bytes: u16) -> Option<u16> {
        let raw = self.bar(index);
        let address = u16::try_from(raw & !3).ok()?;
        address.checked_add(bytes.checked_sub(1)?)?;

        (raw & 1 != 0 && address >= 0x1000 && address.is_multiple_of(bytes)).then_some(address)
    }

    pub fn is_hda(self) -> bool {
        matches!(
            (self.vendor, self.product, self.class, self.subclass),
            (0x8086, 0x293e | 0x2668, 4, 3)
        )
    }

    pub fn is_intel_lan(self) -> bool {
        matches!(
            (self.vendor, self.product, self.class, self.subclass),
            (0x8086, 0x100e, 2, 0)
        )
    }

    fn supported_network(self) -> bool {
        self.is_intel_lan() || self.is_realtek_lan() || self.is_virtio_network()
    }

    pub fn is_realtek_lan(self) -> bool {
        matches!(
            (self.vendor, self.product, self.class, self.subclass),
            (0x10ec, 0x8139, 2, 0)
        )
    }

    pub fn memory_base(self, size: usize) -> Option<usize> {
        if !size.is_power_of_two() || size < 4096 {
            return None;
        }
        let raw = self.bar(0);
        match raw & 15 {
            0 => (),
            4 if self.bar(1) == 0 => (),
            _ => return None,
        }
        let base = (raw & !15) as usize;
        (base >= 0x4000_0000 && base.checked_add(size)? <= 0xfec0_0000 && base.is_multiple_of(size))
            .then_some(base)
    }

    pub fn xhci_base(self) -> Option<usize> {
        if self.class != 12 || self.subclass != 3 || (self.config32(8) >> 8) as u8 != 0x30 {
            return None;
        }
        let low = self.bar(0);
        let high = match low & 15 {
            0 => 0,
            4 => self.bar(1) as usize,
            _ => return None,
        };
        let base = (high << 32) | (low & !15) as usize;
        let size = super::usb::APERTURE;
        let in_hole = (0x4000_0000..=0xfec0_0000 - size).contains(&base);
        let high = (1usize << 32..=(1usize << 40) - size).contains(&base);
        (base.is_multiple_of(size) && (in_hole || high)).then_some(base)
    }

    pub fn enable_memory(self) {
        let command = Self::config(self.location, 4) as u16;
        io::write16(DATA, command | 2);
    }

    pub fn nvme_base(self) -> Option<usize> {
        let raw = self.bar(0);
        let high = match raw & 15 {
            0 => 0,
            4 => self.bar(1) as usize,
            _ => return None,
        };
        let base = (high << 32) | (raw & !15) as usize;
        let range = (0x4000_0000..=0xfebf_e000).contains(&base)
            || (1usize << 32..=(1usize << 40) - 8192).contains(&base);
        (base.is_multiple_of(8192) && range).then_some(base)
    }

    pub fn sata_base(self) -> Option<usize> {
        let raw = self.bar(5);
        let base = (raw & !15) as usize;
        (raw & 15 == 0 && base.is_multiple_of(4096) && (0x4000_0000..=0xfebf_f000).contains(&base))
            .then_some(base)
    }

    pub fn enable_memory_dma(self) {
        self.enable_dma(2);
    }

    pub fn enable_io_dma(self) {
        self.enable_dma(1);
    }

    fn enable_dma(self, space: u16) {
        let command = Self::config(self.location, 4) as u16;

        io::write16(DATA, command | 4 | space);
    }
}

#[derive(Default)]
pub struct Bus {
    pub display: Option<Function>,
    pub audio: Option<Function>,
    pub network: Option<Function>,
    pub functions: u16,
    pub ide_ports: u8,
    pub ide: Option<Function>,
    pub ahci: Option<Function>,
    pub nvme: Option<Function>,
    pub block: Option<Function>,
    pub xhci: Option<Function>,
}

impl Bus {
    pub fn discover() -> Self {
        let mut bus = Self::default();
        let mut pending = [false; 256];
        pending[0] = true;
        for i in 0..256 {
            if !pending[i] {
                continue;
            }
            for slot in 0..32 {
                for function in 0..8 {
                    let Some(f) = Function::probe(i as u8, slot, function) else {
                        if function == 0 {
                            break;
                        }
                        continue;
                    };
                    bus.functions = bus.functions.saturating_add(1);
                    match (f.class, f.subclass) {
                        (12, 3) if f.xhci_base().is_some() && bus.xhci.is_none() => {
                            bus.xhci = Some(f)
                        }
                        (1, 6) if (f.config32(8) >> 8) as u8 == 1 && bus.ahci.is_none() => {
                            bus.ahci = Some(f)
                        }
                        (1, 8) if (f.config32(8) >> 8) as u8 == 2 && bus.nvme.is_none() => {
                            bus.nvme = Some(f)
                        }
                        (1, _) if f.is_virtio_disk() && bus.block.is_none() => bus.block = Some(f),
                        (1, 1) => {
                            let mode = (f.config32(8) >> 8) as u8;
                            if f.config32(4) & 1 != 0 {
                                bus.ide = Some(f);
                                if mode & 1 == 0 {
                                    bus.ide_ports |= 1;
                                }
                                if mode & 4 == 0 {
                                    bus.ide_ports |= 2;
                                }
                            }
                        }
                        (3, _) if bus.display.is_none() => bus.display = Some(f),
                        (4, 1)
                            if (f.vendor, f.product) == (0x8086, 0x2415) && bus.audio.is_none() =>
                        {
                            bus.audio = Some(f)
                        }
                        (4, 3) if f.is_hda() => bus.audio = Some(f),
                        (2, _)
                            if bus.network.is_none_or(|current| {
                                !current.supported_network() && f.supported_network()
                            }) =>
                        {
                            bus.network = Some(f)
                        }
                        (6, 4) => {
                            let secondary = (Function::config(f.location, 0x18) >> 8) as u8;
                            if secondary as usize > i {
                                pending[secondary as usize] = true;
                            }
                        }
                        _ => (),
                    }
                    log!(
                        "PCI {:02x}:{:02x}.{} {:04x}:{:04x} class={:02x}{:02x}",
                        i,
                        slot,
                        function,
                        f.vendor,
                        f.product,
                        f.class,
                        f.subclass
                    );
                    if function == 0 && Function::config(f.location, 12) & 0x800000 == 0 {
                        break;
                    }
                }
            }
        }
        bus
    }
}
