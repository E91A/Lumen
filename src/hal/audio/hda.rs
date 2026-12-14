use super::{Clip, Registers, PCM_BYTES};
use crate::{
    arch::timer,
    hal::{arena::Arena, pci::Function},
    log,
};
use core::sync::atomic::{fence, Ordering};

const CAPS: usize = 0x00;
const GLOBAL: usize = 0x08;
const PRESENT: usize = 0x0e;
const INTERRUPTS: usize = 0x20;
const CORB: usize = 0x4c;
const RIRB: usize = 0x5c;
const COMMAND: usize = 0x60;
const RESPONSE: usize = 0x64;
const STATUS: usize = 0x68;

const STREAMS: usize = 0x80;
const STRIDE: usize = 32;
const CYCLE: usize = 8;
const LAST: usize = 12;
const FORMAT: usize = 18;
const TABLE: usize = 24;
const TAG: u32 = 1 << 20;
const RUN: u32 = 2;
const RESET: u32 = 1;
const DONE: u32 = 1 << 26;
const ERRORS: u32 = 3 << 27;
const STEREO_48K: u16 = 0x11;

const SILENCE: usize = 48_000 * 4 / 2;

const DRAIN: usize = 48_000 * 4 / 10;

pub struct Output {
    reg: Registers,
    stream: usize,
    table: u64,
    deadline: Option<u64>,
    samples: &'static mut [u8],
}

fn verb(reg: &Registers, node: u8, payload: u32) -> Option<u32> {
    if !reg.wait16(STATUS, 1, 0) {
        return None;
    }
    reg.write16(STATUS, 2);
    reg.write32(COMMAND, u32::from(node) << 20 | payload);
    reg.write16(STATUS, 1);
    if !reg.wait16(STATUS, 3, 2) {
        return None;
    }
    let value = reg.read32(RESPONSE);
    reg.write16(STATUS, 2);
    Some(value)
}

fn configure_codec(reg: &Registers) -> Option<()> {
    let id = verb(reg, 0, 0xf0000)?;
    log!("AUDIO codec={:08x}", id);
    if !matches!(id, 0x1af4_0011 | 0x1af4_0012) {
        return None;
    }
    let dac = verb(reg, 2, 0xf0009)?;
    if (dac >> 20) & 15 != 0 || dac & 1 == 0 {
        return None;
    }
    verb(reg, 2, 0x20000 | u32::from(STEREO_48K))?;
    verb(reg, 2, 0x70610)?;
    verb(reg, 3, 0x70740)?;
    if dac & 4 != 0 {
        verb(reg, 2, 0x3b03c)?;
    }
    Some(())
}

impl Output {
    pub fn init(card: Function, reg: Registers, arena: &mut Arena) -> Option<Self> {
        card.enable_memory_dma();
        reg.write32(INTERRUPTS, 0);
        reg.write8(CORB, 0);
        reg.write8(RIRB, 0);
        reg.write32(GLOBAL, 0);
        if !reg.wait16(GLOBAL, 1, 0) {
            return None;
        }
        crate::arch::idle();
        reg.write32(GLOBAL, 1);
        if !reg.wait16(GLOBAL, 1, 1) {
            return None;
        }
        crate::arch::idle();
        let caps = reg.read16(CAPS);
        log!(
            "AUDIO hda caps={:04x} codecs={:04x}",
            caps,
            reg.read16(PRESENT)
        );
        if caps >> 12 == 0 || reg.read16(PRESENT) & 1 == 0 {
            return None;
        }
        let stream = STREAMS + usize::from((caps >> 8) & 15) * STRIDE;
        configure_codec(&reg)?;
        let samples = arena.bytes(PCM_BYTES + SILENCE);
        let table = arena.bytes(32);
        for (index, (start, bytes, flag)) in [
            (0, PCM_BYTES + DRAIN, 1u32),
            (PCM_BYTES + DRAIN, SILENCE - DRAIN, 0),
        ]
        .into_iter()
        .enumerate()
        {
            let slot = &mut table[index * 16..][..16];
            let address = samples.as_ptr() as u64 + start as u64;
            slot[..8].copy_from_slice(&address.to_le_bytes());
            slot[8..12].copy_from_slice(&(bytes as u32).to_le_bytes());
            slot[12..].copy_from_slice(&flag.to_le_bytes());
        }
        let output = Self {
            reg,
            stream,
            samples,
            table: table.as_ptr() as u64,
            deadline: None,
        };
        output.reset().then_some(output)
    }

    fn reset(&self) -> bool {
        let s = self.stream;
        self.reg.write32(s, TAG);
        if !self.reg.wait16(s, RUN as u16, 0) {
            return false;
        }
        self.reg.write32(s, RESET);
        if !self.reg.wait16(s, 1, 1) {
            return false;
        }
        self.reg.write32(s, TAG | DONE | ERRORS);
        self.reg.wait16(s, 1, 0)
    }

    pub fn play(&mut self, clip: Clip<'_>) -> bool {
        self.deadline = None;
        if !self.reset() {
            return false;
        }
        fence(Ordering::Acquire);
        clip.render(&mut self.samples[..PCM_BYTES]);
        let s = self.stream;
        self.reg.write32(s + TABLE, self.table as u32);
        self.reg.write32(s + TABLE + 4, (self.table >> 32) as u32);
        self.reg.write32(s + CYCLE, (PCM_BYTES + SILENCE) as u32);
        self.reg.write16(s + LAST, 1);
        self.reg.write16(s + FORMAT, STEREO_48K);
        fence(Ordering::Release);
        self.reg.write32(s, TAG | RUN);
        self.deadline = Some(timer::ticks() + timer::HZ * 3 / 4);
        self.reg.read32(s) & RUN != 0
    }

    pub fn poll(&mut self) {
        let Some(deadline) = self.deadline else {
            return;
        };
        let state = self.reg.read32(self.stream);
        if state & (DONE | ERRORS) != 0 || timer::ticks() >= deadline {
            self.reg.write32(self.stream, TAG | DONE | ERRORS);
            self.deadline = None;
            log!(
                "AUDIO complete={} error={}",
                state & DONE != 0,
                state & ERRORS != 0
            );
        }
    }
}
