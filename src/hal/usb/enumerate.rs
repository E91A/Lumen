use super::{
    controller::Controller,
    rings::{Producer, COMPLETE},
    Arena, Buffer,
};
use lumen::devices::usb::{Endpoint, Function, Interface, Speed};

const ENABLE_SLOT: u32 = 9;
const DISABLE_SLOT: u32 = 10;
const ADDRESS_DEVICE: u32 = 11;
const CONFIGURE_ENDPOINT: u32 = 12;
const EVALUATE_CONTEXT: u32 = 13;
const CONTROL_SIZE: usize = 1024;

pub(super) struct Pipe {
    pub ring: Producer,
    pub endpoint: Endpoint,
}

pub(super) struct Device {
    pub slot: u8,
    pub kind: Function,
    pub input: Pipe,
    pub output: Option<Pipe>,
}

struct Control {
    slot: u8,
    ring: Producer,
    data: Buffer,
    context: Buffer,
    device: Buffer,
    stride: usize,
}

impl Control {
    fn new(bus: &mut Controller, slot: u8, arena: &mut Arena) -> Self {
        let device = Buffer::new(arena, bus.stride * 32);
        bus.assign(slot, &device);
        Self {
            slot,
            device,
            stride: bus.stride,
            ring: Producer::new(arena),
            data: Buffer::new(arena, CONTROL_SIZE),
            context: Buffer::new(arena, 64 * 33),
        }
    }

    fn header(&mut self, flags: u32) {
        self.context.copy_from(0, &[0; 64 * 33]);
        self.context.set(4, flags);
    }

    fn address(&mut self, bus: &mut Controller, port: usize, speed: Speed) -> Option<()> {
        self.header(3);
        let s = self.stride;
        let packet = u32::from(speed.initial_packet());
        self.context.set(s, (1 << 27) | ((speed as u32) << 20));
        self.context.set(s + 4, (port as u32) << 16);
        self.context
            .set(s * 2 + 4, (packet << 16) | (4 << 3) | (3 << 1));
        self.context.set(s * 2 + 8, self.ring.initial());
        self.context.set(s * 2 + 16, 8);
        bus.command(ADDRESS_DEVICE, self.slot, self.context.address())?;
        Some(())
    }

    fn change_packet(&mut self, bus: &mut Controller, packet: u16) -> Option<()> {
        let s = self.stride;
        self.header(2);

        self.context.set(s * 2 + 4, u32::from(packet) << 16);
        bus.command(EVALUATE_CONTEXT, self.slot, self.context.address())?;
        Some(())
    }

    fn request(&mut self, bus: &mut Controller, setup: [u8; 8]) -> Option<()> {
        let count = u16::from_le_bytes([setup[6], setup[7]]);
        if usize::from(count) > CONTROL_SIZE {
            return None;
        }
        let data = count > 0;
        if data && setup[0] & 128 == 0 {
            return None;
        }
        let setup_flags = (2 << 10) | (1 << 6) | if data { 3 << 16 } else { 0 };
        self.ring.enqueue(u64::from_le_bytes(setup), 8, setup_flags);
        if data {
            self.ring.enqueue(
                self.data.address().into(),
                count.into(),
                (3 << 10) | (1 << 16),
            );
        }
        let status = (4 << 10) | COMPLETE | if data { 0 } else { 1 << 16 };
        let address = self.ring.enqueue(0, 0, status);
        let event = bus.transfer(self.slot, 1, address)?;
        (event.completion() == 1).then_some(())
    }

    fn descriptor(&mut self, bus: &mut Controller, kind: u8, out: &mut [u8]) -> Option<()> {
        if out.len() > CONTROL_SIZE {
            return None;
        }
        let [lo, hi] = (out.len() as u16).to_le_bytes();
        self.data.copy_from(0, &[0; CONTROL_SIZE]);
        self.request(bus, [0x80, 6, 0, kind, 0, 0, lo, hi])?;
        self.data.copy_into(0, out);
        Some(())
    }

    fn configure_pipe(&mut self, arena: &mut Arena, ep: Endpoint, interrupt: bool) -> Pipe {
        let ring = Producer::new(arena);
        let i = self.stride * (1 + usize::from(ep.dci()));
        let packet = u32::from(ep.packet);
        let kind = if interrupt {
            7
        } else if ep.address & 128 != 0 {
            6
        } else {
            2
        };
        self.context.set(i, u32::from(ep.interval) << 16);
        self.context
            .set(i + 4, (packet << 16) | (kind << 3) | (3 << 1));
        self.context.set(i + 8, ring.initial());
        self.context.set(
            i + 16,
            if interrupt {
                (packet << 16) | packet
            } else {
                packet
            },
        );
        Pipe { ring, endpoint: ep }
    }

    fn configure(
        &mut self,
        bus: &mut Controller,
        interface: Interface,
        arena: &mut Arena,
    ) -> Option<Device> {
        let interrupt = interface.kind != Function::Storage;
        let s = self.stride;
        let input = interface.input.dci();
        let output = interface.output.map(Endpoint::dci).unwrap_or(0);
        let entries = u32::from(input.max(output));
        self.header(1 | (1 << input) | (1 << output));
        self.context
            .set(s, (self.device.dword(0) & 0x07ff_ffff) | (entries << 27));
        self.context.set(s + 4, self.device.dword(4));
        self.context.set(s + 8, self.device.dword(8));
        let input = self.configure_pipe(arena, interface.input, interrupt);
        let output = interface
            .output
            .map(|ep| self.configure_pipe(arena, ep, false));
        bus.command(CONFIGURE_ENDPOINT, self.slot, self.context.address())?;
        self.request(bus, [0, 9, interface.configuration, 0, 0, 0, 0, 0])?;
        if interrupt {
            self.request(bus, [0x21, 11, 0, 0, interface.number, 0, 0, 0])?;
        }
        Some(Device {
            slot: self.slot,
            kind: interface.kind,
            input,
            output,
        })
    }
}

fn probe(
    bus: &mut Controller,
    port: usize,
    slot: u8,
    speed: Speed,
    arena: &mut Arena,
) -> Option<Device> {
    let mut control = Control::new(bus, slot, arena);
    control.address(bus, port, speed)?;
    let mut device = [0; 8];
    control.descriptor(bus, 1, &mut device)?;
    if device[0] != 18 || device[1] != 1 || device[4] == 9 {
        return None;
    }
    let packet = speed.control_packet(device[7])?;
    if speed.initial_packet() != packet {
        control.change_packet(bus, packet)?;
    }
    let mut bytes = [0; CONTROL_SIZE];
    control.descriptor(bus, 2, &mut bytes[..9])?;
    let size = Interface::size(&bytes)?;
    control.descriptor(bus, 2, &mut bytes[..size])?;
    let config = Interface::decode(speed, &bytes[..size])?;
    control.configure(bus, config, arena)
}

pub(super) fn connect(bus: &mut Controller, port: usize, arena: &mut Arena) -> Option<Device> {
    if arena.remaining() < 128 * 1024 {
        return None;
    }
    let speed = bus.reset(port)?;
    let slot = bus.command(ENABLE_SLOT, 0, 0)?;
    let device = probe(bus, port, slot, speed, arena);
    if let Some(ref dev) = device {
        crate::log!(
            "USB port={} slot={} speed={:?} device={:?}",
            port,
            slot,
            speed,
            dev.kind
        );
    } else {
        let _ = bus.command(DISABLE_SLOT, slot, 0);
        crate::log!("USB port={} ignored", port);
    }
    device
}
