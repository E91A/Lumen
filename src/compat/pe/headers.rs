use super::{Error, Result};
use crate::compat::{
    abi::Abi,
    memory::{Access, IMAGE_LIMIT, PAGE},
};

#[derive(Clone, Copy, Default)]
pub(super) struct Directory {
    pub offset: usize,
    pub len: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Headers<'a> {
    pub abi: Abi,
    pub graphical: bool,
    pub source: &'a [u8],
    pub base: u64,
    pub size: usize,
    pub header_size: usize,
    pub entry: usize,
    pub imports: Directory,
    pub exports: Directory,
    pub relocations: Directory,
    pub resources: Directory,
    pub thread_local: Directory,
    first: usize,
    count: usize,
}

pub(super) struct Section<'a> {
    pub rva: usize,
    pub length: usize,
    pub access: Access,
    pub data: &'a [u8],
}

fn field<const N: usize>(data: &[u8], at: usize) -> Result<[u8; N]> {
    data.get(at..at + N)
        .and_then(|b| b.try_into().ok())
        .ok_or(Error::Truncated)
}

impl<'a> Headers<'a> {
    pub fn decode(file: &'a [u8]) -> Result<Self> {
        Self::read(file, false)
    }

    pub fn library(file: &'a [u8]) -> Result<Self> {
        Self::read(file, true)
    }

    fn read(file: &'a [u8], library: bool) -> Result<Self> {
        let word = |at| field(file, at).map(|v| u16::from_le_bytes(v) as usize);
        let dword = |at| field(file, at).map(|v| u32::from_le_bytes(v) as usize);
        if file.get(..2) != Some(b"MZ") {
            return Err(Error::Signature);
        }
        let pe = dword(0x3c)?;
        if pe < 64 || field::<4>(file, pe)? != *b"PE\0\0" {
            return Err(Error::Signature);
        }
        let optional = pe + 24;
        let abi = match (word(pe + 4)?, word(optional)?) {
            (0x8664, 0x20b) => Abi::X64,
            (0x014c, 0x10b) => Abi::X86,
            _ => return Err(Error::Architecture),
        };
        let directories = if abi == Abi::X64 { 112 } else { 96 };
        let count = word(pe + 6)?;
        let flags = word(pe + 22)?;
        let optional_len = word(pe + 20)?;
        let first = optional + optional_len;
        if optional_len < directories {
            return Err(Error::Unsupported);
        }
        let subsystem = word(optional + 68)?;

        let dll_flags = word(optional + 70)?;
        if subsystem == 1 || flags & 0x1000 != 0 || dll_flags & 0x2000 != 0 {
            return Err(Error::Driver);
        }
        if flags & 2 == 0
            || (flags & 0x2000 != 0) != library
            || !(1..=96).contains(&count)
            || !matches!(subsystem, 2 | 3)
        {
            return Err(Error::Unsupported);
        }
        let entry = dword(optional + 16)?;
        let base = match abi {
            Abi::X86 => dword(optional + 28)? as u64,
            Abi::X64 => u64::from_le_bytes(field(file, optional + 24)?),
        };

        if (library && (base & 0xffff != 0 || base >= 1 << 47)) || (!library && !abi.allowed(base))
        {
            return Err(Error::Address);
        }
        let size = dword(optional + 56)?;
        let header_size = dword(optional + 60)?;
        if size > IMAGE_LIMIT
            || size == 0
            || !size.is_multiple_of(PAGE)
            || header_size < first + count * 40
            || header_size > size
            || header_size > file.len()
            || entry >= size
            || dword(optional + 32)? != PAGE
        {
            return Err(Error::Layout);
        }
        let n = dword(optional + directories - 4)?;
        if n > 16 || optional_len < directories + n * 8 {
            return Err(Error::Layout);
        }
        let directory = |i: usize| -> Result<Directory> {
            if i >= n {
                return Ok(Directory { offset: 0, len: 0 });
            }
            let offset = dword(optional + directories + i * 8)?;
            let len = dword(optional + directories + 4 + i * 8)?;
            if offset + len > size || (len == 0) != (offset == 0) {
                return Err(Error::Layout);
            }
            Ok(Directory { offset, len })
        };

        for index in [13, 14] {
            if directory(index)?.len != 0 {
                return Err(Error::Unsupported);
            }
        }
        Ok(Self {
            abi,
            graphical: subsystem == 2,
            source: file,
            base,
            size,
            header_size,
            entry,
            imports: directory(1)?,
            exports: directory(0)?,
            resources: directory(2)?,
            thread_local: directory(9)?,
            relocations: directory(5)?,
            first,
            count,
        })
    }

    pub fn sections(&self) -> impl Iterator<Item = Result<Section<'a>>> + '_ {
        (0..self.count).map(|i| {
            let at = self.first + i * 40;
            let dword =
                |n: usize| field(self.source, at + n).map(|v| u32::from_le_bytes(v) as usize);
            let virtual_len = dword(8)?;
            let rva = dword(12)?;
            let raw = dword(16)?;
            let pos = dword(20)?;
            let bits = dword(36)?;
            let length = raw.max(virtual_len);
            let exec = bits & 0x20000000 != 0;
            let write = bits & 0x80000000 != 0;
            if exec && write {
                return Err(Error::WriteExecute);
            }
            if rva < self.header_size
                || rva + length > self.size
                || !rva.is_multiple_of(PAGE)
                || length == 0
                || (raw > 0 && pos < self.header_size)
            {
                return Err(Error::Layout);
            }
            let data = self.source.get(pos..pos + raw).ok_or(Error::Truncated)?;
            let access = if exec {
                Access::Code
            } else if write {
                Access::Data
            } else {
                Access::Read
            };
            Ok(Section {
                rva,
                length,
                access,
                data,
            })
        })
    }
}
