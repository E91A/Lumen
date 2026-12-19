//! Shared PE32+ kernel image loader and base relocator for UEFI and BIOS bootloaders.

use crate::handoff::{Boot, KernelHeader, ABI_VERSION, KERNEL_MAGIC, PAGE};
use crate::record::MAX_EFI;

const MACHINE_AMD64: u16 = 0x8664;
const PE32_PLUS: u16 = 0x020b;
const RELOC_ABSOLUTE: u16 = 0;
const RELOC_HIGHLOW: u16 = 3;
const RELOC_DIR64: u16 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeInfo {
    pub image_size: usize,
    pub headers_size: usize,
    pub preferred_base: u64,
    pub entry_rva: usize,
    pub section_count: usize,
    pub sections_offset: usize,
    pub reloc_rva: usize,
    pub reloc_size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedKernel {
    pub base: usize,
    pub image_size: usize,
    pub entry: usize,
}

fn u16_le(data: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(off..off + 2)?.try_into().ok()?))
}

fn u32_le(data: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?))
}

fn u64_le(data: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(data.get(off..off + 8)?.try_into().ok()?))
}

impl PeInfo {
    pub fn parse(file: &[u8]) -> Option<Self> {
        if file.len() < 0x100 || file.len() > MAX_EFI || &file[..2] != b"MZ" {
            return None;
        }
        let pe = u32_le(file, 0x3c)? as usize;
        if u32_le(file, pe)? != 0x0000_4550 {
            return None;
        }
        if u16_le(file, pe + 4)? != MACHINE_AMD64 {
            return None;
        }
        let section_count = u16_le(file, pe + 6)? as usize;
        let opt_size = u16_le(file, pe + 20)? as usize;
        if section_count == 0 || section_count > 32 || opt_size < 160 {
            return None;
        }
        let opt = pe + 24;
        if u16_le(file, opt)? != PE32_PLUS {
            return None;
        }
        let entry_rva = u32_le(file, opt + 16)? as usize;
        let preferred_base = u64_le(file, opt + 24)?;
        let section_align = u32_le(file, opt + 32)? as usize;
        let image_size = u32_le(file, opt + 56)? as usize;
        let headers_size = u32_le(file, opt + 60)? as usize;
        if section_align != PAGE
            || !(PAGE * 2..=MAX_EFI).contains(&image_size)
            || !image_size.is_multiple_of(PAGE)
            || headers_size < PAGE.min(opt + opt_size)
            || headers_size > image_size
            || headers_size > file.len()
            || entry_rva >= image_size
        {
            return None;
        }
        let num_dirs = u32_le(file, opt + 108)? as usize;
        let (reloc_rva, reloc_size) = if num_dirs > 5 && opt_size >= 112 + 6 * 8 {
            (
                u32_le(file, opt + 112 + 5 * 8)? as usize,
                u32_le(file, opt + 112 + 5 * 8 + 4)? as usize,
            )
        } else {
            (0, 0)
        };
        let sections_offset = opt + opt_size;
        if sections_offset.checked_add(section_count * 40)? > headers_size {
            return None;
        }
        Some(Self {
            image_size,
            headers_size,
            preferred_base,
            entry_rva,
            section_count,
            sections_offset,
            reloc_rva,
            reloc_size,
        })
    }

