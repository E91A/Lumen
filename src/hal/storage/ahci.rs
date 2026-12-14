use super::{ata, Backend, Drive, Drives};
use crate::hal::{arena::Arena, dma::Buffer, mmio::Registers, pci::Function};
use core::sync::atomic::{fence, Ordering};
use lumen::storage::{Error, Result, CHUNK, SECTOR};

pub type Hba = Registers<4096>;
type Port = Registers<128>;
const NAMES: [&str; 8] = [
    "SATA 0", "SATA 1", "SATA 2", "SATA 3", "SATA 4", "SATA 5", "SATA 6", "SATA 7",
];
const IS: usize = 0x10;
const CMD: usize = 0x18;
const TFD: usize = 0x20;
const SIG: usize = 0x24;
const SSTS: usize = 0x28;
const SERR: usize = 0x30;
const SACT: usize = 0x34;
const CI: usize = 0x38;
const START: u32 = 1;
const RECEIVE: u32 = 1 << 4;
const FIS_BUSY: u32 = 1 << 14;
const RUNNING: u32 = 1 << 15;
const TASK_ERROR: u32 = 1 << 30;
const BUSY: u32 = 0x88;

fn clear<const N: usize>(regs: &Registers<N>, reg: usize, bits: u32) -> bool {
    let start = crate::arch::timer::ticks();
    for i in 0..4_000_000 {
        if regs.read32(reg) & bits == 0 {
            return true;
        }
        if i % 1024 == 0 && crate::arch::timer::ticks().wrapping_sub(start) > 300 {
            return false;
        }
        core::hint::spin_loop();
    }
    false
}

pub(super) fn discover(pci: Function, hba: Hba, arena: &mut Arena, disks: &mut Drives) {
    pci.enable_memory_dma();
    let version = hba.read32(0x10);
    if version >> 16 != 1 {
        return;
    }
    if version >= 0x0001_0200 && hba.read32(0x24) & 1 != 0 {
        hba.write32(0x28, (hba.read32(0x28) & 5) | 2);
        if !clear(&hba, 0x28, 0x11) {
            return;
        }
    }
    let mask = hba.read32(0x0c);
    hba.write32(4, (hba.read32(4) | 1 << 31) & !2);
    if hba.read32(4) & (1 << 31) == 0 {
        return;
    }
    for (n, port) in hba.windows::<128, 8>(0x100).into_iter().enumerate() {
        if mask & (1 << n) == 0 || port.read32(SSTS) & 0x0f0f != 0x0103 {
            continue;
        }
        let Some(slot) = disks.iter_mut().find(|d| d.is_none()) else {
            break;
        };
        let Some(disk) = Sata::detect(port, NAMES[n], arena) else {
            continue;
        };
        crate::log!("DRIVE bus={} blocks={}", disk.name, disk.blocks);
        *slot = Some(disk);
    }
}

pub(super) struct Sata {
    port: Port,
    commands: Buffer,
    table: Buffer,
    payload: Buffer,
    usable: bool,
}

impl Sata {
    fn detect(port: Port, name: &'static str, arena: &mut Arena) -> Option<Drive> {
        if port.read32(CI) != 0 || port.read32(SACT) != 0 {
            return None;
        }
        port.write32(CMD, port.read32(CMD) & !START);
        if !clear(&port, CMD, RUNNING) {
            return None;
        }
        port.write32(CMD, port.read32(CMD) & !RECEIVE);
        if !clear(&port, CMD, FIS_BUSY) {
            return None;
        }
        let commands = Buffer::new(arena, 1024);
        let receive = Buffer::new(arena, 256);
        let table = Buffer::new(arena, 256);
        let payload = Buffer::new(arena, CHUNK);
        port.write32(0x14, 0);
        port.write32(0, commands.address());
        port.write32(4, 0);

        port.write32(8, receive.address());
        port.write32(12, 0);
        port.write32(SERR, u32::MAX);
        port.write32(IS, u32::MAX);
        port.write32(CMD, port.read32(CMD) | RECEIVE);
        if !clear(&port, TFD, BUSY) || !matches!(port.read32(SIG), 0x0000_0101 | 0xffff_ffff) {
            return None;
        }
        port.write32(CMD, port.read32(CMD) | START);
        let mut disk = Self {
            port,
            commands,
            table,
            payload,
            usable: true,
        };
        if !disk.issue(0xec, 0, SECTOR, false) {
            return None;
        }
        let mut info = [0; SECTOR];
        disk.payload.copy_into(0, &mut info);
        let identity = ata::identify(&info)?;
        if !identity.lba48 {
            return None;
        }
        Some(Drive {
            name,
            model: identity.model,
            serial: identity.serial,
            blocks: identity.blocks,
            backend: Backend::Sata(disk),
        })
    }

    fn issue(&mut self, opcode: u8, lba: u64, len: usize, send: bool) -> bool {
        if !self.usable
            || len > CHUNK
            || !len.is_multiple_of(SECTOR)
            || self.port.read32(SSTS) & 15 != 3
            || self.port.read32(CI) != 0
            || self.port.read32(SACT) != 0
            || !clear(&self.port, TFD, BUSY)
        {
            return false;
        }
        self.usable = false;
        self.commands
            .set(0, 5 | (u32::from(send) << 6) | (u32::from(len != 0) << 16));
        self.commands.set(4, 0);
        self.commands.set(8, self.table.address());
        let mut fis = [0; 20];
        fis[0] = 0x27;
        fis[1] = 0x80;
        fis[2] = opcode;
        if matches!(opcode, 0x25 | 0x35) {
            let address = lba.to_le_bytes();
            fis[4..7].copy_from_slice(&address[..3]);
            fis[7] = 0x40;
            fis[8..11].copy_from_slice(&address[3..6]);
            fis[12..14].copy_from_slice(&((len / SECTOR) as u16).to_le_bytes());
        }
        self.table.copy_from(0, &fis);
        if len > 0 {
            self.table.set(128, self.payload.address());
            self.table.set(140, len as u32 - 1);
        }
        self.port.write32(IS, u32::MAX);
        fence(Ordering::Release);
        self.port.write32(CI, 1);
        let complete = if opcode == 0xea {
            super::wait_flush(|| {
                self.port.read32(CI) & 1 == 0 || self.port.read32(IS) & TASK_ERROR != 0
            })
        } else {
            clear(&self.port, CI, 1)
        };
        if !complete || self.port.read32(CI) & 1 != 0 {
            return false;
        }
        fence(Ordering::Acquire);
        if self.port.read32(IS) & (TASK_ERROR | 0x3f00_0000) != 0
            || self.port.read32(TFD) & 0x21 != 0
            || self.commands.dword(4) as usize != len
        {
            return false;
        }
        self.usable = true;
        true
    }

    pub(super) fn read(&mut self, lba: u64, data: &mut [u8]) -> Result<()> {
        if !self.issue(0x25, lba, data.len(), false) {
            return Err(Error::Read);
        }
        self.payload.copy_into(0, data);
        Ok(())
    }

    pub(super) fn write(&mut self, lba: u64, data: &[u8]) -> Result<()> {
        if !self.usable {
            return Err(Error::Write);
        }
        self.payload.copy_from(0, data);
        self.issue(0x35, lba, data.len(), true)
            .then_some(())
            .ok_or(Error::Write)
    }

    pub(super) fn flush(&mut self) -> Result<()> {
        self.issue(0xea, 0, 0, false)
            .then_some(())
            .ok_or(Error::Flush)
    }
}
