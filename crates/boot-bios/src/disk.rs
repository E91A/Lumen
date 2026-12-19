use crate::bios::{call, BiosRegs, BOUNCE_ADDR, BOUNCE_SEG};
use lumen_boot_common::{disk::BlockRead, SECTOR};

#[cfg(test)]
mod tests;

const PACKET_ADDR: usize = 0x0500;
const CD_SECTORS: usize = 2048 / SECTOR;
const MAX_BLOCKS: usize = 127;

#[repr(C)]
struct DiskAddressPacket {
    size: u16,
    blocks: u16,
    offset: u16,
    segment: u16,
    lba: u64,
}

const _: () = assert!(size_of::<DiskAddressPacket>() == 16);
const _: () = assert!(BOUNCE_ADDR.is_multiple_of(65536));

#[derive(Clone, Copy)]
pub struct BiosDisk {
    pub drive: u8,
    pub optical_base: Option<u32>,
    max_blocks: usize,
}

impl BiosDisk {
    pub fn new(drive: u8, optical_base: Option<u32>) -> Self {
        Self {
            drive,
            optical_base,
            max_blocks: if optical_base.is_some() {
                MAX_BLOCKS / CD_SECTORS
            } else {
                MAX_BLOCKS
            },
        }
    }

    pub fn supports_edd(&self) -> bool {
        let mut regs = BiosRegs {
            eax: 0x4100,
            ebx: 0x55aa,
            edx: u32::from(self.drive),
            ..Default::default()
        };
        unsafe { call(0x13, &mut regs) };
        !regs.carry() && regs.ebx & 0xffff == 0xaa55 && regs.ecx & 1 != 0
    }

    unsafe fn read_blocks(drive: u8, lba: u64, blocks: u16, skip: usize, out: &mut [u8]) -> bool {
        let packet = PACKET_ADDR as *mut DiskAddressPacket;
        packet.write(DiskAddressPacket {
            size: 16,
            blocks,
            offset: 0,
            segment: BOUNCE_SEG,
            lba,
        });
        let mut regs = BiosRegs {
            eax: 0x4200,
            edx: u32::from(drive),
            esi: PACKET_ADDR as u32,
            ..Default::default()
        };
        call(0x13, &mut regs);
        if regs.carry() || (*packet).blocks != blocks {
            return false;
        }
        core::ptr::copy_nonoverlapping(
            (BOUNCE_ADDR + skip) as *const u8,
            out.as_mut_ptr(),
            out.len(),
        );
        true
    }

    fn transfer(
        &mut self,
        lba: u64,
        mut out: &mut [u8],
        mut read: impl FnMut(u64, u16, usize, &mut [u8]) -> bool,
    ) -> bool {
        let sectors = out.len() / SECTOR;
        if out.is_empty()
            || !out.len().is_multiple_of(SECTOR)
            || lba.checked_add(sectors as u64).is_none()
        {
            return false;
        }
        let (mut block, block_bytes, mut skip) = match self.optical_base {
            Some(base) => (
                u64::from(base) + lba / CD_SECTORS as u64,
                CD_SECTORS * SECTOR,
                lba as usize % CD_SECTORS * SECTOR,
            ),
            None => (lba, SECTOR, 0),
        };

        while !out.is_empty() {
            let blocks = (skip + out.len())
                .div_ceil(block_bytes)
                .min(self.max_blocks);
            let bytes = (blocks * block_bytes - skip).min(out.len());
            if !read(block, blocks as u16, skip, &mut out[..bytes]) {
                if blocks == 1 {
                    return false;
                }
                self.max_blocks = blocks / 2;
                continue;
            }
            out = &mut out[bytes..];
            block += blocks as u64;
            skip = 0;
        }
        true
    }
}

impl BlockRead for BiosDisk {
    fn read_sectors(&mut self, lba: u64, out: &mut [u8]) -> bool {
        let drive = self.drive;
        self.transfer(lba, out, |block, count, skip, dst| unsafe {
            Self::read_blocks(drive, block, count, skip, dst)
        })
    }
}
