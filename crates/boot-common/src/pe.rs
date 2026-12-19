use core::mem::{size_of, MaybeUninit};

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
    pub fn image_size_from_header(file: &[u8]) -> Option<usize> {
        Self::header(file).map(|info| info.image_size)
    }

    pub fn parse(file: &[u8]) -> Option<Self> {
        let header = Self::header(file)?;
        (header.headers_size <= file.len()).then_some(header)
    }

    fn header(file: &[u8]) -> Option<Self> {
        if file.len() > MAX_EFI || !file.starts_with(b"MZ") {
            return None;
        }
        let pe = u32_le(file, 0x3c)? as usize;
        if pe < 64 || u32_le(file, pe)? != 0x0000_4550 || u16_le(file, pe + 4)? != MACHINE_AMD64 {
            return None;
        }
        let section_count = u16_le(file, pe + 6)? as usize;
        let opt_size = u16_le(file, pe + 20)? as usize;
        let opt = pe + 24;
        if !(1..=32).contains(&section_count) || opt_size < 160 || u16_le(file, opt)? != PE32_PLUS {
            return None;
        }
        let entry_rva = u32_le(file, opt + 16)? as usize;
        let preferred_base = u64_le(file, opt + 24)?;
        let image_size = u32_le(file, opt + 56)? as usize;
        let headers_size = u32_le(file, opt + 60)? as usize;
        if u32_le(file, opt + 32)? as usize != PAGE
            || !(PAGE * 2..=MAX_EFI).contains(&image_size)
            || !image_size.is_multiple_of(PAGE)
            || headers_size > image_size
            || entry_rva >= image_size
        {
            return None;
        }
        let num_dirs = u32_le(file, opt + 108)? as usize;
        let (reloc_rva, reloc_size) = if num_dirs > 5 {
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
        let buffer = unsafe {
            core::slice::from_raw_parts_mut(dst.as_mut_ptr().cast::<MaybeUninit<u8>>(), dst.len())
        };
        self.load_into_uninit(file, buffer, actual_base)
    }

    pub fn load_into_uninit(
        &self,
        file: &[u8],
        dst: &mut [MaybeUninit<u8>],
        actual_base: usize,
    ) -> Option<LoadedKernel> {
        if !actual_base.is_multiple_of(PAGE)
            || actual_base.checked_add(self.image_size)? > (1usize << 32)
            || self.image_size > MAX_EFI
            || self.section_count > 32
        {
            return None;
        }
        let image = dst.get_mut(..self.image_size)?;
        let table = file
            .get(self.sections_offset..)?
            .get(..self.section_count * 40)?;
        let headers = file.get(..self.headers_size)?;
        image.get_mut(..headers.len())?.write_copy_of_slice(headers);
        let mut copied = headers.len();
        let mut end = copied;
        let mut kernel_header = None;
        for section in table.as_chunks::<40>().0 {
            let size = u32_le(section, 8)? as usize;
            let start = u32_le(section, 12)? as usize;
            let raw = u32_le(section, 16)? as usize;
            let offset = u32_le(section, 20)? as usize;
            if start < end || !start.is_multiple_of(PAGE) {
                return None;
            }
            end = start.checked_add(size.max(raw))?;
            if end > image.len() {
                return None;
            }
            let count = size.min(raw);
            if &section[..8] == b".lumen\0\0"
                && (count < size_of::<KernelHeader>() || kernel_header.replace(start).is_some())
            {
                return None;
            }
            if count != 0 {
                let src = file.get(offset..)?.get(..count)?;
                image[copied..start].fill(MaybeUninit::new(0));
                copied = start + count;
                image[start..copied].write_copy_of_slice(src);
            }
        }
        image[copied..].fill(MaybeUninit::new(0));
        let image = unsafe { image.assume_init_mut() };
        let delta = (actual_base as u64).wrapping_sub(self.preferred_base);
        if delta != 0 {
            self.relocate(image, delta)?;
        }
        let header = image.get(kernel_header?..)?;
        let entry = u64_le(header, 16)? as usize;
        let entry_rva = entry.checked_sub(actual_base)?;
        let mut executable = false;
        for section in table.as_chunks::<40>().0 {
            let start = u32_le(section, 12)? as usize;
            if start > entry_rva {
                break;
            }
            if u32_le(section, 36)? & 0x2000_0000 != 0 {
                let initialized = u32_le(section, 8)?.min(u32_le(section, 16)?) as usize;
                if entry_rva - start < initialized {
                    executable = true;
                    break;
                }
            }
        }
        if !header.starts_with(&KERNEL_MAGIC)
            || u32_le(header, 8)? != ABI_VERSION
            || u32_le(header, 12)? != size_of::<Boot>() as u32
            || !executable
        {
            return None;
        }
        Some(LoadedKernel {
            base: actual_base,
            image_size: self.image_size,
            entry,
        })
    }

    fn relocate(&self, image: &mut [u8], delta: u64) -> Option<()> {
        let end = self.reloc_rva.checked_add(self.reloc_size)?;
        if self.reloc_rva < self.headers_size || self.reloc_size < 8 || end > image.len() {
            return None;
        }
        let mut pos = self.reloc_rva;
        while pos < end {
            let page = u32_le(image, pos)? as usize;
            let size = u32_le(image, pos + 4)? as usize;
            if !page.is_multiple_of(PAGE) || size < 8 || !size.is_multiple_of(2) || size > end - pos
            {
                return None;
            }
            let next = pos + size;
            pos += 8;
            while pos < next {
                let word = u16_le(image, pos)?;
                pos += 2;
                let target = page + (word & 0x0fff) as usize;
                match word >> 12 {
                    RELOC_ABSOLUTE => continue,
                    RELOC_DIR64 => {
                        let bytes: &mut [u8; 8] =
                            image.get_mut(target..target + 8)?.try_into().ok()?;
                        *bytes = u64::from_le_bytes(*bytes).wrapping_add(delta).to_le_bytes();
                    }
                    RELOC_HIGHLOW => {
                        let bytes: &mut [u8; 4] =
                            image.get_mut(target..target + 4)?.try_into().ok()?;
                        *bytes = u32::from_le_bytes(*bytes)
                            .wrapping_add(delta as u32)
                            .to_le_bytes();
                    }
                    _ => return None,
                }
            }
        }
        Some(())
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
        pe[off + 6..off + 8].copy_from_slice(&3u16.to_le_bytes());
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

        pe[sec + 36..sec + 40].copy_from_slice(&0x6000_0020u32.to_le_bytes());
        let hdr = PAGE * 2;
        pe[hdr..hdr + 8].copy_from_slice(&KERNEL_MAGIC);
        pe[hdr + 8..hdr + 12].copy_from_slice(&ABI_VERSION.to_le_bytes());
        pe[hdr + 12..hdr + 16]
            .copy_from_slice(&(core::mem::size_of::<Boot>() as u32).to_le_bytes());
        let entry_va = preferred + u64::from(entry_rva);
        pe[hdr + 16..hdr + 24].copy_from_slice(&entry_va.to_le_bytes());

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

    #[test]
    fn header_probe_and_loader_agree_on_size() {
        let pe = build_synthetic_pe(0x100000, 0x1040);
        let info = PeInfo::parse(&pe).unwrap();
        assert_eq!(
            PeInfo::image_size_from_header(&pe[..512]),
            Some(info.image_size)
        );
        assert!(PeInfo::parse(&pe[..512]).is_none());
        for len in 0..256 {
            assert_eq!(PeInfo::image_size_from_header(&pe[..len]), None);
        }
        let mut dst = vec![0; info.image_size];
        assert!(info.load_into(&pe[..512], &mut dst, 0x100000).is_none());
        assert!(info.load_into(&pe, &mut dst[1..], 0x100000).is_none());
    }

    #[test]
    fn maps_initialized_data_and_zeros_only_padding_and_bss() {
        let mut pe = build_synthetic_pe(0x100000, 0x1040);
        let info = PeInfo::parse(&pe).unwrap();
        let raw = info.sections_offset + 16;
        pe[raw..raw + 4].copy_from_slice(&256u32.to_le_bytes());
        pe[PAGE..2 * PAGE].fill(0x55);
        let mut dst = vec![0xa5; info.image_size + 32];
        info.load_into(&pe, &mut dst, 0x100000).unwrap();
        assert_eq!(&dst[..PAGE + 256], &pe[..PAGE + 256]);
        assert!(dst[PAGE + 256..2 * PAGE].iter().all(|&b| b == 0));
        assert!(dst[2 * PAGE + 24..3 * PAGE].iter().all(|&b| b == 0));
        assert!(dst[3 * PAGE + 12..4 * PAGE].iter().all(|&b| b == 0));
        assert_eq!(&dst[4 * PAGE..], &[0xa5; 32]);
    }

    #[test]
    fn rejects_overlaps_invalid_entry_and_truncated_relocations() {
        let pe = build_synthetic_pe(0x100000, 0x1040);
        let mut info = PeInfo::parse(&pe).unwrap();
        let mut dst = vec![0; info.image_size + PAGE];
        for (at, value) in [
            (info.sections_offset + 40 + 12, PAGE as u32),
            (info.sections_offset + 36, 0),
            (2 * PAGE + 16, (0x100000 + 2 * PAGE) as u32),
            (3 * PAGE, (4 * PAGE) as u32),
            (3 * PAGE + 4, 14),
        ] {
            let mut bad = pe.clone();
            bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert!(info.load_into(&bad, &mut dst, 0x200000).is_none());
        }
        info.reloc_size = 13;
        assert!(info.load_into(&pe, &mut dst, 0x200000).is_none());
    }
}
