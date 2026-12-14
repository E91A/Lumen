mod controller;
mod enumerate;
mod rings;
mod storage;
pub use storage::Reader;

use super::{arena::Arena, dma::Buffer, input::Event, mmio, pci::Function};
use crate::arch::timer;
use controller::Controller;
use core::cell::RefCell;
use enumerate::Device;
use lumen::devices::usb::{self, Function as Kind};

pub const APERTURE: usize = 0x4000;
pub type Registers = mmio::Registers<APERTURE>;
pub const SLOTS: usize = 8;

struct Hid {
    device: Device,
    buffer: Buffer,
    keyboard: usb::Keyboard,
    pending: Option<u32>,
}

impl Hid {
    fn request(&mut self, bus: &Controller) {
        let input = &mut self.device.input;
        let bytes = u32::from(input.endpoint.packet);
        let pointer = input.ring.enqueue(
            self.buffer.address().into(),
            bytes,
            (1 << 10) | rings::COMPLETE | (1 << 2),
        );
        self.pending = Some(pointer);
        bus.ring(self.device.slot, input.endpoint.dci());
    }

    fn poll(&mut self, bus: &mut Controller, french: bool, ms: u64, events: &mut Queue) {
        let slot = self.device.slot;
        let Some(address) = self.pending else {
            return;
        };
        let Some(event) = bus.take(slot) else {
            if let Some(key) = self.keyboard.repeat(ms, french) {
                events.push(Event::Key(key));
            }
            return;
        };
        self.pending = None;
        let endpoint = self.device.input.endpoint;
        if event.pointer != u64::from(address) || event.endpoint() != endpoint.dci() {
            return;
        }
        let Some(len) = event.transferred(usize::from(endpoint.packet)) else {
            return;
        };
        let mut bytes = [0; 8];
        let count = len.min(bytes.len());
        self.buffer.copy_into(0, &mut bytes[..count]);
        match self.device.kind {
            Kind::Keyboard if len == 8 => self
                .keyboard
                .report(&bytes, french, ms, |stroke| events.push(Event::Key(stroke))),
            Kind::Mouse => {
                if let Some(motion) = usb::mouse(&bytes[..count]) {
                    events.push(Event::Pointer(motion));
                }
            }
            _ => (),
        }
        self.request(bus);
    }
}

#[derive(Default)]
struct Queue {
    entries: [Option<Event>; 16],
    count: usize,
}

impl Queue {
    fn push(&mut self, event: Event) {
        if let Some(target) = self.entries.get_mut(self.count) {
            *target = Some(event);
            self.count += 1;
        }
    }

    fn pop(&mut self) -> Option<Event> {
        if self.count == 0 {
            return None;
        }
        let first = self.entries[0].take();
        self.entries.copy_within(1..self.count, 0);
        self.count -= 1;
        self.entries[self.count] = None;
        first
    }
}

struct Host {
    bus: Controller,
    inputs: [Option<Hid>; SLOTS],
    storage: [Option<storage::Transport>; SLOTS],
    events: Queue,
}

pub struct Shared(RefCell<Host>);

impl Shared {
    pub fn poll(&self, french: bool) -> Option<Event> {
        let mut host = self.0.try_borrow_mut().ok()?;
        let Host {
            bus,
            inputs,
            events,
            ..
        } = &mut *host;
        if let Some(event) = events.pop() {
            return Some(event);
        }
        let ms = timer::ticks() * 1000 / timer::HZ;
        bus.drain();
        for input in inputs.iter_mut().flatten() {
            input.poll(bus, french, ms, events);
        }
        events.pop()
    }
}

pub fn start(
    card: Option<Function>,
    registers: Option<Registers>,
    arena: &mut Arena,
) -> Option<&'static Shared> {
    let card = card?;
    if registers.is_none() {
        crate::log!("USB register mapping unavailable");
    }
    let mut bus = Controller::start(card, registers?, arena)?;
    let mut inputs = core::array::from_fn(|_| None);
    let mut storage = core::array::from_fn(|_| None);
    let mut count = 0;
    for port in 1..=bus.ports.min(32) {
        if count == bus.slots {
            break;
        }
        let Some(device) = enumerate::connect(&mut bus, port, arena) else {
            continue;
        };
        if device.kind == Kind::Storage {
            storage[count] = storage::Transport::probe(&mut bus, device, arena);
        } else {
            inputs[count] = Some(Hid {
                device,
                buffer: Buffer::new(arena, 1024),
                keyboard: usb::Keyboard::default(),
                pending: None,
            });
        }
        count += 1;
    }
    for input in inputs.iter_mut().flatten() {
        input.request(&bus);
    }
    let host = Host {
        bus,
        inputs,
        storage,
        events: Queue::default(),
    };
    Some(arena.pin(Shared(RefCell::new(host))))
}
