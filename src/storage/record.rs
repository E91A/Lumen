use super::{put32, Id, SECTOR};
use sha2::{Digest, Sha256};

const MAGIC: &[u8; 8] = b"LUMENC02";
pub const MAX_EFI: usize = 48 * 1024 * 1024;

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BootKind {
    Setup = 1,
    Installed = 2,
    Lab = 3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Record {
    pub kind: BootKind,
    pub disk: Id,
    pub bytes: usize,
    digest: [u8; 32],
}

impl Record {
    pub fn new(kind: BootKind, disk: Id, file: &[u8]) -> Option<Self> {
        if !file.starts_with(b"MZ") || !(512..=MAX_EFI).contains(&file.len()) || disk == [0; 16] {
            return None;
        }
        Some(Self {
            kind,
            disk,
            bytes: file.len(),
            digest: Sha256::digest(file).into(),
        })
    }

    pub fn encode(&self) -> [u8; SECTOR] {
        let mut bytes = [0; SECTOR];
        bytes[..8].copy_from_slice(MAGIC);
        bytes[8] = self.kind as u8;
        bytes[12..28].copy_from_slice(&self.disk);
        put32(&mut bytes, 28, self.bytes as u32);
        bytes[32..64].copy_from_slice(&self.digest);
        let checksum = Sha256::digest(&bytes[..64]);
        bytes[64..96].copy_from_slice(&checksum);
        bytes
    }

    pub fn decode(data: &[u8; SECTOR]) -> Option<Self> {
        if &data[..8] != MAGIC
            || Sha256::digest(&data[..64])[..] != data[64..96]
            || data[9..12] != [0; 3]
            || data[96..].iter().any(|b| *b != 0)
        {
            return None;
        }
        let kind = match data[8] {
            1 => BootKind::Setup,
            2 => BootKind::Installed,
            3 => BootKind::Lab,
            _ => return None,
        };
        let disk = data[12..28].try_into().ok()?;
        let bytes = u32::from_le_bytes(data[28..32].try_into().ok()?) as usize;
        if !(512..=MAX_EFI).contains(&bytes) || disk == [0; 16] {
            return None;
        }
        Some(Self {
            kind,
            disk,
            bytes,
            digest: data[32..64].try_into().ok()?,
        })
    }

    pub fn check_image(&self) -> ImageCheck<'_> {
        ImageCheck {
            record: self,
            bytes: 0,
            valid: true,
            hash: Sha256::new(),
        }
    }

    pub fn matches(&self, file: &[u8]) -> bool {
        let mut check = self.check_image();
        check.accept(file) && check.complete()
    }
}

pub struct ImageCheck<'a> {
    record: &'a Record,
    bytes: usize,
    valid: bool,
    hash: Sha256,
}

impl ImageCheck<'_> {
    pub fn accept(&mut self, data: &[u8]) -> bool {
        if !self.valid
            || data.is_empty()
            || data.len() > self.record.bytes.saturating_sub(self.bytes)
        {
            self.valid = false;
            return false;
        }
        let magic = b"MZ";
        if self.bytes < magic.len() {
            let prefix = &magic[self.bytes..];
            let n = data.len().min(prefix.len());
            if data[..n] != prefix[..n] {
                self.valid = false;
                return false;
            }
        }
        self.hash.update(data);
        self.bytes += data.len();
        true
    }

    pub fn complete(self) -> bool {
        self.valid
            && self.bytes == self.record.bytes
            && self.hash.finalize()[..] == self.record.digest
    }
}
