mod heap;
mod intel;
mod realtek;
mod serial;
mod virtio;

use super::{arena::Arena, entropy, pci::Function, rtc};
use crate::arch::timer;
use lumen::transport::{
    ethernet::{self, FRAME},
    Decoder, MAX_REQUEST,
};
use lumen_internet::{Client, Hardware};

pub type Registers = super::mmio::Registers<0x20000>;
pub enum Mapping {
    Intel(Registers),
    Virtio(super::virtio::Registers),
}

const DEADLINE: u64 = 26 * timer::HZ;

#[derive(Clone, Copy, Default)]
pub enum Link {
    #[default]
    Native,
    Serial,
    Ethernet,
}

enum Device {
    Serial,
    Intel(intel::Intel),
    Realtek(realtek::Realtek),
    Virtio(&'static mut virtio::Virtio),
}

impl Device {
    fn mac(&self) -> Option<[u8; 6]> {
        match self {
            Self::Intel(nic) => Some(nic.mac),
            Self::Realtek(nic) => Some(nic.mac),
            Self::Virtio(nic) => Some(nic.mac),
            Self::Serial => None,
        }
    }

    fn send(&mut self, serial: u32, message: &str) -> bool {
        if matches!(self, Self::Serial) {
            return serial::send(serial, message);
        }
        let mut frame = [0; FRAME];
        let Some(len) = ethernet::request(serial, message.as_bytes(), &mut frame) else {
            return false;
        };
        self.send_frame(&frame[..len])
    }

    fn read(&mut self, decoder: &mut Decoder, serial: u32) -> bool {
        if matches!(self, Self::Serial) {
            for _ in 0..2048 {
                let Some(byte) = serial::read() else {
                    break;
                };
                if decoder.feed(byte) == Some(serial) {
                    return true;
                }
            }
        } else {
            let mut frame = [0; FRAME];
            for _ in 0..16 {
                let Some(len) = self.receive_frame(&mut frame) else {
                    break;
                };
                if decoder.packet(serial, &frame[..len]) {
                    return true;
                }
            }
        }
        false
    }
}

impl Hardware for Device {
    fn send_frame(&mut self, frame: &[u8]) -> bool {
        match self {
            Self::Intel(nic) => nic.send(frame),
            Self::Realtek(nic) => nic.send(frame),
            Self::Virtio(nic) => nic.send(frame),
            Self::Serial => false,
        }
    }

    fn receive_frame(&mut self, frame: &mut [u8; FRAME]) -> Option<usize> {
        match self {
            Self::Intel(nic) => nic.receive(frame),
            Self::Realtek(nic) => nic.receive(frame),
            Self::Virtio(nic) => nic.receive(frame),
            Self::Serial => None,
        }
    }
}

fn milliseconds() -> u64 {
    timer::ticks().saturating_mul(1000 / timer::HZ)
}

pub struct Network {
    client: Option<Client>,
    heap: heap::NetworkHeap,
    disabled_report: bool,
    decoder: Decoder,
    serial: u32,
    deadline: Option<u64>,
    greeting: u8,
    device: Device,
}

impl Network {
    pub fn connect(
        link: Link,
        card: Option<Function>,
        regs: Option<Mapping>,
        arena: &mut Arena,
    ) -> Option<Self> {
        let native = matches!(link, Link::Native);
        let device = match link {
            Link::Serial if serial::attach() => Device::Serial,
            Link::Serial => return None,
            Link::Ethernet | Link::Native => {
                let card = card?;
                match regs {
                    Some(Mapping::Intel(regs)) => {
                        Device::Intel(intel::Intel::bind(card, regs, arena, native)?)
                    }
                    Some(Mapping::Virtio(regs)) => {
                        Device::Virtio(virtio::Virtio::bind(card, regs, arena, native)?)
                    }
                    None => Device::Realtek(realtek::Realtek::bind(card, arena, native)?),
                }
            }
        };
        let client = if native {
            let mac = device.mac()?;
            entropy::random::<8>()?;
            Some(Client::new(mac)?)
        } else {
            None
        };
        let mut network = Self {
            client,
            heap: heap::NetworkHeap::default(),
            disabled_report: native,
            decoder: Decoder::default(),
            serial: 0,
            deadline: None,
            greeting: 0,
            device,
        };
        crate::log!("READER transport={}", network.name());
        if native {
            crate::log!("READER native=ipv4/https tls=1.3,1.2");
        } else {
            network.hello(1);
        }
        Some(network)
    }

