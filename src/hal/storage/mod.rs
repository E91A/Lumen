mod ahci;
mod ata;
mod busmaster;
mod ide;
mod nvme;
mod virtio;
use super::{arena::Arena, pci::Bus, usb};
pub use ahci::Hba;
use lumen::{
    fixed::Text,
    storage::{self, Device, Result, CHUNK, SECTOR},
};
pub use nvme::Controller as NvmeRegisters;

#[derive(Default)]
pub struct Controllers {
    pub sata: Option<Hba>,
    pub nvme: Option<NvmeRegisters>,
    pub block: Option<super::virtio::Registers>,
}

fn wait_flush(completed: impl FnMut() -> bool) -> bool {
    wait_io(90, completed)
}

fn wait_io(seconds: u64, mut completed: impl FnMut() -> bool) -> bool {
    use crate::arch::{idle, timer};
    let start = timer::ticks();
    for _ in 0..2048 {
        if completed() {
            return true;
        }
        core::hint::spin_loop();
    }
    while timer::ticks().wrapping_sub(start) < seconds * timer::HZ {
        idle();
        if completed() {
            return true;
        }
    }
    false
}

enum Backend {
    Ide(ide::Ide),
    Sata(ahci::Sata),
    Nvme(nvme::Nvme),
    Virtio(virtio::Disk),
    Usb(usb::Reader),
}

pub struct Drive {
    pub name: &'static str,
    pub model: Text<40>,
    pub serial: Text<20>,
    blocks: u64,
    backend: Backend,
}

impl Device for Drive {
    fn sectors(&self) -> u64 {
        self.blocks
    }

    fn read_only(&self) -> bool {
        match &self.backend {
            Backend::Virtio(d) => d.read_only(),
            Backend::Usb(_) => true,
            _ => false,
        }
    }

    fn read(&mut self, mut lba: u64, data: &mut [u8]) -> Result<()> {
        storage::transfer(self.blocks, lba, data.len())?;
        for piece in data.chunks_mut(CHUNK) {
            match &mut self.backend {
                Backend::Ide(channel) => channel.read(lba, piece)?,
                Backend::Sata(d) => d.read(lba, piece)?,
                Backend::Nvme(d) => d.read(lba, piece)?,
                Backend::Virtio(d) => d.read(lba, piece)?,
                Backend::Usb(d) => d.read(lba, piece)?,
            }
            lba += (piece.len() / SECTOR) as u64;
        }
        Ok(())
    }

    fn write(&mut self, mut lba: u64, data: &[u8]) -> Result<()> {
        storage::transfer(self.blocks, lba, data.len())?;
        for piece in data.chunks(CHUNK) {
            match &mut self.backend {
                Backend::Ide(channel) => channel.write(lba, piece)?,
                Backend::Sata(d) => d.write(lba, piece)?,
                Backend::Nvme(d) => d.write(lba, piece)?,
                Backend::Virtio(d) => d.write(lba, piece)?,
                Backend::Usb(_) => return Err(storage::Error::Unsupported),
            }
            lba += (piece.len() / SECTOR) as u64;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        match &mut self.backend {
            Backend::Ide(channel) => channel.flush(),
            Backend::Sata(d) => d.flush(),
            Backend::Nvme(d) => d.flush(),
            Backend::Virtio(d) => d.flush(),
            Backend::Usb(_) => Err(storage::Error::Unsupported),
        }
    }
}

pub const MAX_DRIVES: usize = 8;
pub type Drives = [Option<Drive>; MAX_DRIVES];

pub fn discover(bus: &Bus, controllers: &mut Controllers, arena: &mut Arena) -> Drives {
    let mut drives: Drives = core::array::from_fn(|_| None);
    for port in 0..2 {
        if bus.ide_ports & (1 << port) == 0 {
            continue;
        }
        for unit in 0..2 {
            if let Some(mut disk) = ide::Ide::detect(port, unit) {
                if let (Some(card), Backend::Ide(channel)) = (bus.ide, &mut disk.backend) {
                    channel.enable(card, port, arena);
                }
                crate::log!("DRIVE bus={} blocks={}", disk.name, disk.blocks);
                drives[(port * 2 + unit) as usize] = Some(disk);
            }
        }
    }
    if let (Some(pci), Some(regs)) = (bus.nvme, controllers.nvme.take()) {
        if let Some(slot) = drives.iter_mut().find(|d| d.is_none()) {
            if let Some(disk) = nvme::Nvme::detect(pci, regs, arena) {
                crate::log!("DRIVE bus={} blocks={}", disk.name, disk.blocks);
                *slot = Some(disk);
            }
        }
    }
    if let (Some(pci), Some(regs)) = (bus.block, controllers.block.take()) {
        if let Some(slot) = drives.iter_mut().find(|d| d.is_none()) {
            if let Some(disk) = virtio::Disk::detect(pci, regs, arena) {
                crate::log!(
                    "DRIVE bus={} blocks={} read_only={}",
                    disk.name,
                    disk.blocks,
                    disk.read_only()
                );
                *slot = Some(disk);
            }
        }
    }
    if let (Some(pci), Some(regs)) = (bus.ahci, controllers.sata.take()) {
        ahci::discover(pci, regs, arena, &mut drives);
    }
    drives
}

pub fn add_removable(drives: &mut Drives, host: &'static usb::Shared) {
    for index in 0..usb::SLOTS {
        let Some(reader) = host.reader(index) else {
            continue;
        };
        let Some(slot) = drives.iter_mut().find(|drive| drive.is_none()) else {
            break;
        };
        *slot = Some(Drive {
            name: "USB",
            model: Text::from_str_lossy("USB storage"),
            serial: Text::new(),
            blocks: reader.blocks,
            backend: Backend::Usb(reader),
        });
    }
}

pub fn lab() -> Option<Drive> {
    if !super::io::emulated() {
        return None;
    }
    let drive = ide::Ide::detect(0, 1)?;
    (drive.blocks == 2048 && drive.serial.as_str() == "LUMEN-PROFILE").then_some(drive)
}
