use super::Registers;
use crate::hal::{arena::Arena, dma::Buffer, pci::Function};
use core::sync::atomic::{fence, Ordering};
use lumen::transport::ethernet::{FRAME, GUEST};

const CTRL: usize = 0x0000;
const STATUS: usize = 0x0008;
const IMC: usize = 0x00d8;
const RCTL: usize = 0x0100;
const TCTL: usize = 0x0400;
const TIPG: usize = 0x0410;
const RX: usize = 0x2800;
const TX: usize = 0x3800;
const RAL: usize = 0x5400;
const RAH: usize = 0x5404;
const HEAD: usize = 0x10;
const TAIL: usize = 0x18;
const SLOT: usize = 16;
const BLOCK: usize = 2048;
const COUNT: usize = 32;
const RX_ENABLE: u32 = 1 << 1;
const STRIP_CRC: u32 = 1 << 26;
const TX_COMMAND: u32 = (1 << 24) | (1 << 25) | (1 << 27);

struct Ring {
    entries: Buffer,
    packets: Buffer,
    next: usize,
}

impl Ring {
    fn install(reg: &Registers, arena: &mut Arena, base: usize) -> Self {
        let mut entries = Buffer::new(arena, SLOT * COUNT);
        let packets = Buffer::new(arena, BLOCK * COUNT);
        for n in 0..COUNT {
            entries.set(n * SLOT, packets.address() + (n * BLOCK) as u32);
            if base == TX {
                entries.set(n * SLOT + 12, 1);
            }
        }
        fence(Ordering::Release);
        reg.write32(base, entries.address());
        reg.write32(base + 4, 0);
        reg.write32(base + 8, (SLOT * COUNT) as u32);
        reg.write32(base + HEAD, 0);
        reg.write32(base + TAIL, if base == TX { 0 } else { (COUNT - 1) as u32 });
        Self {
            entries,
            packets,
            next: 0,
        }
    }

    fn advance(&mut self) {
        self.next = (self.next + 1) % COUNT;
    }
}

pub struct Intel {
    pub mac: [u8; 6],
    regs: Registers,
    tx: Ring,
    rx: Ring,
}

impl Intel {
    pub fn bind(card: Function, regs: Registers, arena: &mut Arena, native: bool) -> Option<Self> {
        if !card.is_intel_lan() {
            return None;
        }
        card.enable_memory_dma();
        regs.write32(IMC, u32::MAX);
        regs.write32(RCTL, 0);
        regs.write32(TCTL, 0);
        let mac_lo = regs.read32(RAL).to_le_bytes();
        let mac_hi = regs.read32(RAH).to_le_bytes();
        let mac = [
            mac_lo[0], mac_lo[1], mac_lo[2], mac_lo[3], mac_hi[0], mac_hi[1],
        ];
        if !native && mac != GUEST {
            return None;
        }
        regs.write32(CTRL, regs.read32(CTRL) | (1 << 6));
        regs.write32(RAH, regs.read32(RAH) | (1 << 31));
        let rx = Ring::install(&regs, arena, RX);
        let tx = Ring::install(&regs, arena, TX);
        regs.write32(TIPG, 10 | (8 << 10) | (6 << 20));
        regs.write32(TCTL, 2 | 8 | (15 << 4) | (64 << 12));

        let broadcast = if native { 1 << 15 } else { 0 };
        regs.write32(RCTL, RX_ENABLE | STRIP_CRC | broadcast);
        Some(Self { mac, regs, tx, rx })
    }

    pub fn send(&mut self, frame: &[u8]) -> bool {
        if !(60..=FRAME).contains(&frame.len()) || self.regs.read32(STATUS) & 2 == 0 {
            return false;
        }
        let ring = &mut self.tx;
        let slot = ring.next * SLOT;
        if ring.entries.byte(slot + 12) & 1 == 0 {
            return false;
        }
        fence(Ordering::Acquire);
        ring.packets.copy_from(ring.next * BLOCK, frame);
        ring.entries.set(slot + 8, TX_COMMAND | frame.len() as u32);
        ring.entries.set(slot + 12, 0);
        ring.advance();
        fence(Ordering::Release);
        self.regs.write32(TX + TAIL, ring.next as u32);
        true
    }

    pub fn receive(&mut self, out: &mut [u8; FRAME]) -> Option<usize> {
        let ring = &mut self.rx;
        let slot = ring.next * SLOT;
        let status = ring.entries.byte(slot + 12);
        if status & 1 == 0 {
            return None;
        }
        fence(Ordering::Acquire);
        let length = usize::from(ring.entries.word(slot + 8));
        let ok =
            status & 2 != 0 && ring.entries.byte(slot + 13) == 0 && (14..=FRAME).contains(&length);
        if ok {
            ring.packets
                .copy_into(ring.next * BLOCK, &mut out[..length]);
        }
        ring.entries.set(slot + 8, 0);
        ring.entries.set(slot + 12, 0);
        fence(Ordering::Release);
        self.regs.write32(RX + TAIL, ring.next as u32);
        ring.advance();
        Some(if ok { length } else { 0 })
    }
}
