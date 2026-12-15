use super::{queue::Queue, Registers};
use crate::{
    hal::{arena::Arena, pci::Function},
    log,
};
use lumen::{devices::virtio::gpu::backing, ui::Rect};

const CREATE: u32 = 0x101;
const UNREF: u32 = 0x102;
const SCANOUT: u32 = 0x103;
const FLUSH: u32 = 0x104;
const TRANSFER: u32 = 0x105;
const ATTACH: u32 = 0x106;
const BGRA_X: u32 = 2;

pub(super) struct Virtio {
    queue: Queue,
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
        frame: &[u32],
    ) -> Option<Self> {
        if !card.is_virtio_vga() {
            return None;
        }
        let queue = Queue::start(card, regs, arena)?;
        let mut gpu = Self {
            queue,
            id: 0,
            width: 0,
            height: 0,
            valid: true,
        };
        if !gpu.mode(width, height, frame) {
            gpu.queue.stop();
            return None;
        }
        log!("GPU virtio 2D ready {}x{}", width, height);
        Some(gpu)
    }

    pub fn mode(&mut self, width: usize, height: usize, frame: &[u32]) -> bool {
        let Some((address, bytes)) = backing(frame.as_ptr() as usize, frame.len(), width, height)
        else {
            return false;
        };
        if !self.valid {
            return false;
        }
        self.valid = false;
        let (w, h) = (width as u32, height as u32);
        let next = if self.id == 1 { 2 } else { 1 };
        if !self.queue.execute(CREATE, &[next, BGRA_X, w, h])
            || !self.queue.execute(ATTACH, &[next, 1, address, 0, bytes, 0])
            || !self.queue.execute(SCANOUT, &[0, 0, w, h, 0, next])
            || (self.id != 0 && !self.queue.execute(UNREF, &[self.id, 0]))
        {
            return false;
        }
        self.valid = true;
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
