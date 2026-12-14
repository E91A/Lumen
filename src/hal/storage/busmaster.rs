use crate::{
    arch::timer,
    hal::{
        arena::Arena,
        dma::Buffer,
        io::{read, write, write32},
        pci::Function,
    },
};
use core::sync::atomic::{fence, Ordering};
use lumen::storage::{CHUNK, SECTOR};

pub(super) struct Master {
    base: u16,
    list: Buffer,
    data: Buffer,
    valid: bool,
}

impl Master {
    pub fn bind(card: Function, port: u8, arena: &mut Arena) -> Option<Self> {
        if !matches!((card.vendor, card.product), (0x8086, 0x7010 | 0x7111))
            || card.config32(8) & 0x8000 == 0
        {
            return None;
        }
        let base = card.io_base(4, 16)? + u16::from(port) * 8;
        card.enable_io_dma();
        if read(base) & 1 != 0 {
            return None;
        }
        Some(Self {
            base,
            list: Buffer::new(arena, 16),
            data: Buffer::new(arena, CHUNK),
            valid: true,
        })
    }

    pub fn prepare(&mut self, len: usize, send: Option<&[u8]>) -> bool {
        if !self.valid
            || len > CHUNK
            || len == 0
            || !len.is_multiple_of(SECTOR)
            || read(self.base) & 1 != 0
        {
            return false;
        }
        self.valid = false;
        if let Some(data) = send {
            self.data.copy_from(0, data);
        }
        let start = self.data.address();
        let limit = (0x10000 - (start as usize & 0xffff)).min(len);
        self.list.set(0, start);
        self.list.set(
            4,
            (limit as u32 & 0xffff) | if limit == len { 1 << 31 } else { 0 },
        );
        if limit < len {
            self.list.set(8, start + limit as u32);
            self.list.set(12, (1 << 31) | (len - limit) as u32);
        }
        fence(Ordering::Release);
        write32(self.base + 4, self.list.address());
        write(self.base + 2, (read(self.base + 2) & 0x60) | 6);
        write(self.base, if send.is_some() { 0 } else { 8 });
        true
    }

    pub fn transfer(&mut self, mut receive: Option<&mut [u8]>) -> bool {
        let mode = if receive.is_some() { 8 } else { 0 };
        write(self.base, mode | 1);
        let start = timer::ticks();
        let mut complete = false;
        for i in 0..4_000_000 {
            let status = read(self.base + 2);
            if status & 2 != 0 {
                break;
            }
            if status & 5 == 4 {
                complete = true;
                break;
            }
            if i % 1024 == 0 && timer::ticks().wrapping_sub(start) > 300 {
                break;
            }
            core::hint::spin_loop();
        }
        write(self.base, mode);
        fence(Ordering::Acquire);
        if !complete || read(self.base + 2) & 3 != 0 {
            crate::log!(
                "IDE DMA failed status={:x} port={:x}",
                read(self.base + 2),
                self.base
            );
            return false;
        }
        if let Some(bytes) = receive.take() {
            self.data.copy_into(0, bytes);
        }
        self.valid = true;
        true
    }
}
