use super::Fifo;
use crate::hal::{io, pci::Function, uefi::Video};
use core::sync::atomic::{fence, Ordering};
use lumen::{devices::pixel::Format, ui::Rect};

const ID: u32 = 0;
const ENABLE: u32 = 1;
const WIDTH: u32 = 2;
const HEIGHT: u32 = 3;
const MAX_WIDTH: u32 = 4;
const MAX_HEIGHT: u32 = 5;
const BPP: u32 = 7;
const STRIDE: u32 = 12;
const FRAMEBUFFER: u32 = 13;
const OFFSET: u32 = 14;
const MEMORY: u32 = 15;
const FIFO_ADDRESS: u32 = 18;
const FIFO_SIZE: u32 = 19;
const CONFIG: u32 = 20;
const SYNC: u32 = 21;
const SVGA_II: u32 = 0x9000_0002;
const START: usize = 4096;
const LIMIT: usize = 65536;
const NEXT: usize = 8;
const STOP: usize = 12;
const UPDATE: u32 = 1;

#[derive(Clone, Copy)]
pub(super) struct Adapter {
    base: u16,
    pub fifo: usize,
}

impl Adapter {
    fn get(self, index: u32) -> u32 {
        io::write32(self.base, index);
        io::read32(self.base + 1)
    }

    fn put(self, index: u32, value: u32) {
        io::write32(self.base, index);
        io::write32(self.base + 1, value);
    }

    pub fn probe(card: Function, video: Video) -> Option<Self> {
        if (card.vendor, card.product, card.class, card.subclass) != (0x15ad, 0x0405, 3, 0)
            || video.format != Format::Bgrx
            || card.bar(1) & 7 != 0
            || card.bar(2) & 7 != 0
            || (card.bar(1) & !15) as usize != video.address
            || video.address < 0x4000_0000
            || video.address + 8 * 1024 * 1024 > 0xfec0_0000
        {
            return None;
        }
        let fifo = (card.bar(2) & !15) as usize;
        if !fifo.is_multiple_of(LIMIT) || fifo < 0x4000_0000 || fifo + LIMIT > 0xfec0_0000 {
            return None;
        }
        let p = Self {
            base: card.io_base(0, 16)?,
            fifo,
        };
        p.put(ID, SVGA_II);
        if p.get(ID) != SVGA_II
            || p.get(MAX_WIDTH) < 1920
            || p.get(MAX_HEIGHT) < 1080
            || p.get(FRAMEBUFFER) as usize != video.address
            || p.get(OFFSET) != 0
            || p.get(MEMORY) < 8 * 1024 * 1024
            || p.get(FIFO_ADDRESS) as usize != fifo
            || p.get(FIFO_SIZE) as usize != LIMIT
        {
            return None;
        }
        Some(p)
    }
}

pub(super) struct Svga {
    port: Adapter,
    fifo: Fifo,
    next: usize,
}

impl Svga {
    pub fn start(port: Adapter, fifo: Fifo, video: Video) -> Option<Self> {
        let mut output = Self {
            port,
            fifo,
            next: START,
        };
        if !output.mode(video.width, video.height) {
            port.put(CONFIG, 0);
            port.put(ENABLE, 0);
            return None;
        }
        Some(output)
    }

    pub fn mode(&mut self, width: usize, height: usize) -> bool {
        if width > 1920 || height > 1080 || width == 0 || height == 0 {
            return false;
        }
        self.port.put(ENABLE, 0);
        self.port.put(CONFIG, 0);
        self.port.put(WIDTH, width as u32);
        self.port.put(HEIGHT, height as u32);
        self.port.put(BPP, 32);
        self.next = START;
        for (i, value) in [START, LIMIT, START, START].into_iter().enumerate() {
            self.fifo.write32(i * 4, value as u32);
        }
        fence(Ordering::Release);
        self.port.put(ENABLE, 1);
        self.port.put(CONFIG, 1);
        self.port.get(WIDTH) == width as u32
            && self.port.get(HEIGHT) == height as u32
            && self.port.get(BPP) == 32
            && self.port.get(STRIDE) == width as u32 * 4
            && self.port.get(CONFIG) == 1
            && self.port.get(ENABLE) == 1
    }

    fn advance(offset: usize) -> usize {
        if offset + 4 >= LIMIT {
            START
        } else {
            offset + 4
        }
    }

    pub fn present(&mut self, r: Rect) {
        for _ in 0..4096 {
            if self.fifo.read32(STOP) as usize == self.next {
                break;
            }
            core::hint::spin_loop();
        }
        if self.fifo.read32(STOP) as usize != self.next {
            return;
        }
        for value in [UPDATE, r.x as u32, r.y as u32, r.w as u32, r.h as u32] {
            self.fifo.write32(self.next, value);
            self.next = Self::advance(self.next);
        }
        fence(Ordering::Release);
        self.fifo.write32(NEXT, self.next as u32);
        self.port.put(SYNC, 1);
    }
}
