use super::Registers;
use crate::{
    arch::timer,
    hal::{
        arena::Arena,
        dma::Buffer,
        pci::Function,
        virtio::{self, Segment, Transport},
    },
    log,
};

const RESPONSE: usize = 512;
const REPLY_BYTES: usize = 512;

pub(super) struct Queue {
    dev: Transport,
    ring: virtio::Queue<8>,
    data: Buffer,
}

impl Queue {
    pub fn start(card: Function, regs: Registers, arena: &mut Arena) -> Option<Self> {
        let mut dev = Transport::start(card, regs, 0, 0)?;
        let ring = dev.queue(0, arena)?;
        let data = Buffer::try_new(arena, RESPONSE + REPLY_BYTES)?;
        dev.activate()?;
        Some(Self { dev, ring, data })
    }

    pub fn stop(&mut self) {
        self.dev.stop();
    }

    pub fn execute(&mut self, opcode: u32, fields: &[u32]) -> bool {
        if !self.dev.online() || fields.len() > 8 {
            return false;
        }
        if self.command(opcode, fields).is_some() {
            true
        } else {
            self.stop();
            false
        }
    }

    fn command(&mut self, opcode: u32, fields: &[u32]) -> Option<()> {
        self.data.set(0, opcode);
        for (i, &word) in fields.iter().enumerate() {
            self.data.set(24 + i * 4, word);
        }
        self.data.set(RESPONSE, 0);
        let length = 24 + core::mem::size_of_val(fields);
        self.ring.offer(
            0,
            &[
                Segment::read(&self.data, 0, length)?,
                Segment::write(&self.data, RESPONSE, REPLY_BYTES)?,
            ],
        )?;
        self.ring.notify(&self.dev)?;
        let deadline = timer::ticks() + timer::HZ / 2;
        for _ in 0..2_000_000 {
            if let Some((id, len)) = self.ring.take().ok()? {
                let response = self.data.dword(RESPONSE);
                if id == 0 && (24..=REPLY_BYTES).contains(&len) && response == 0x1100 {
                    return Some(());
                }
                log!(
                    "GPU response error command={:#x} reply={:#x} bytes={}",
                    opcode,
                    response,
                    len
                );
                return None;
            }
            if timer::ticks() >= deadline {
                break;
            }
            core::hint::spin_loop();
        }
        log!("GPU timeout command={:#x}", opcode);
        None
    }
}
