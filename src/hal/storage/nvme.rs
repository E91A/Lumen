use super::{Backend, Drive};
use crate::{
    arch::timer,
    hal::{arena::Arena, dma::Buffer, mmio::Registers, pci::Function},
};
use core::sync::atomic::{fence, Ordering};
use lumen::{
    fixed::Text,
    storage::{Error, Result, CHUNK, SECTOR},
};

pub type Controller = Registers<8192>;
const DEPTH: u16 = 16;
const PAGE: usize = 4096;
const CC: usize = 0x14;
const CSTS: usize = 0x1c;
const SQE: usize = 64;
const CQE: usize = 16;

fn wait(mut predicate: impl FnMut() -> bool) -> bool {
    let start = timer::ticks();
    for i in 0..8_000_000 {
        if predicate() {
            return true;
        }
        if i % 1024 == 0 && timer::ticks().wrapping_sub(start) > 500 {
            return false;
        }
        core::hint::spin_loop();
    }
    false
}

struct Queue {
    submission: Buffer,
    completion: Buffer,
    ring: usize,
    ack: usize,
    id: u16,
    tail: u16,
    head: u16,
    phase: u16,
    token: u16,
    ready: bool,
}

impl Queue {
    fn new(arena: &mut Arena, id: u16, stride: usize) -> Self {
        let ring = 0x1000 + 2 * id as usize * stride;
        Self {
            submission: Buffer::new(arena, PAGE),
            completion: Buffer::new(arena, PAGE),
            ring,
            ack: ring + stride,
            id,
            tail: 0,
            head: 0,
            phase: 1,
            token: 0,
            ready: true,
        }
    }

    fn submit(&mut self, regs: &Controller, mut command: [u32; 16]) -> bool {
        if !self.ready || regs.read32(CSTS) & 3 != 1 {
            return false;
        }
        self.ready = false;
        self.token = self.token.wrapping_add(1);
        command[0] |= u32::from(self.token) << 16;
        for (i, dword) in command.into_iter().enumerate() {
            self.submission.set(self.tail as usize * SQE + i * 4, dword);
        }
        self.tail = (self.tail + 1) % DEPTH;
        let entry = self.head as usize * CQE;
        fence(Ordering::Release);
        regs.write32(self.ring, u32::from(self.tail));
        let poll = || self.completion.word(entry + 14) & 1 == self.phase;
        let done = if self.id != 0 && command[0] & 255 == 0 {
            super::wait_flush(poll)
        } else {
            wait(poll)
        };
        if !done {
            return false;
        }
        fence(Ordering::Acquire);
        let tag = self.completion.word(entry + 12);
        let status = self.completion.word(entry + 14) >> 1;
        if tag != self.token || self.completion.word(entry + 10) != self.id || status != 0 {
            crate::log!("NVME completion queue={} status={:#x}", self.id, status);
            return false;
        }
        self.head += 1;
        if self.head == DEPTH {
            self.head = 0;
            self.phase ^= 1;
        }
        regs.write32(self.ack, u32::from(self.head));
        self.ready = true;
        true
    }
}

fn name<const N: usize>(data: &Buffer, offset: usize) -> Text<N> {
    let mut bytes = [0; N];
    data.copy_into(offset, &mut bytes);
    for b in &mut bytes {
        if !b.is_ascii_graphic() {
            *b = b' ';
        }
    }
    Text::from_str_lossy(core::str::from_utf8(&bytes).unwrap_or("").trim())
}

pub(super) struct Nvme {
    regs: Controller,
    io: Queue,
    data: Buffer,
    pages: Buffer,
    limit: usize,
    ns: u32,
}

