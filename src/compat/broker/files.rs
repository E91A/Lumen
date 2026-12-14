use super::{Result, WinError};
use crate::fixed::Text;

const MAX_FILE: usize = 8192;
const READ: u32 = 0x8000_0000;
const WRITE: u32 = 0x4000_0000;
const HANDLE_BASE: u64 = 0x100;

#[derive(Clone, Copy)]
struct File {
    name: Text<64>,
    data: [u8; MAX_FILE],
    len: usize,
    cursor: usize,
    mode: u32,
    token: u64,
}

impl File {
    const EMPTY: Self = Self {
        name: Text::new(),
        data: [0; MAX_FILE],
        len: 0,
        cursor: 0,
        mode: 0,
        token: 0,
    };
}

pub(super) struct Files {
    files: [File; 4],
    serial: u64,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            files: [File::EMPTY; 4],
            serial: HANDLE_BASE,
        }
    }
}

impl Files {
    pub fn open(&mut self, name: &str, rights: u32, disposition: u32) -> Result<u64> {
        if name.is_empty()
            || name.len() > 64
            || name.starts_with('.')
            || name.ends_with('.')
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
        {
            return Err(WinError::Denied);
        }
        if rights & !(READ | WRITE) != 0 || !(1..=5).contains(&disposition) {
            return Err(WinError::Parameter);
        }
        let index = self
            .files
            .iter()
            .position(|f| f.name.as_str().eq_ignore_ascii_case(name));
        if index.is_some() && disposition == 1 {
            return Err(WinError::Exists);
        }
        if index.is_none() && matches!(disposition, 3 | 5) {
            return Err(WinError::Missing);
        }
        if matches!(disposition, 2 | 5) && rights & WRITE == 0 {
            return Err(WinError::Denied);
        }
        let index = index
            .or_else(|| self.files.iter().position(|f| f.name.is_empty()))
            .ok_or(WinError::TooMany)?;
        let file = &mut self.files[index];
        if file.token != 0 {
            return Err(WinError::Busy);
        }
        if matches!(disposition, 2 | 5) {
            file.len = 0;
        }
        file.name = Text::from_str_lossy(name);
        file.mode = rights;
        file.cursor = 0;
        self.serial = self.serial.checked_add(1).ok_or(WinError::TooMany)?;
        file.token = self.serial;
        Ok(file.token)
    }

    fn get(&mut self, token: u64) -> Result<&mut File> {
        self.files
            .iter_mut()
            .find(|f| f.token != 0 && f.token == token)
            .ok_or(WinError::Handle)
    }

    pub fn size(&mut self, handle: u64) -> Result<u64> {
        Ok(self.get(handle)?.len as u64)
    }

    pub fn seek(&mut self, handle: u64, delta: i32, origin: u32) -> Result<u64> {
        let file = self.get(handle)?;
        let base = match origin {
            0 => 0,
            1 => file.cursor,
            2 => file.len,
            _ => return Err(WinError::Parameter),
        };
        let next = base
            .checked_add_signed(delta as isize)
            .filter(|n| *n <= MAX_FILE)
            .ok_or(WinError::Parameter)?;
        file.cursor = next;
        Ok(next as u64)
    }

    pub fn remove(&mut self, name: &str) -> Result<()> {
        let file = self
            .files
            .iter_mut()
            .find(|f| !f.name.is_empty() && f.name.as_str().eq_ignore_ascii_case(name))
            .ok_or(WinError::Missing)?;
        if file.token != 0 {
            return Err(WinError::Busy);
        }
        *file = File::EMPTY;
        Ok(())
    }

    pub fn close(&mut self, handle: u64) -> Result<u64> {
        self.get(handle)?.token = 0;
        Ok(1)
    }

    pub fn write(&mut self, handle: u64, bytes: &[u8]) -> Result<usize> {
        let file = self.get(handle)?;
        if file.mode & WRITE == 0 {
            return Err(WinError::Denied);
        }
        let end = file.cursor + bytes.len();
        if end > MAX_FILE {
            return Err(WinError::Full);
        }
        if file.cursor > file.len {
            file.data[file.len..file.cursor].fill(0);
        }
        file.data[file.cursor..end].copy_from_slice(bytes);
        file.cursor = end;
        file.len = file.len.max(end);
        Ok(bytes.len())
    }

    pub fn read(&mut self, handle: u64, max: usize) -> Result<&[u8]> {
        let file = self.get(handle)?;
        if file.mode & READ == 0 {
            return Err(WinError::Denied);
        }
        let start = file.cursor;
        file.cursor += max.min(file.len.saturating_sub(start));
        Ok(&file.data[start..file.cursor])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caller_cannot_reach_other_files_or_reuse_closed_tokens() {
        let mut fs = Files::default();
        for path in [
            "../note",
            r"C:\a",
            r"\\server\a",
            "..",
            "a:b",
            ".secret",
            "a/b",
        ] {
            assert_eq!(fs.open(path, READ, 3), Err(WinError::Denied));
        }
        let handle = fs.open("Note.TXT", WRITE, 2).unwrap();
        fs.write(handle, b"text").unwrap();
        assert_eq!(fs.read(handle, 5), Err(WinError::Denied));
        fs.close(handle).unwrap();
        let other = fs.open("note.txt", READ, 3).unwrap();
        assert_ne!(other, handle);
        assert_eq!(fs.write(handle, b"bad"), Err(WinError::Handle));
        assert_eq!(fs.read(other, 10).unwrap(), b"text");
        assert_eq!(
            Files::default().open("note.txt", READ, 3),
            Err(WinError::Missing)
        );
    }
}
