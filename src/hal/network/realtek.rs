use crate::hal::{arena::Arena, dma::Buffer, io, pci::Function};
use core::sync::atomic::{fence, Ordering};
use lumen::transport::ethernet::{FRAME, GUEST};

const STATUS: u16 = 0x10;
const TRANSMIT: u16 = 0x20;
const RECEIVE: u16 = 0x30;
const COMMAND: u16 = 0x37;
const CONSUMED: u16 = 0x38;
const MASK: u16 = 0x3c;
const EVENTS: u16 = 0x3e;
const CONFIG: u16 = 0x44;
const POWER: u16 = 0x52;
const RING: usize = 32 * 1024;
const BLOCK: usize = 2048;
const READY: u32 = 1 << 13;

pub struct Realtek {
    pub mac: [u8; 6],
    base: u16,
    rx: Buffer,
    tx: Buffer,
    cursor: usize,
    next: usize,
    online: bool,
}

impl Realtek {
    pub fn bind(card: Function, arena: &mut Arena, native: bool) -> Option<Self> {
        if !card.is_realtek_lan() {
            return None;
        }
        let base = card.io_base(0, 256)?;
        card.enable_io_dma();
        io::write(base + POWER, 0);
        io::write(base + COMMAND, 0x10);
        if !(0..1024).any(|_| io::read(base + COMMAND) & 0x10 == 0) {
            return None;
        }
        let mac = core::array::from_fn(|i| io::read(base + i as u16));
        if !native && mac != GUEST {
            return None;
        }
        io::write16(base + MASK, 0);
        io::write16(base + EVENTS, 0xffff);
        let rx = Buffer::new(arena, RING + 16 + BLOCK);
        let tx = Buffer::new(arena, 4 * BLOCK);
        io::write32(base + RECEIVE, rx.address());
        for i in 0..4 {
            io::write32(
                base + TRANSMIT + i * 4,
                tx.address() + u32::from(i) * BLOCK as u32,
            );
        }
        fence(Ordering::Release);
        io::write(base + COMMAND, 0x0c);

        let broadcast = if native { 8 } else { 0 };
        io::write32(
            base + CONFIG,
            (7 << 13) | (2 << 11) | (7 << 8) | 2 | broadcast,
        );
        Some(Self {
            mac,
            base,
            rx,
            tx,
            cursor: 0,
            next: 0,
            online: true,
        })
    }

    pub fn send(&mut self, packet: &[u8]) -> bool {
        if !self.online || !(60..=FRAME).contains(&packet.len()) {
            return false;
        }
        let port = self.base + STATUS + self.next as u16 * 4;
        if io::read32(port) & READY == 0 {
            return false;
        }
        fence(Ordering::Acquire);
        self.tx.copy_from(self.next * BLOCK, packet);
        fence(Ordering::Release);
        io::write32(port, packet.len() as u32);
        self.next = (self.next + 1) % 4;
        true
    }

    pub fn receive(&mut self, out: &mut [u8; FRAME]) -> Option<usize> {
        if !self.online || io::read(self.base + COMMAND) & 1 != 0 {
            return None;
        }
        fence(Ordering::Acquire);
        let status = self.rx.word(self.cursor);
        let len = usize::from(self.rx.word(self.cursor + 2));
        if len == 0xfff0 {
            return None;
        }
        if status & 0x3f != 1 || !(64..=FRAME + 4).contains(&len) {
            io::write(self.base + COMMAND, 0);
            self.online = false;
            return None;
        }
        let count = len - 4;
        let start = (self.cursor + 4) % RING;
        let first = count.min(RING - start);
        self.rx.copy_into(start, &mut out[..first]);
        self.rx.copy_into(0, &mut out[first..count]);
        self.cursor = (self.cursor + 4 + len).next_multiple_of(4) % RING;
        fence(Ordering::Release);
        io::write16(self.base + CONSUMED, (self.cursor as u16).wrapping_sub(16));
        io::write16(self.base + EVENTS, 0x0005);
        Some(count)
    }
}