impl Nvme {
    pub(super) fn detect(pci: Function, regs: Controller, arena: &mut Arena) -> Option<Drive> {
        pci.enable_memory_dma();
        let lower = regs.read32(0);
        let upper = regs.read32(4);
        let stride = 4usize << (upper & 15);
        if lower & 0xffff < u32::from(DEPTH - 1)
            || upper & 0x20 == 0
            || upper & 0x000f_0000 != 0
            || 0x1000 + 3 * stride >= 8192
        {
            return None;
        }
        regs.write32(0x0c, u32::MAX);
        regs.write32(CC, regs.read32(CC) & !1);
        if !wait(|| regs.read32(CSTS) & 1 == 0) {
            return None;
        }
        let mut admin = Queue::new(arena, 0, stride);
        let io = Queue::new(arena, 1, stride);
        let data = Buffer::new(arena, CHUNK);
        let mut pages = Buffer::new(arena, PAGE);
        let depth = u32::from(DEPTH - 1);
        regs.write32(0x24, depth | (depth << 16));
        regs.write32(0x28, admin.submission.address());
        regs.write32(0x2c, 0);
        regs.write32(0x30, admin.completion.address());
        regs.write32(0x34, 0);
        fence(Ordering::Release);
        regs.write32(CC, (4 << 20) | (6 << 16) | 1);
        if !wait(|| regs.read32(CSTS) & 3 == 1) {
            return None;
        }

        let mut cmd = [0; 16];
        cmd[0] = 6;
        cmd[6] = data.address();
        cmd[10] = 1;
        if !admin.submit(&regs, cmd) || data.dword(516) == 0 {
            return None;
        }
        let model = name(&data, 24);
        let serial = name(&data, 4);
        let mdts = data.byte(77);
        let limit = if mdts == 0 {
            CHUNK
        } else {
            CHUNK.min(PAGE << mdts.min(4))
        };

        let ns = 1;
        cmd[1] = ns;
        cmd[10] = 0;
        if !admin.submit(&regs, cmd) {
            return None;
        }
        let blocks = u64::from(data.dword(0)) | (u64::from(data.dword(4)) << 32);
        let format = data.byte(26);
        if format > 15 || format > data.byte(25) || blocks == 0 || data.byte(29) & 7 != 0 {
            return None;
        }
        let lbaf = 128 + format as usize * 4;
        if data.word(lbaf) != 0 || data.byte(lbaf + 2) != 9 {
            return None;
        }

        let mut count = [0; 16];
        count[0] = 9;
        count[10] = 7;
        if !admin.submit(&regs, count) {
            return None;
        }
        for (op, address, flags) in [
            (5, io.completion.address(), 1),
            (1, io.submission.address(), 0x10001),
        ] {
            let mut queue = [0; 16];
            queue[0] = op;
            queue[6] = address;
            queue[10] = 1 | (depth << 16);
            queue[11] = flags;
            if !admin.submit(&regs, queue) {
                return None;
            }
        }
        for i in 1..CHUNK / PAGE {
            pages.set((i - 1) * 8, data.address() + (i * PAGE) as u32);
        }
        let controller = Self {
            regs,
            io,
            data,
            pages,
            limit,
            ns,
        };
        Some(Drive {
            name: "NVMe 1",
            model,
            serial,
            blocks,
            backend: Backend::Nvme(controller),
        })
    }

    fn issue(&mut self, opcode: u32, lba: u64, len: usize) -> bool {
        let mut command = [0; 16];
        command[0] = opcode;
        command[1] = self.ns;
        if len != 0 {
            if len > self.limit || !len.is_multiple_of(SECTOR) {
                return false;
            }
            command[6] = self.data.address();
            command[8] = if len <= PAGE {
                0
            } else if len <= 2 * PAGE {
                self.data.address() + PAGE as u32
            } else {
                self.pages.address()
            };
            command[10] = lba as u32;
            command[11] = (lba >> 32) as u32;
            command[12] = (len / SECTOR - 1) as u32;
        }
        self.io.submit(&self.regs, command)
    }

    pub(super) fn read(&mut self, mut lba: u64, data: &mut [u8]) -> Result<()> {
        for piece in data.chunks_mut(self.limit) {
            if !self.issue(2, lba, piece.len()) {
                return Err(Error::Read);
            }
            self.data.copy_into(0, piece);
            lba += (piece.len() / SECTOR) as u64;
        }
        Ok(())
    }

    pub(super) fn write(&mut self, mut lba: u64, data: &[u8]) -> Result<()> {
        for piece in data.chunks(self.limit) {
            if !self.io.ready {
                return Err(Error::Write);
            }
            self.data.copy_from(0, piece);
            if !self.issue(1, lba, piece.len()) {
                return Err(Error::Write);
            }
            lba += (piece.len() / SECTOR) as u64;
        }
        Ok(())
    }

    pub(super) fn flush(&mut self) -> Result<()> {
        self.issue(0, 0, 0).then_some(()).ok_or(Error::Flush)
    }
}
