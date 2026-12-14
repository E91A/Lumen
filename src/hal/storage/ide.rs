use super::{ata, busmaster::Master, Backend, Drive};
use crate::hal::io::{read, write};
use crate::hal::{arena::Arena, pci::Function};
use core::arch::asm;
use lumen::storage::{Error, Result, SECTOR};

const BSY: u8 = 0x80;
const DRQ: u8 = 8;

pub(super) struct Ide {
    base: u16,
    select: u8,
    extended: bool,
    dma: Option<Master>,
    dma_supported: bool,
}

impl Ide {
    pub(super) fn detect(port: u8, unit: u8) -> Option<Drive> {
        let mut controller = Self {
            base: if port == 0 { 0x1f0 } else { 0x170 },
            select: 0xe0 | (unit << 4),
            extended: false,
            dma: None,
            dma_supported: false,
        };
        let base = controller.base;
        write(base + 6, controller.select & !0x40);
        controller.delay();
        for p in base + 2..=base + 5 {
            write(p, 0);
        }
        write(base + 7, 0xec);
        controller.delay();
        if !controller.wait(true) || read(base + 4) != 0 || read(base + 5) != 0 {
            return None;
        }
        let mut page = [0u8; SECTOR];
        controller.input(&mut page);
        if !controller.wait(false) {
            return None;
        }
        let identity = ata::identify(&page)?;
        controller.extended = identity.lba48;
        controller.dma_supported = page[99] & 1 != 0;
        let name = match (port, unit) {
            (0, 0) => "IDE 0",
            (0, 1) => "IDE 1",
            (1, 0) => "IDE 2",
            _ => "IDE 3",
        };
        Some(Drive {
            model: identity.model,
            serial: identity.serial,
            blocks: identity.blocks,
            name,
            backend: Backend::Ide(controller),
        })
    }

    pub(super) fn enable(&mut self, pci: Function, port: u8, arena: &mut Arena) {
        if self.dma_supported && self.extended {
            self.dma = Master::bind(pci, port, arena);
            if self.dma.is_some() {
                write(self.base + 0x206, 0);
                self.delay();
                crate::log!("IDE bus master enabled port={}", port);
            }
        }
    }

    fn delay(&self) {
        for _ in 0..4 {
            read(self.base + 0x206);
        }
    }

    fn wait(&self, data: bool) -> bool {
        for _ in 0..500_000 {
            let status = read(self.base + 7);
            if status == 0 || status == 0xff {
                return false;
            }
            if status & BSY == 0 {
                if status & 0x21 != 0 {
                    return false;
                }
                if (status & DRQ != 0) == data {
                    return true;
                }
            }
            core::hint::spin_loop();
        }
        false
    }

    fn select(&self, head: u8) {
        write(self.base + 6, self.select | head);
        self.delay();
    }

    fn issue(&self, lba: u64, sectors: usize, send: bool) -> bool {
        if !(1..=128).contains(&sectors) {
            return false;
        }
        self.select(if self.extended {
            0
        } else {
            (lba >> 24) as u8 & 15
        });
        if !self.wait(false) {
            return false;
        }
        if self.extended {
            write(self.base + 2, 0);
            for offset in 0..3 {
                write(self.base + 3 + offset, (lba >> (24 + offset * 8)) as u8);
            }
        }
        write(self.base + 2, sectors as u8);
        for offset in 0..3 {
            write(self.base + 3 + offset, (lba >> (offset * 8)) as u8);
        }
        let op = if self.dma.is_some() {
            if send {
                0x35
            } else {
                0x25
            }
        } else {
            match (self.extended, send) {
                (true, true) => 0x34,
                (true, false) => 0x24,
                (false, true) => 0x30,
                (false, false) => 0x20,
            }
        };
        write(self.base + 7, op);
        self.delay();
        true
    }

    fn input(&self, sector: &mut [u8]) {
        assert_eq!(sector.len(), SECTOR);

        unsafe {
            asm!("cld","rep insw",in("dx") self.base,inout("rdi")sector.as_mut_ptr()=>_,
            inout("rcx") SECTOR/2=>_,options(nostack));
        }
        self.delay();
    }

    pub(super) fn read(&mut self, lba: u64, data: &mut [u8]) -> Result<()> {
        if self
            .dma
            .as_mut()
            .is_some_and(|m| !m.prepare(data.len(), None))
        {
            return Err(Error::Read);
        }
        if !self.issue(lba, data.len() / SECTOR, false) {
            crate::log!("IDE read command rejected status={:x}", read(self.base + 7));
            return Err(Error::Read);
        }
        if let Some(m) = self.dma.as_mut() {
            return (m.transfer(Some(data)) && self.wait(false))
                .then_some(())
                .ok_or(Error::Read);
        }
        for sector in data.chunks_exact_mut(SECTOR) {
            if !self.wait(true) {
                return Err(Error::Read);
            }
            self.input(sector);
        }
        self.wait(false).then_some(()).ok_or(Error::Read)
    }

    pub(super) fn write(&mut self, lba: u64, data: &[u8]) -> Result<()> {
        if self
            .dma
            .as_mut()
            .is_some_and(|m| !m.prepare(data.len(), Some(data)))
        {
            return Err(Error::Write);
        }
        if !self.issue(lba, data.len() / SECTOR, true) {
            return Err(Error::Write);
        }
        if let Some(m) = self.dma.as_mut() {
            return (m.transfer(None) && self.wait(false))
                .then_some(())
                .ok_or(Error::Write);
        }
        for sector in data.chunks_exact(SECTOR) {
            if !self.wait(true) {
                return Err(Error::Write);
            }

            unsafe {
                asm!("cld","rep outsw",in("dx") self.base,inout("rsi")sector.as_ptr()=>_,
                inout("rcx") SECTOR/2=>_,options(nostack));
            }
            self.delay();
        }
        self.wait(false).then_some(()).ok_or(Error::Write)
    }

    pub(super) fn flush(&self) -> Result<()> {
        self.select(0);
        if !self.wait(false) {
            crate::log!("IDE flush precondition status={:x}", read(self.base + 7));
            return Err(Error::Flush);
        }
        write(self.base + 7, if self.extended { 0xea } else { 0xe7 });
        self.delay();
        let mut status = BSY;
        let done = super::wait_flush(|| {
            status = read(self.base + 7);
            status == 0xff || status & BSY == 0 && (status & 0x21 != 0 || status & DRQ == 0)
        });
        if !done || status == 0 || status & (0x21 | DRQ | BSY) != 0 {
            crate::log!(
                "IDE flush failed done={} status={:x} error={:x}",
                done,
                status,
                read(self.base + 1)
            );
            return Err(Error::Flush);
        }
        Ok(())
    }
}