    pub fn tracker_report(&self) -> Option<&lumen_internet::BlockReport> {
        self.client.as_ref().map(Client::tracker_report)
    }

    pub fn heap_kib(&self) -> usize {
        self.heap.size_kib()
    }

    pub fn name(&self) -> &'static str {
        match self.device {
            Device::Intel(_) => "Intel 82540EM",
            Device::Realtek(_) => "Realtek RTL8139",
            Device::Virtio(_) => "Virtio Ethernet",
            Device::Serial => "Serial",
        }
    }

    fn hello(&mut self, attempt: u8) {
        self.send_bridge("HELLO");
        self.greeting = attempt;
        self.deadline = Some(timer::ticks() + timer::HZ * 2);
    }

    pub fn request(&mut self, message: &str, arena: &mut Arena, french: bool) -> bool {
        if !(1..=MAX_REQUEST).contains(&message.len()) || !message.is_ascii() {
            return false;
        }
        if let Some(client) = &mut self.client {
            if message == "ON" && !self.heap.enable(arena) {
                return false;
            }
            if message == "OFF" {
                let Some(mac) = self.device.mac() else {
                    return false;
                };

                let Some(empty) = Client::new(mac) else {
                    return false;
                };
                *client = empty;
                self.heap.disable(arena);
                self.disabled_report = true;
                return true;
            }
            if !self.heap.active() {
                if message != "HELLO" {
                    return false;
                }
                self.disabled_report = true;
                return true;
            }
            self.disabled_report = false;
            let random = entropy::random::<8>().map(u64::from_le_bytes);
            let time = if message.starts_with("GET ") || message.starts_with("ONCE ") {
                client.prefer_french(french);
                rtc::utc()
            } else {
                None
            };
            client.request(message, milliseconds(), time, random, &mut self.device);
            return self.heap.prepare(client, arena);
        }
        !message.starts_with("ONCE ") && self.send_bridge(message)
    }

    fn send_bridge(&mut self, message: &str) -> bool {
        self.greeting = 0;
        self.serial = self.serial.wrapping_add(1);
        self.deadline = None;
        if !self.device.send(self.serial, message) {
            return false;
        }
        self.deadline = Some(timer::ticks() + DEADLINE);
        true
    }

    pub fn cancel(&mut self) {
        if let Some(client) = &mut self.client {
            client.cancel();
        }
        self.deadline = None;
        self.decoder.reset();
    }

    pub fn release_idle(&mut self, arena: &mut Arena) {
        if self.client.as_ref().is_some_and(Client::idle) {
            self.heap.idle(arena);
        }
    }

    pub fn resource(
        &mut self,
        page: lumen_internet::Page<'_>,
        message: &str,
        arena: &mut Arena,
    ) -> Option<usize> {
        if !self.heap.active() {
            return None;
        }
        let client = self.client.as_mut()?;
        let random = entropy::random::<8>().map(u64::from_le_bytes);
        let slot = client.resource(page, message, milliseconds(), rtc::utc(), random)?;
        if !self.heap.prepare(client, arena) {
            return None;
        }
        if cfg!(any(feature = "trace-apps", feature = "diagnostics")) {
            crate::log!(
                "NETWORK resource reused={} dns_hits={} slot={}",
                client.reused_connection(),
                client.cached_lookups(),
                slot
            );
        }
        Some(slot)
    }

    pub fn poll(&mut self) -> Option<lumen_internet::Packet<'_>> {
        use lumen_internet::Packet;
        if self.client.is_some() {
            if core::mem::take(&mut self.disabled_report) {
                return Some(Packet::plain("STATUS\t0\tnative"));
            }
            if !self.heap.active() {
                return None;
            }
            return self
                .client
                .as_mut()?
                .packet(milliseconds(), &mut self.device);
        }
        let limit = self.deadline?;
        if self.device.read(&mut self.decoder, self.serial) {
            self.deadline = None;
            self.greeting = 0;
            return Some(Packet::plain(
                self.decoder.body().unwrap_or("ERROR\tInvalid response."),
            ));
        }
        if timer::ticks() >= limit {
            self.deadline = None;
            self.decoder.reset();
            if (1..4).contains(&self.greeting) {
                self.hello(self.greeting + 1);
                return None;
            }
            crate::log!("READER timeout");
            return Some(Packet::plain("ERROR\tGateway timed out."));
        }
        None
    }
}
