use super::{queue::Queue, Registers};
use crate::{
    hal::{arena::Arena, dma::Buffer, pci::Function},
    log,
};
use lumen::ui::Rect;

const CREATE: u32 = 0x101;
const UNREF: u32 = 0x102;
const SCANOUT: u32 = 0x103;
const FLUSH: u32 = 0x104;
const TRANSFER: u32 = 0x105;
const ATTACH: u32 = 0x106;
const BGRA_X: u32 = 2;
const MAX_PIXELS: usize = 1920 * 1080;

pub(super) struct Virtio {
    queue: Queue,
    scanout: Buffer,
    id: u32,
    width: u32,
    height: u32,
    valid: bool,
}

impl Virtio {
    pub fn bind(
        card: Function,
        regs: Registers,
        arena: &mut Arena,
        width: usize,
        height: usize,
    ) -> Option<Self> {
        if !card.is_virtio_vga() {
            return None;
        }
        let queue = Queue::start(card, regs, arena)?;
        let mut gpu = Self {
            queue,
            scanout: Buffer::try_new(arena, MAX_PIXELS * 4)?,
            id: 0,
            width: 0,
            height: 0,
            valid: true,
        };
        if !gpu.mode(width, height) {
            gpu.queue.stop();
            return None;
        }
        log!("GPU virtio 2D ready {}x{}", width, height);
        Some(gpu)
    }

    pub fn address(&self) -> usize {
        self.scanout.address() as usize
    }

    pub fn mode(&mut self, width: usize, height: usize) -> bool {
        if !self.valid || width == 0 || height == 0 || width > 1920 || height > 1080 {
            return false;
        }
        let (w, h) = (width as u32, height as u32);
        let next = if self.id == 1 { 2 } else { 1 };
        if !self.queue.execute(CREATE, &[next, BGRA_X, w, h]) {
            return false;
        }
        let buffer = self.scanout.address();
        if !self
            .queue
            .execute(ATTACH, &[next, 1, buffer, 0, w * h * 4, 0])
            || !self.queue.execute(SCANOUT, &[0, 0, w, h, 0, next])
        {
            self.queue.execute(UNREF, &[next, 0]);
            return false;
        }
        if self.id != 0 {
            self.queue.execute(UNREF, &[self.id, 0]);
        }
        self.id = next;
        self.width = w;
        self.height = h;
        true
    }

    pub fn present(&mut self, r: Rect) {
        if !self.valid
            || r.empty()
            || r.x < 0
            || r.y < 0
            || r.right() > self.width as i32
            || r.bottom() > self.height as i32
        {
            return;
        }
        let (x, y, w, h) = (r.x as u32, r.y as u32, r.w as u32, r.h as u32);
        let offset = (y * self.width + x) * 4;
        if !self
            .queue
            .execute(TRANSFER, &[x, y, w, h, offset, 0, self.id, 0])
            || !self.queue.execute(FLUSH, &[x, y, w, h, self.id, 0])
        {
            self.valid = false;
            log!("GPU stopped after a failed transfer");
        }
    }
}
