use super::{Clip, PCM_BYTES};
use crate::hal::{arena::Arena, io, pci::Function};
use core::sync::atomic::{fence, Ordering};

const BDL: u16 = 0x10;
const LAST: u16 = 0x15;
const STATUS: u16 = 0x16;
const CONTROL: u16 = 0x1b;
const GLOBAL: u16 = 0x2c;
const MASTER: u16 = 0x02;
const PCM: u16 = 0x18;

pub struct Output {
    mixer: u16,
    bus: u16,
    table: u32,
    samples: &'static mut [u8],
}

impl Output {
    pub fn init(dev: Function, arena: &mut Arena) -> Option<Self> {
        if (dev.vendor, dev.product, dev.class, dev.subclass) != (0x8086, 0x2415, 4, 1) {
            return None;
        }
        let mixer = dev.io_base(0, 256)?;
        let bus = dev.io_base(1, 64)?;
        if mixer.abs_diff(bus) < if mixer < bus { 256 } else { 64 } {
            return None;
        }
        dev.enable_io_dma();
        io::write32(bus + GLOBAL, 2);
        io::write16(mixer, 0);

        io::write16(mixer + MASTER, 0x0808);
        io::write16(mixer + PCM, 0x0808);
        let samples = arena.bytes(PCM_BYTES);
        let table = arena.bytes(32 * 8);
        let address = u32::try_from(samples.as_ptr() as usize).ok()?;
        table[..4].copy_from_slice(&address.to_le_bytes());
        table[4..8].copy_from_slice(&((PCM_BYTES / 2) as u32).to_le_bytes());
        let output = Self {
            mixer,
            bus,
            samples,
            table: u32::try_from(table.as_ptr() as usize).ok()?,
        };
        output.reset().then_some(output)
    }

    fn reset(&self) -> bool {
        io::write(self.bus + CONTROL, 0);
        io::write(self.bus + CONTROL, 2);
        for _ in 0..1024 {
            if io::read(self.bus + CONTROL) & 2 == 0 {
                return true;
            }
        }
        false
    }

    pub fn play(&mut self, clip: Clip<'_>) -> bool {
        if !self.reset() {
            return false;
        }
        fence(Ordering::Acquire);
        clip.render(self.samples);
        io::write16(self.mixer + MASTER, 0x0808);
        io::write16(self.bus + STATUS, 0x1c);

        fence(Ordering::Release);
        io::write32(self.bus + BDL, self.table);
        io::write(self.bus + LAST, 0);
        io::write(self.bus + CONTROL, 1);
        true
    }
}
