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
use lumen::devices::virtio::gpu::{completed, FENCE};

const RESPONSE: usize = 512;
const REPLY_BYTES: usize = 512;

pub(super) struct Queue {
    dev: Transport,
    ring: virtio::Queue<8>,
    data: Buffer,
    fence: u64,
}

impl Queue {
    pub fn start(card: Function, regs: Registers, arena: &mut Arena) -> Option<Self> {
        let mut dev = Transport::start(card, regs, 0, 0)?;
        let ring = dev.queue(0, arena)?;
        let data = Buffer::try_new(arena, RESPONSE + REPLY_BYTES)?;
        dev.activate()?;
        Some(Self {
            dev,
            ring,
            data,
            fence: 0,
        })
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
        self.fence = self.fence.checked_add(1)?;
        self.data.set(0, opcode);
        self.data.set(4, FENCE);
        self.data.set(8, self.fence as u32);
        self.data.set(12, (self.fence >> 32) as u32);
        for (i, &word) in fields.iter().enumerate() {
            self.data.set(24 + i * 4, word);
        }
        for at in (0..24).step_by(4) {
            self.data.set(RESPONSE + at, 0);
        }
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
                let response = core::array::from_fn(|i| self.data.dword(RESPONSE + 4 * i));
                if id == 0 && (24..=REPLY_BYTES).contains(&len) && completed(self.fence, response) {
                    return Some(());
                }
                log!(
                    "GPU response error command={:#x} reply={:#x} bytes={}",
                    opcode,
                    response[0],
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
