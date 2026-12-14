use super::{
    rings::{write_pointer, Consumer, Event, Producer},
    Arena, Buffer, Function, Registers, APERTURE, SLOTS,
};
use crate::arch::{self, timer};
use core::sync::atomic::{fence, Ordering};
use lumen::devices::usb::Speed;

const HALTED: u32 = 1;
const NOT_READY: u32 = 1 << 11;
const RESET: u32 = 2;
const PORT_CHANGES: u32 = 0x7f << 17;
const COMMAND_DONE: u32 = 33;
const TRANSFER_DONE: u32 = 32;

pub(super) struct Controller {
    reg: Registers,
    op: usize,
    bell: usize,
    pub ports: usize,
    pub slots: usize,
    pub stride: usize,
    dcbaa: Buffer,
    commands: Producer,
    events: Consumer,
    deferred: [Option<Event>; SLOTS],
    failed: bool,
}

fn wait(mut predicate: impl FnMut() -> bool) -> Option<()> {
    let start = timer::ticks();
    for spin in 0..256 {
        if predicate() {
            return Some(());
        }
        if timer::ticks().saturating_sub(start) > timer::HZ {
            return None;
        }
        if spin < 64 {
            core::hint::spin_loop();
        } else {
            arch::idle();
        }
    }
    None
}

fn handoff(reg: &Registers, mut location: usize) -> Option<()> {
    for _ in 0..64 {
        if location == 0 {
            return Some(());
        }
        if location + 8 > APERTURE {
            return None;
        }
        let capability = reg.read32(location);
        if capability & 255 == 1 {
            reg.write8(location + 3, 1);

            wait(|| reg.read32(location) & (1 << 16) == 0)?;
            reg.write32(location + 4, 0);
            return Some(());
        }
        let next = ((capability >> 8) & 255) as usize * 4;
        if next == 0 {
            return Some(());
        }
        location += next;
    }
    None
}

impl Controller {
    pub fn start(pci: Function, reg: Registers, arena: &mut Arena) -> Option<Self> {
        pci.enable_memory();
        let header = reg.read32(0);
        let op = usize::from(header as u8);
        let version = (header >> 16) as u16;
        let params = reg.read32(4);
        let ports = (params >> 24) as usize;
        let slots = (params as u8 as usize).min(SLOTS);
        let hcs2 = reg.read32(8);
        let scratch = (((hcs2 >> 21) & 31) << 5 | (hcs2 >> 27)) as usize;
        let cap = reg.read32(16);
        let stride = if cap & 4 == 0 { 32 } else { 64 };
        let bell = (reg.read32(20) & !3) as usize;
        let runtime = (reg.read32(24) & !31) as usize;
        if !(0x0096..=0x0120).contains(&version)
            || op < 32
            || !op.is_multiple_of(4)
            || ports == 0
            || slots == 0
            || scratch > 64
            || op + 0x400 + ports * 16 > APERTURE
            || bell < op + 0x400
            || bell + (slots + 1) * 4 > APERTURE
            || runtime < op + 0x400
            || runtime + 64 > APERTURE
            || arena.remaining() < 2 * 1024 * 1024
        {
            return None;
        }
        handoff(&reg, (cap >> 16) as usize * 4)?;
        wait(|| reg.read32(op + 4) & NOT_READY == 0)?;
        reg.write32(op, 0);
        wait(|| reg.read32(op + 4) & HALTED != 0)?;
        reg.write32(op, RESET);
        wait(|| reg.read32(op) & RESET == 0 && reg.read32(op + 4) & NOT_READY == 0)?;
        if reg.read32(op + 8) & 1 == 0 {
            return None;
        }
        let mut dcbaa = Buffer::new(arena, 2048);
        if scratch != 0 {
            let mut array = Buffer::new(arena, scratch * 8);
            for i in 0..scratch {
                array.set(i * 8, Buffer::new(arena, 4096).address());
            }
            dcbaa.set(0, array.address());
        }
        let commands = Producer::new(arena);
        reg.write32(op + 0x38, slots as u32);
        write_pointer(&reg, op + 0x30, dcbaa.address());
        write_pointer(&reg, op + 0x18, commands.initial());
        let events = Consumer::setup(&reg, arena, runtime + 0x20);
        pci.enable_memory_dma();
        fence(Ordering::SeqCst);
        reg.write32(op, 1);
        wait(|| reg.read32(op + 4) & HALTED == 0)?;
        crate::log!(
            "USB xHCI version={:04x} ports={} slots={} context={}",
            version,
            ports,
            slots,
            stride
        );
        Some(Self {
            reg,
            op,
            bell,
            ports,
            slots,
            stride,
            dcbaa,
            commands,
            events,
            deferred: [None; SLOTS],
            failed: false,
        })
    }