    pub fn load_into(
        &self,
        file: &[u8],
        dst: &mut [u8],
        actual_base: usize,
    ) -> Option<LoadedKernel> {
        if dst.len() < self.image_size || !actual_base.is_multiple_of(PAGE) {
            return None;
        }
        if actual_base.checked_add(self.image_size)? > (1usize << 32) {
            return None;
        }
        dst[..self.image_size].fill(0);
        dst[..self.headers_size].copy_from_slice(&file[..self.headers_size]);

        let mut lumen_rva: Option<(usize, usize)> = None;
        for i in 0..self.section_count {
            let at = self.sections_offset + i * 40;
            let name = file.get(at..at + 8)?;
            let vsize = u32_le(file, at + 8)? as usize;
            let vaddr = u32_le(file, at + 12)? as usize;
            let rsize = u32_le(file, at + 16)? as usize;
            let rptr = u32_le(file, at + 20)? as usize;
            if !vaddr.is_multiple_of(PAGE) || vaddr < self.headers_size {
                return None;
            }
            let span = vsize.max(rsize);
            if vaddr.checked_add(span)? > self.image_size {
                return None;
            }
            let copy = rsize.min(vsize);
            if copy > 0 {
                let src = file.get(rptr..rptr.checked_add(copy)?)?;
                dst[vaddr..vaddr + copy].copy_from_slice(src);
            }
            if name == b".lumen\0\0" {
                lumen_rva = Some((vaddr, vsize));
            }
        }

        // Apply base relocations if loaded at a different base address.
        let delta = (actual_base as u64).wrapping_sub(self.preferred_base);
        if delta != 0 {
            if self.reloc_rva == 0 || self.reloc_size < 8 {
                return None;
            }
            let reloc_end = self.reloc_rva.checked_add(self.reloc_size)?;
            if reloc_end > self.image_size {
                return None;
            }
            let mut pos = self.reloc_rva;
            while pos + 8 <= reloc_end {
                let page_rva = u32_le(dst, pos)? as usize;
                let block_size = u32_le(dst, pos + 4)? as usize;
                if block_size < 8 || !block_size.is_multiple_of(2) || pos + block_size > reloc_end {
                    return None;
                }
                let entries = (block_size - 8) / 2;
                for j in 0..entries {
                    let word = u16_le(dst, pos + 8 + j * 2)?;
                    let kind = word >> 12;
                    let offset = (word & 0x0fff) as usize;
                    let target = page_rva.checked_add(offset)?;
                    match kind {
                        RELOC_ABSOLUTE => {}
                        RELOC_DIR64 => {
                            let val = u64_le(dst, target)?;
                            let patched = val.wrapping_add(delta);
                            dst.get_mut(target..target + 8)?
                                .copy_from_slice(&patched.to_le_bytes());
                        }
                        RELOC_HIGHLOW => {
                            let val = u32_le(dst, target)?;
                            let patched = val.wrapping_add(delta as u32);
                            dst.get_mut(target..target + 4)?
                                .copy_from_slice(&patched.to_le_bytes());
                        }
                        _ => return None,
                    }
                }
                pos += block_size;
            }
        }

        // Validate .lumen KernelHeader (already relocated if delta != 0).
        let (hdr_rva, hdr_size) = lumen_rva?;
        if hdr_size < core::mem::size_of::<KernelHeader>()
            || hdr_rva.checked_add(core::mem::size_of::<KernelHeader>())? > self.image_size
        {
            return None;
        }
        let magic = dst.get(hdr_rva..hdr_rva + 8)?;
        let abi = u32_le(dst, hdr_rva + 8)?;
        let boot_size = u32_le(dst, hdr_rva + 12)?;
        let entry = u64_le(dst, hdr_rva + 16)? as usize;
        if magic != KERNEL_MAGIC
            || abi != ABI_VERSION
            || boot_size != core::mem::size_of::<Boot>() as u32
            || entry < actual_base
            || entry >= actual_base + self.image_size
        {
            return None;
        }

        Some(LoadedKernel {
            base: actual_base,
            image_size: self.image_size,
            entry,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    fn build_synthetic_pe(preferred: u64, entry_rva: u32) -> std::vec::Vec<u8> {
        let mut pe = vec![0u8; PAGE * 4];
        pe[0..2].copy_from_slice(b"MZ");
        pe[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        let off = 0x80usize;
        pe[off..off + 4].copy_from_slice(b"PE\0\0");
        pe[off + 4..off + 6].copy_from_slice(&MACHINE_AMD64.to_le_bytes());
        pe[off + 6..off + 8].copy_from_slice(&3u16.to_le_bytes()); // 3 sections
        let opt_size: u16 = 240;
        pe[off + 20..off + 22].copy_from_slice(&opt_size.to_le_bytes());
        let opt = off + 24;
        pe[opt..opt + 2].copy_from_slice(&PE32_PLUS.to_le_bytes());
        pe[opt + 16..opt + 20].copy_from_slice(&entry_rva.to_le_bytes());
        pe[opt + 24..opt + 32].copy_from_slice(&preferred.to_le_bytes());
        pe[opt + 32..opt + 36].copy_from_slice(&(PAGE as u32).to_le_bytes());
        pe[opt + 56..opt + 60].copy_from_slice(&((PAGE * 4) as u32).to_le_bytes());
        pe[opt + 60..opt + 64].copy_from_slice(&(PAGE as u32).to_le_bytes());
        pe[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        // Reloc directory (index 5) at virtual address 3 * PAGE, size 12
        pe[opt + 112 + 5 * 8..opt + 112 + 5 * 8 + 4]
            .copy_from_slice(&((PAGE * 3) as u32).to_le_bytes());
        pe[opt + 112 + 5 * 8 + 4..opt + 112 + 5 * 8 + 8].copy_from_slice(&12u32.to_le_bytes());

        let sec = opt + opt_size as usize;
        let write_sec = |buf: &mut [u8], idx: usize, name: &[u8; 8], va: u32, raw: u32, sz: u32| {
            let s = sec + idx * 40;
            buf[s..s + 8].copy_from_slice(name);
            buf[s + 8..s + 12].copy_from_slice(&sz.to_le_bytes());
            buf[s + 12..s + 16].copy_from_slice(&va.to_le_bytes());
            buf[s + 16..s + 20].copy_from_slice(&sz.to_le_bytes());
            buf[s + 20..s + 24].copy_from_slice(&raw.to_le_bytes());
        };
        write_sec(
            &mut pe,
            0,
            b".text\0\0\0",
            PAGE as u32,
            PAGE as u32,
            PAGE as u32,
        );
        write_sec(
            &mut pe,
            1,
            b".lumen\0\0",
            (PAGE * 2) as u32,
            (PAGE * 2) as u32,
            24,
        );
        write_sec(
            &mut pe,
            2,
            b".reloc\0\0",
            (PAGE * 3) as u32,
            (PAGE * 3) as u32,
            12,
        );

        // .lumen KernelHeader at file offset 2*PAGE
        let hdr = PAGE * 2;
        pe[hdr..hdr + 8].copy_from_slice(&KERNEL_MAGIC);
        pe[hdr + 8..hdr + 12].copy_from_slice(&ABI_VERSION.to_le_bytes());
        pe[hdr + 12..hdr + 16]
            .copy_from_slice(&(core::mem::size_of::<Boot>() as u32).to_le_bytes());
        let entry_va = preferred + u64::from(entry_rva);
        pe[hdr + 16..hdr + 24].copy_from_slice(&entry_va.to_le_bytes());

        // .reloc block at 3*PAGE: relocate offset 16 inside page 2*PAGE (KernelHeader.entry)
        let rel = PAGE * 3;
        pe[rel..rel + 4].copy_from_slice(&((PAGE * 2) as u32).to_le_bytes());
        pe[rel + 4..rel + 8].copy_from_slice(&12u32.to_le_bytes());
        let entry_word: u16 = (RELOC_DIR64 << 12) | 16;
        pe[rel + 8..rel + 10].copy_from_slice(&entry_word.to_le_bytes());
        pe[rel + 10..rel + 12].copy_from_slice(&0u16.to_le_bytes());
        pe
    }

    #[test]
    fn pe_loader_relocates_kernel_header_entry() {
        let pe = build_synthetic_pe(0x1_4000_0000, 0x1040);
        let info = PeInfo::parse(&pe).unwrap();
        let mut dst = vec![0u8; info.image_size];
        let actual_base = 0x0100_0000usize;
        let loaded = info.load_into(&pe, &mut dst, actual_base).unwrap();
        assert_eq!(loaded.base, actual_base);
        assert_eq!(loaded.image_size, PAGE * 4);
        assert_eq!(loaded.entry, actual_base + 0x1040);
    }
}
