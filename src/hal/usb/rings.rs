use super::{Arena, Buffer, Registers};
use core::sync::atomic::{fence, Ordering};

const ENTRIES: usize = 256;
const LINK: usize = ENTRIES - 1;
pub(super) const COMPLETE: u32 = 1 << 5;

pub(super) struct Producer {
    entries: Buffer,
    offset: usize,
    cycle: bool,
}

impl Producer {
    pub fn new(arena: &mut Arena) -> Self {
        Self {
            entries: Buffer::new(arena, ENTRIES * 16),
            offset: 0,
            cycle: true,
        }
    }

    pub fn initial(&self) -> u32 {
        self.entries.address() | 1
    }

    fn publish(&mut self, ptr: u64, status: u32, control: u32) {
        let i = self.offset * 16;
        self.entries.set(i, ptr as u32);
        self.entries.set(i + 4, (ptr >> 32) as u32);
        self.entries.set(i + 8, status);
        fence(Ordering::Release);
        self.entries.set(i + 12, control | u32::from(self.cycle));
    }

    pub fn enqueue(&mut self, ptr: u64, status: u32, control: u32) -> u32 {
        let location = self.entries.address() + self.offset as u32 * 16;
        self.publish(ptr, status, control);
        self.offset += 1;
        if self.offset == LINK {
            self.publish(
                self.entries.address().into(),
                0,
                (6 << 10) | 2 | (control & 16),
            );
            self.offset = 0;
            self.cycle = !self.cycle;
        }
        location
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Event {
    pub pointer: u64,
    pub status: u32,
    pub control: u32,
}

impl Event {
    pub fn kind(self) -> u32 {
        self.control >> 10 & 63
    }

    pub fn slot(self) -> u8 {
        (self.control >> 24) as u8
    }

    pub fn endpoint(self) -> u8 {
        (self.control >> 16 & 31) as u8
    }

    pub fn completion(self) -> u8 {
        (self.status >> 24) as u8
    }

    pub fn transferred(self, requested: usize) -> Option<usize> {
        if !matches!(self.completion(), 1 | 13) {
            return None;
        }
        requested.checked_sub((self.status & 0xff_ffff) as usize)
    }
}

pub(super) struct Consumer {
    entries: Buffer,
    offset: usize,
    cycle: bool,
    interrupter: usize,
}

pub(super) fn write_pointer(reg: &Registers, offset: usize, low: u32) {
    reg.write32(offset, low);
    reg.write32(offset + 4, 0);
}

impl Consumer {
    pub fn setup(reg: &Registers, arena: &mut Arena, interrupter: usize) -> Self {
        let entries = Buffer::new(arena, ENTRIES * 16);
        let mut table = Buffer::new(arena, 64);
        table.set(0, entries.address());
        table.set(8, ENTRIES as u32);
        fence(Ordering::Release);

        reg.write32(interrupter, 0);
        reg.write32(interrupter + 8, 1);
        write_pointer(reg, interrupter + 24, entries.address());
        write_pointer(reg, interrupter + 16, table.address());
        Self {
            entries,
            offset: 0,
            cycle: true,
            interrupter,
        }
    }

    pub fn next(&mut self, reg: &Registers) -> Option<Event> {
        let i = self.offset * 16;
        let control = self.entries.dword(i + 12);
        if (control & 1 != 0) != self.cycle {
            return None;
        }
        fence(Ordering::Acquire);
        let pointer = u64::from(self.entries.dword(i)) | u64::from(self.entries.dword(i + 4)) << 32;
        let status = self.entries.dword(i + 8);
        self.offset += 1;
        if self.offset == ENTRIES {
            self.offset = 0;
            self.cycle = !self.cycle;
        }
        fence(Ordering::SeqCst);
        write_pointer(
            reg,
            self.interrupter + 24,
            (self.entries.address() + self.offset as u32 * 16) | 8,
        );
        Some(Event {
            pointer,
            status,
            control,
        })
    }
}
