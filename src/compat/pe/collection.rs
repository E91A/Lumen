use super::{Error, Result};
use crate::{
    compat::{guard::Fingerprint, memory::IMAGE_LIMIT},
    fixed::Text,
};

pub const LIBRARIES: usize = 4;
const MAGIC: &[u8; 8] = b"LUMPE\x00\x01\x00";
const ROW: usize = 68;
const PREFIX: usize = 16;
const HEADER: usize = PREFIX + LIBRARIES * ROW;

#[derive(Clone, Copy, Default)]
pub(super) struct Library<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
}

#[derive(Clone, Copy)]
pub struct Collection<'a> {
    pub executable: &'a [u8],
    files: [Library<'a>; LIBRARIES],
    count: usize,
}

pub(super) fn provider(dll: &[u8]) -> bool {
    const NAMES: &[&[u8]] = &[
        b"kernel32",
        b"ntdll",
        b"kernelbase",
        b"user32",
        b"gdi32",
        b"gdi32full",
        b"shell32",
        b"shlwapi",
        b"advapi32",
        b"ole32",
        b"oleaut32",
        b"sechost",
        b"comctl32",
        b"comdlg32",
        b"imm32",
        b"ws2_32",
        b"wsock32",
        b"wininet",
        b"winhttp",
        b"netapi32",
        b"rpcrt4",
        b"version",
        b"winmm",
        b"wintrust",
        b"setupapi",
        b"crypt32",
        b"bcrypt",
        b"bcryptprimitives",
        b"ncrypt",
        b"secur32",
        b"userenv",
        b"msvcrt",
        b"ucrtbase",
        b"mscoree",
        b"d3d9",
        b"d3d10",
        b"d3d11",
        b"d3d12",
        b"dxgi",
        b"opengl32",
    ];
    let Some(stem) = dll.get(..dll.len().saturating_sub(4)) else {
        return true;
    };
    NAMES.iter().any(|name| stem.eq_ignore_ascii_case(name))
        || [
            b"api-ms-".as_slice(),
            b"ext-ms-",
            b"vcruntime",
            b"msvcp",
            b"msvcr",
            b"concrt",
        ]
        .iter()
        .any(|s| {
            dll.get(..s.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(s))
        })
}

pub(super) fn library_name(name: &[u8]) -> Option<&str> {
    if !(5..=60).contains(&name.len())
        || !name[name.len() - 4..].eq_ignore_ascii_case(b".dll")
        || name.starts_with(b".")
        || name.windows(2).any(|s| s == b"..")
        || !name
            .iter()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'.' | b'-' | b'_'))
        || provider(name)
    {
        return None;
    }
    core::str::from_utf8(name).ok()
}

fn number(bytes: &[u8]) -> usize {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
}

impl<'a> Collection<'a> {
    pub fn standalone(executable: &'a [u8]) -> Self {
        Self {
            executable,
            files: [Library::default(); LIBRARIES],
            count: 0,
        }
    }

    pub fn decode(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() > IMAGE_LIMIT {
            return Err(Error::Layout);
        }
        if bytes.starts_with(b"MZ") {
            return Ok(Self::standalone(bytes));
        }
        if !bytes.starts_with(MAGIC) {
            return Err(Error::Signature);
        }
        let head = bytes.get(..HEADER).ok_or(Error::Integrity)?;
        let size = number(&head[8..]);
        let count = number(&head[12..]);
        if !(1..=LIBRARIES).contains(&count) {
            return Err(Error::Integrity);
        }
        let mut end = HEADER + size;
        let main = bytes
            .get(HEADER..end)
            .filter(|b| b.starts_with(b"MZ"))
            .ok_or(Error::Integrity)?;
        let mut set = Self::standalone(main);
        for (i, row) in head[PREFIX..].chunks_exact(ROW).enumerate() {
            if i >= count {
                if row.iter().any(|b| *b != 0) {
                    return Err(Error::Integrity);
                }
                continue;
            }
            let n = number(&row[4..]);
            if n > 60 || row[8 + n..].iter().any(|b| *b != 0) {
                return Err(Error::Integrity);
            }
            let name = library_name(&row[8..8 + n]).ok_or(Error::Integrity)?;
            if set.find(name.as_bytes()).is_some() {
                return Err(Error::Integrity);
            }
            let next = end + number(row);
            let dll = bytes
                .get(end..next)
                .filter(|b| b.starts_with(b"MZ"))
                .ok_or(Error::Integrity)?;
            set.files[i] = Library { name, bytes: dll };
            set.count += 1;
            end = next;
        }
        if end != bytes.len() {
            return Err(Error::Integrity);
        }
        Ok(set)
    }

