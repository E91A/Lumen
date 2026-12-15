use crate::hal::{
    arena::Arena,
    dma::Buffer,
    pci::Function,
    virtio::{Queue, Registers, Segment, Transport},
};
use lumen::{
    devices::virtio::net::{payload, HEADER, SLOT},
    transport::ethernet::{FRAME, GUEST},
};

const MAC: u32 = 1 << 5;
const RX: usize = 32;
const TX: usize = 16;

struct Packets<const N: usize> {
    queue: Queue<N>,
    data: Buffer,
}

impl<const N: usize> Packets<N> {
    fn new(device: &mut Transport, index: u16, arena: &mut Arena) -> Option<Self> {
        Some(Self {
            queue: device.queue(index, arena)?,
            data: Buffer::try_new(arena, SLOT * N)?,
        })
    }

    fn listen(&mut self, slot: usize) -> Option<()> {
        self.queue
            .offer(slot, &[Segment::write(&self.data, slot * SLOT, SLOT)?])
    }
}

pub struct Virtio {
    pub mac: [u8; 6],
    device: Transport,
    rx: Packets<RX>,
    tx: Packets<TX>,
    next: usize,
}

impl Virtio {
    pub fn bind(
        card: Function,
        regs: Registers,
        arena: &mut Arena,
        native: bool,
    ) -> Option<&'static mut Self> {
        if !card.is_virtio_network() {
            return None;
        }
        let mut device = Transport::start(card, regs, MAC, 0)?;
        let mac = device.configuration(|config| config.bytes::<6>())?;
        if mac == [0; 6] || mac[0] & 1 != 0 || (!native && mac != GUEST) {
            return None;
        }
        let mut rx = Packets::new(&mut device, 0, arena)?;
        let tx = Packets::new(&mut device, 1, arena)?;
        for slot in 0..RX {
            rx.listen(slot)?;
        }
        device.activate()?;
        rx.queue.notify(&device)?;
        arena.try_pin(Self {
            mac,
            device,
            rx,
            tx,
            next: 0,
        })
    }

    pub fn send(&mut self, frame: &[u8]) -> bool {
        if !(60..=FRAME).contains(&frame.len()) || !self.device.online() {
            return false;
        }
        let tx = &mut self.tx;
        for _ in 0..TX {
            match tx.queue.take() {
                Ok(Some(_)) => (),
                Ok(None) => break,
                Err(_) => {
                    self.device.stop();
                    return false;
                }
            }
        }
        let Some(slot) = (0..TX)
            .map(|i| (self.next + i) % TX)
            .find(|&i| tx.queue.free(i))
        else {
            return false;
        };
        let offset = slot * SLOT;
        tx.data.copy_from(offset + HEADER, frame);
        let sent = Segment::read(&tx.data, offset, HEADER + frame.len())
            .and_then(|packet| tx.queue.offer(slot, &[packet]))
            .and_then(|_| tx.queue.notify(&self.device));
        if sent.is_none() {
            self.device.stop();
            return false;
        }
        self.next = (slot + 1) % TX;
        true
    }

    pub fn receive(&mut self, out: &mut [u8; FRAME]) -> Option<usize> {
        let rx = &mut self.rx;
        let (slot, used) = match rx.queue.take() {
            Ok(Some(packet)) if self.device.online() => packet,
            Ok(_) => return None,
            Err(_) => {
                self.device.stop();
                return None;
            }
        };
        let start = slot * SLOT;
        let len = payload(
            used,
            rx.data.byte(start),
            rx.data.byte(start + 1),
            rx.data.word(start + 10),
        )
        .unwrap_or(0);
        if len != 0 {
            rx.data.copy_into(start + HEADER, &mut out[..len]);
        }
        if rx
            .listen(slot)
            .and_then(|_| rx.queue.notify(&self.device))
            .is_none()
        {
            self.device.stop();
            return None;
        }
        Some(len)
    }
}
