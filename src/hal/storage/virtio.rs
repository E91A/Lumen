use super::{Backend, Drive};
use crate::hal::{
    arena::Arena,
    dma::Buffer,
    pci::Function,
    virtio::{Queue, Registers, Segment, Transport},
};
use lumen::{
    devices::virtio::block::{Geometry, Operation, HEADER, OPTIONS},
    fixed::Text,
    storage::{Error, Result, SECTOR},
};

const STATUS: usize = HEADER;
const DATA: usize = SECTOR;

pub(super) struct Disk {
    device: Transport,
    queue: Queue<4>,
    buffer: Buffer,
    geometry: Geometry,
}

impl Disk {
    pub(super) fn detect(card: Function, registers: Registers, arena: &mut Arena) -> Option<Drive> {
        if !card.is_virtio_disk() {
            return None;
        }
        let mut device = Transport::start(card, registers, 0, OPTIONS)?;
        let geometry = device.configuration(|config| {
            Geometry::read(|flag| device.has(flag), |offset| config.dword(offset))
        })?;
        let queue = device.queue(0, arena)?;
        let buffer = Buffer::try_new(arena, DATA + geometry.limit)?;
        device.activate()?;
        Some(Drive {
            name: "VirtIO",
            model: Text::from_str_lossy("VirtIO block device"),
            serial: Text::new(),
            blocks: geometry.sectors,
            backend: Backend::Virtio(Self {
                device,
                queue,
                buffer,
                geometry,
            }),
        })
    }

    pub(super) fn read_only(&self) -> bool {
        self.geometry.read_only
    }

    fn submit(
        &mut self,
        op: Operation,
        sector: u64,
        size: usize,
        source: Option<&[u8]>,
    ) -> Option<()> {
        let request = self.geometry.request(op, sector, size)?;
        if !self.device.online() || !self.queue.free(0) {
            return None;
        }
        self.buffer.copy_from(0, &request.header);
        self.buffer.set(STATUS, u32::MAX);
        let header = Segment::read(&self.buffer, 0, HEADER)?;
        let status = Segment::write(&self.buffer, STATUS, 1)?;
        match op {
            Operation::Flush => self.queue.offer(0, &[header, status])?,
            Operation::Read => {
                let data = Segment::write(&self.buffer, DATA, size)?;
                self.queue.offer(0, &[header, data, status])?;
            }
            Operation::Write => {
                let data = Segment::read(&self.buffer, DATA, size)?;
                self.buffer
                    .copy_from(DATA, source.filter(|s| s.len() == size)?);
                self.queue.offer(0, &[header, data, status])?;
            }
        }
        self.queue.notify(&self.device)?;
        let mut completion = None;
        let done = || match self.queue.take() {
            Ok(None) => false,
            Ok(Some(result)) => {
                completion = Some(result);
                true
            }
            Err(_) => true,
        };
        if op == Operation::Flush {
            super::wait_flush(done);
        } else {
            super::wait_io(5, done);
        }
        let (head, count) = completion?;
        (self.device.online() && request.accepted(head, count, self.buffer.byte(STATUS)))
            .then_some(())
    }

    fn issue(
        &mut self,
        op: Operation,
        sector: u64,
        size: usize,
        source: Option<&[u8]>,
    ) -> Result<()> {
        if self.read_only() && op != Operation::Read {
            return Err(Error::Unsupported);
        }
        if self.submit(op, sector, size, source).is_some() {
            return Ok(());
        }
        self.device.stop();
        Err(match op {
            Operation::Read => Error::Read,
            Operation::Write => Error::Write,
            Operation::Flush => Error::Flush,
        })
    }

    pub(super) fn read(&mut self, mut lba: u64, data: &mut [u8]) -> Result<()> {
        for piece in data.chunks_mut(self.geometry.limit) {
            self.issue(Operation::Read, lba, piece.len(), None)?;
            self.buffer.copy_into(DATA, piece);
            lba += (piece.len() / SECTOR) as u64;
        }
        Ok(())
    }

    pub(super) fn write(&mut self, mut lba: u64, data: &[u8]) -> Result<()> {
        for piece in data.chunks(self.geometry.limit) {
            self.issue(Operation::Write, lba, piece.len(), Some(piece))?;
            lba += (piece.len() / SECTOR) as u64;
        }
        Ok(())
    }

    pub(super) fn flush(&mut self) -> Result<()> {
        self.issue(Operation::Flush, 0, 0, None)
    }
}
