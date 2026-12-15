mod ring;
pub use ring::{Queue, Segment};

use super::{arena::Arena, pci::Function};
use core::sync::atomic::{fence, Ordering};
use lumen::devices::virtio::Layout;

pub type Registers = super::mmio::Registers<{ lumen::devices::pci::VIRTIO_BYTES }>;

const STATUS: usize = 20;
const ACKNOWLEDGE: u8 = 1;
const DRIVER: u8 = 2;
const FEATURES_OK: u8 = 8;
const DRIVER_OK: u8 = 4;
const NEGOTIATED: u8 = ACKNOWLEDGE | DRIVER | FEATURES_OK;
const LIVE: u8 = NEGOTIATED | DRIVER_OK;

pub struct Transport {
    regs: Registers,
    layout: Layout,
    features: u32,
    ready: bool,
}

pub struct Configuration<'a>(&'a Transport);

impl Configuration<'_> {
    pub fn bytes<const N: usize>(&self) -> Option<[u8; N]> {
        let base = self.0.layout.configuration(N)?;
        Some(core::array::from_fn(|i| self.0.regs.read8(base + i)))
    }

    pub fn dword(&self, offset: usize) -> Option<u32> {
        if !offset.is_multiple_of(4) {
            return None;
        }
        let base = self.0.layout.configuration(offset.checked_add(4)?)?;
        Some(self.0.regs.read32(base + offset))
    }
}

impl Transport {
    pub fn start(card: Function, regs: Registers, required: u32, optional: u32) -> Option<Self> {
        let layout = Layout::read(card.virtio_bar()?, |r| card.config32(r))?;
        let c = layout.common;
        card.enable_memory();
        regs.write8(c + STATUS, 0);
        if !(0..4096).any(|_| regs.read8(c + STATUS) == 0) {
            return None;
        }
        let mut dev = Self {
            regs,
            layout,
            features: 0,
            ready: false,
        };
        let regs = &dev.regs;
        regs.write8(c + STATUS, ACKNOWLEDGE);
        regs.write8(c + STATUS, ACKNOWLEDGE | DRIVER);
        regs.write32(c, 1);
        if regs.read32(c + 4) & 1 == 0 {
            return None;
        }
        regs.write32(c, 0);
        let offered = regs.read32(c + 4);
        if offered & required != required {
            return None;
        }
        dev.features = required | (offered & optional);
        regs.write32(c + 8, 0);
        regs.write32(c + 12, dev.features);
        regs.write32(c + 8, 1);
        regs.write32(c + 12, 1);
        regs.write8(c + STATUS, NEGOTIATED);
        if regs.read8(c + STATUS) != NEGOTIATED {
            return None;
        }
        card.enable_memory_dma();
        Some(dev)
    }

    pub fn has(&self, flag: u32) -> bool {
        self.features & flag == flag
    }

    pub fn configuration<T>(&self, read: impl Fn(&Configuration<'_>) -> Option<T>) -> Option<T> {
        let generation = self.layout.common + 21;
        for _ in 0..8 {
            let before = self.regs.read8(generation);
            fence(Ordering::Acquire);
            let value = read(&Configuration(self));
            fence(Ordering::Acquire);
            if before == self.regs.read8(generation) {
                return value;
            }
        }
        None
    }

    pub fn queue<const N: usize>(&mut self, index: u16, arena: &mut Arena) -> Option<Queue<N>> {
        let c = self.layout.common;
        if self.ready
            || self.regs.read8(c + STATUS) != NEGOTIATED
            || index >= self.regs.read16(c + 18)
        {
            return None;
        }
        self.regs.write16(c + 22, index);
        if self.regs.read16(c + 22) != index
            || usize::from(self.regs.read16(c + 24)) < N
            || self.regs.read16(c + 28) != 0
        {
            return None;
        }
        let doorbell = self.layout.doorbell(self.regs.read16(c + 30))?;
        let queue = Queue::new(index, doorbell, arena)?;
        self.regs.write16(c + 24, N as u16);
        if usize::from(self.regs.read16(c + 24)) != N {
            return None;
        }
        for (reg, address) in [32, 40, 48].into_iter().zip(queue.addresses()) {
            self.regs.write32(c + reg, address);
            self.regs.write32(c + reg + 4, 0);
        }
        fence(Ordering::Release);
        self.regs.write16(c + 28, 1);
        (self.regs.read16(c + 28) == 1).then_some(queue)
    }

    pub fn activate(&mut self) -> Option<()> {
        if self.ready {
            return None;
        }
        let status = self.layout.common + STATUS;
        if self.regs.read8(status) != NEGOTIATED {
            return None;
        }
        fence(Ordering::Release);
        self.regs.write8(status, LIVE);
        self.ready = self.regs.read8(status) == LIVE;
        self.ready.then_some(())
    }

    pub fn online(&self) -> bool {
        self.ready && self.regs.read8(self.layout.common + STATUS) == LIVE
    }

    pub fn stop(&mut self) {
        self.ready = false;
        self.regs.write8(self.layout.common + STATUS, 0);
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.stop();
    }
}