    pub fn reset(&mut self, port: usize) -> Option<Speed> {
        if port == 0 || port > self.ports || self.failed {
            return None;
        }
        let offset = self.op + 0x400 + (port - 1) * 16;
        let portsc = || self.reg.read32(offset);
        let state = portsc();
        if state & 1 == 0 {
            return None;
        }

        let power = 1 << 9;
        if state & 2 == 0 || (state >> 10) & 15 < 4 {
            self.reg.write32(offset, power | (1 << 4));
            wait(|| portsc() & ((1 << 4) | 3) == 3)?;
        }
        let current = portsc();
        self.reg.write32(offset, power | (current & PORT_CHANGES));
        if current & 3 != 3 {
            return None;
        }
        Speed::from_code(((current >> 10) & 15) as u8)
    }

    pub fn assign(&mut self, slot: u8, context: &Buffer) {
        self.dcbaa.set(usize::from(slot) * 8, context.address());
    }

    pub fn ring(&self, slot: u8, endpoint: u8) {
        fence(Ordering::SeqCst);
        self.reg
            .write32(self.bell + usize::from(slot) * 4, endpoint.into());
    }

    fn keep(&mut self, event: Event) {
        if event.kind() != TRANSFER_DONE {
            return;
        }
        if let Some(i) = usize::from(event.slot())
            .checked_sub(1)
            .filter(|&i| i < self.slots)
        {
            self.deferred[i] = Some(event);
        }
    }

    pub fn drain(&mut self) {
        for _ in 0..64 {
            let Some(event) = self.events.next(&self.reg) else {
                return;
            };
            self.keep(event);
        }
    }

    pub fn take(&mut self, slot: u8) -> Option<Event> {
        self.deferred[usize::from(slot) - 1].take()
    }

    fn completion(&mut self, kind: u32, address: u32, slot: u8, endpoint: u8) -> Option<Event> {
        if self.failed {
            return None;
        }
        let mut found = None;
        let complete = wait(|| {
            for _ in 0..32 {
                let Some(event) = self.events.next(&self.reg) else {
                    break;
                };
                if event.kind() == kind
                    && (event.pointer == u64::from(address)
                        || (kind == TRANSFER_DONE
                            && event.slot() == slot
                            && event.endpoint() == endpoint
                            && event.completion() != 1))
                {
                    found = Some(event);
                    return true;
                }
                self.keep(event);
            }
            false
        });
        if complete.is_none() {
            self.failed = true;
            crate::log!(
                "USB controller timeout on slot={} endpoint={}",
                slot,
                endpoint
            );
        }
        found
    }

    pub fn command(&mut self, command: u32, slot: u8, input: u32) -> Option<u8> {
        if self.failed {
            return None;
        }
        let ptr = self
            .commands
            .enqueue(input.into(), 0, (command << 10) | (u32::from(slot) << 24));
        self.ring(0, 0);
        let event = self.completion(COMMAND_DONE, ptr, 0, 0)?;
        if event.completion() != 1 {
            crate::log!("USB command={} status={}", command, event.completion());
            return None;
        }
        let id = event.slot();
        (id != 0 && usize::from(id) <= self.slots && (slot == 0 || id == slot)).then_some(id)
    }

    pub fn transfer(&mut self, slot: u8, endpoint: u8, address: u32) -> Option<Event> {
        if self.failed {
            return None;
        }
        self.ring(slot, endpoint);
        let event = self.completion(TRANSFER_DONE, address, slot, endpoint)?;
        if event.slot() != slot
            || event.endpoint() != endpoint
            || event.pointer != u64::from(address)
        {
            return None;
        }
        Some(event)
    }
}
