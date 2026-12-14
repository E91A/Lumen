use super::{
    controller::Controller,
    enumerate::{Device, Pipe},
    rings, Arena, Buffer, Host, Shared,
};
use lumen::{
    devices::usb::storage::{self, Command, LIMIT},
    storage::{transfer, Error, Result, SECTOR},
};

pub(super) struct Transport {
    device: Device,
    header: Buffer,
    data: Buffer,
    tag: u32,
    blocks: u64,
    failed: bool,
}

fn bulk(
    bus: &mut Controller,
    slot: u8,
    pipe: &mut Pipe,
    buffer: &Buffer,
    count: usize,
) -> Option<usize> {
    let dci = pipe.endpoint.dci();
    let flags = (1 << 10) | rings::COMPLETE | if dci & 1 != 0 { 1 << 2 } else { 0 };
    let pointer = pipe
        .ring
        .enqueue(buffer.address().into(), count as u32, flags);
    let response = bus.transfer(slot, dci, pointer)?;
    response.transferred(count)
}

impl Transport {
    pub fn probe(bus: &mut Controller, device: Device, arena: &mut Arena) -> Option<Self> {
        let mut disk = Self {
            device,
            header: Buffer::new(arena, 64),
            data: Buffer::new(arena, LIMIT),
            tag: 0,
            blocks: 0,
            failed: false,
        };
        let mut inquiry = [0; 36];
        if !disk.execute(bus, Command::Inquiry, &mut inquiry)? || inquiry[0] & 31 != 0 {
            return None;
        }
        for _ in 0..3 {
            if disk.execute(bus, Command::Ready, &mut [])? {
                let mut capacity = [0; 8];
                if disk.execute(bus, Command::Capacity, &mut capacity)? {
                    disk.blocks = storage::capacity(&capacity)?;
                    crate::log!(
                        "USB storage ready slot={} sectors={}",
                        disk.device.slot,
                        disk.blocks
                    );
                    return Some(disk);
                }
            }

            if !disk.execute(bus, Command::Sense, &mut [0; 18])? {
                return None;
            }
        }
        None
    }

    fn execute(
        &mut self,
        bus: &mut Controller,
        command: Command,
        output: &mut [u8],
    ) -> Option<bool> {
        if self.failed || command.bytes()? != output.len() {
            return None;
        }
        self.failed = true;
        self.tag = self.tag.wrapping_add(1).max(1);
        let cbw = command.wrapper(self.tag)?;
        self.header.copy_from(0, &cbw);
        let slot = self.device.slot;
        let tx = self.device.output.as_mut()?;
        if bulk(bus, slot, tx, &self.header, cbw.len())? != cbw.len() {
            return None;
        }
        let rx = &mut self.device.input;
        let used = if output.is_empty() {
            0
        } else {
            bulk(bus, slot, rx, &self.data, output.len())?
        };
        let mut response = [0; 13];
        if bulk(bus, slot, rx, &self.header, response.len())? != response.len() {
            return None;
        }
        self.header.copy_into(0, &mut response);
        let valid = storage::status(self.tag, output.len(), used, &response)?;
        if valid {
            self.data.copy_into(0, output);
        }
        self.failed = false;
        Some(valid)
    }

    fn read(&mut self, bus: &mut Controller, mut lba: u64, output: &mut [u8]) -> Result<()> {
        transfer(self.blocks, lba, output.len())?;
        for chunk in output.chunks_mut(LIMIT) {
            let count = (chunk.len() / SECTOR) as u16;
            let command = Command::Read {
                lba: u32::try_from(lba).map_err(|_| Error::Size)?,
                count,
            };
            if self.execute(bus, command, chunk) != Some(true) {
                return Err(Error::Read);
            }
            lba += u64::from(count);
        }
        Ok(())
    }
}

pub struct Reader {
    host: &'static Shared,
    index: usize,
    pub blocks: u64,
}

impl Shared {
    pub fn reader(&'static self, index: usize) -> Option<Reader> {
        let host = self.0.try_borrow().ok()?;
        let disk = host.storage.get(index)?.as_ref()?;
        Some(Reader {
            host: self,
            index,
            blocks: disk.blocks,
        })
    }
}

impl Reader {
    pub fn read(&mut self, lba: u64, output: &mut [u8]) -> Result<()> {
        let mut host = self.host.0.try_borrow_mut().map_err(|_| Error::Read)?;
        let Host { bus, storage, .. } = &mut *host;
        let disk = storage
            .get_mut(self.index)
            .and_then(Option::as_mut)
            .ok_or(Error::Read)?;
        disk.read(bus, lba, output)
    }
}
