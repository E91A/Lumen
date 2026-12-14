use super::{Arena, Transport};
use crate::hal::dma::Buffer;
use core::sync::atomic::{fence, Ordering};
use lumen::devices::virtio::{InvalidCompletion, Pending};

const AVAILABLE: usize = 1024;
const USED: usize = 1280;
const PAGE: usize = 4096;
const NEXT: u32 = 1;
const WRITE: u32 = 2;
const NO_INTERRUPT: u16 = 1;

pub struct Segment {
    address: u32,
    length: u32,
    flags: u32,
}

impl Segment {
    pub fn read(buffer: &Buffer, offset: usize, bytes: usize) -> Option<Self> {
        let (address, length) = buffer.region(offset, bytes)?;
        Some(Self {
            address,
            length,
            flags: 0,
        })
    }

    pub fn write(buffer: &Buffer, offset: usize, bytes: usize) -> Option<Self> {
        let mut part = Self::read(buffer, offset, bytes)?;
        part.flags = WRITE;
        Some(part)
    }
}

pub struct Queue<const N: usize> {
    page: Buffer,
    pending: Pending<N>,
    index: u16,
    doorbell: usize,
}

impl<const N: usize> Queue<N> {
    pub(super) fn new(index: u16, doorbell: usize, arena: &mut Arena) -> Option<Self> {
        let pending = Pending::new()?;
        if 16 * N > AVAILABLE || AVAILABLE + 6 + 2 * N > USED || USED + 6 + 8 * N > PAGE {
            return None;
        }
        let mut page = Buffer::try_new(arena, PAGE)?;
        page.set_word(AVAILABLE, NO_INTERRUPT);
        Some(Self {
            page,
            pending,
            index,
            doorbell,
        })
    }

    pub(super) fn addresses(&self) -> [u32; 3] {
        [0, AVAILABLE, USED].map(|offset| self.page.address() + offset as u32)
    }

    pub fn free(&self, head: usize) -> bool {
        self.pending.free(head)
    }

    pub fn offer(&mut self, head: usize, parts: &[Segment]) -> Option<()> {
        let mut writable = 0_u32;
        for seg in parts {
            if seg.flags == WRITE {
                writable = writable.checked_add(seg.length)?;
            } else if writable != 0 {
                return None;
            }
        }
        let (slot, number) = self.pending.reserve(head, parts.len(), writable)?;
        for (i, seg) in parts.iter().enumerate() {
            let id = head + i;
            let at = id * 16;
            let next = if i + 1 == parts.len() {
                0
            } else {
                NEXT | (((id + 1) as u32) << 16)
            };
            self.page.set(at, seg.address);
            self.page.set(at + 4, 0);
            self.page.set(at + 8, seg.length);
            self.page.set(at + 12, seg.flags | next);
        }
        self.page.set_word(AVAILABLE + 4 + slot * 2, head as u16);
        fence(Ordering::Release);
        self.page.set_word(AVAILABLE + 2, number);
        Some(())
    }

    pub fn notify(&self, dev: &Transport) -> Option<()> {
        if !dev.online() {
            return None;
        }
        fence(Ordering::SeqCst);
        dev.regs.write16(self.doorbell, self.index);
        Some(())
    }

    pub fn take(&mut self) -> Result<Option<(usize, usize)>, InvalidCompletion> {
        let Some(slot) = self.pending.next_slot(self.page.word(USED + 2))? else {
            return Ok(None);
        };
        fence(Ordering::Acquire);
        let at = USED + 4 + slot * 8;
        let id = self.page.dword(at);
        let count = self.page.dword(at + 4);
        self.pending.complete(id, count).map(Some)
    }
}