    pub(super) fn libraries(&self) -> &[Library<'a>] {
        &self.files[..self.count]
    }

    pub(super) fn find(&self, name: &[u8]) -> Option<usize> {
        self.libraries()
            .iter()
            .position(|lib| lib.name.as_bytes().eq_ignore_ascii_case(name))
    }

    pub fn labels(&self) -> Text<256> {
        use core::fmt::Write as _;
        let mut text = Text::new();
        for lib in self.libraries() {
            if !text.is_empty() {
                let _ = text.write_str(", ");
            }
            let _ = text.write_str(lib.name);
        }
        text
    }

    pub fn check(&self) -> Result<()> {
        Fingerprint::check(self.executable)?;
        for lib in self.libraries() {
            Fingerprint::check(lib.bytes)?;
        }
        Ok(())
    }

    pub fn reserve(
        buffer: &mut [u8],
        used: usize,
        name: &str,
        len: usize,
    ) -> Result<core::ops::Range<usize>> {
        let prior = Collection::decode(buffer.get(..used).ok_or(Error::Integrity)?)?;
        let i = prior.count;
        if library_name(name.as_bytes()).is_none() || prior.find(name.as_bytes()).is_some() {
            return Err(Error::Import);
        }
        let start = used + if i == 0 { HEADER } else { 0 };
        let end = start
            .checked_add(len)
            .filter(|&n| n <= IMAGE_LIMIT && n <= buffer.len())
            .ok_or(Error::LibraryLimit)?;
        if len < 2 || i >= LIBRARIES {
            return Err(Error::LibraryLimit);
        }
        if i == 0 {
            buffer.copy_within(..used, HEADER);
            buffer[..HEADER].fill(0);
            buffer[..8].copy_from_slice(MAGIC);
            buffer[8..12].copy_from_slice(&(used as u32).to_le_bytes());
        }
        buffer[12..16].copy_from_slice(&((i + 1) as u32).to_le_bytes());
        let index = PREFIX + i * ROW;
        let row = &mut buffer[index..index + ROW];
        row[..4].copy_from_slice(&(len as u32).to_le_bytes());
        row[4..8].copy_from_slice(&(name.len() as u32).to_le_bytes());
        row[8..8 + name.len()].copy_from_slice(name.as_bytes());
        Ok(start..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_collection_keeps_the_original_bytes_and_rejects_bad_boundaries() {
        let mut bytes = [0; 1024];
        bytes[..6].copy_from_slice(b"MZmain");
        let mut len = 6;
        for (file, contents) in [("A.dll", b"MZone"), ("b.dll", b"MZtwo")] {
            let range = Collection::reserve(&mut bytes, len, file, contents.len()).unwrap();
            len = range.end;
            bytes[range].copy_from_slice(contents);
        }
        let set = Collection::decode(&bytes[..len]).unwrap();
        assert_eq!(set.executable, b"MZmain");
        assert_eq!(set.labels().as_str(), "A.dll, b.dll");
        assert_eq!(set.libraries()[1].bytes, b"MZtwo");
        assert!(Collection::decode(&bytes[..len - 1]).is_err());
        assert!(Collection::decode(&bytes[..len + 1]).is_err());
        assert!(Collection::reserve(&mut bytes, len, "B.DLL", 50).is_err());
        assert!(Collection::reserve(&mut bytes, len, "more.dll", usize::MAX).is_err());
        bytes[16..20].fill(255);
        assert!(Collection::decode(&bytes[..len]).is_err());
    }

    #[test]
    fn system_names_traversals_and_absolute_paths_are_not_private_imports() {
        for n in [
            "kernel32.dll",
            "KERNEL32.DLL",
            "ntdll.dll",
            "user32.dll",
            "API-MS-Win-Core-Test.dll",
            "vcruntime140.dll",
            "../a.dll",
            "D:evil.dll",
            "evil.exe",
            "..dll",
            r"..\evil.dll",
            "a.dll:another",
        ] {
            assert!(library_name(n.as_bytes()).is_none(), "{n}");
        }
        assert_eq!(library_name(b"lib-2.1.dll"), Some("lib-2.1.dll"));
    }
}
