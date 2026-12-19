use crate::sha256::Sha256;

pub const SECTOR: usize = 512;
pub const BIOS_BOOT_START: u64 = 34;
pub const BIOS_BOOT_SECTORS: u64 = 512; // 256 KiB BIOS Boot Partition (LBA 34..545)
pub const ESP: u64 = 2048;
pub const ESP_SECTORS: u64 = 131_072; // 64 MiB FAT32 ESP
pub const DATA: u64 = ESP + ESP_SECTORS;
pub const MIN_SECTORS: u64 = 72 * 2048;
pub const MIN_DUAL_DATA_SECTORS: u64 = 8 * 2048; // 8 MiB minimum encrypted data partition
pub const MEDIA_SECTORS: u64 = 80 * 2048;
pub const CHUNK: usize = 64 * 1024;
pub const MAX_EFI: usize = 48 * 1024 * 1024;

pub type Id = [u8; 16];

const MAGIC_V2: &[u8; 8] = b"LUMENC02";
const MAGIC_V3: &[u8; 8] = b"LUMENC03";

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BootKind {
    Setup = 1,
    Installed = 2,
    Lab = 3,
}

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DiskLayout {
    #[default]
    StandaloneGpt = 0,
    DualGpt = 1,
    DualMbr = 2,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DataRegion {
    pub start: u64,
    pub sectors: u64,
}

impl DataRegion {
    pub const fn new(start: u64, sectors: u64) -> Self {
        Self { start, sectors }
    }

    pub const fn standalone(total_sectors: u64) -> Self {
        let end = total_sectors.saturating_sub(33);
        Self {
            start: DATA,
            sectors: end.saturating_sub(DATA),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Record {
    pub kind: BootKind,
    pub layout: DiskLayout,
    pub timeout: u8,
    pub _pad: u8,
    pub disk: Id,
    pub bytes: usize,
    pub data_lba: u64,
    pub data_sectors: u64,
    pub boot_lba: u64,
    digest: [u8; 32],
}

impl Record {
    pub const fn default_timeout(kind: BootKind) -> u8 {
        match kind {
            BootKind::Lab => 0,
            BootKind::Setup | BootKind::Installed => 3,
        }
    }

    pub fn new(kind: BootKind, disk: Id, file: &[u8]) -> Option<Self> {
        if !file.starts_with(b"MZ") || !(512..=MAX_EFI).contains(&file.len()) || disk == [0; 16] {
            return None;
        }
        Some(Self {
            kind,
            layout: DiskLayout::StandaloneGpt,
            timeout: Self::default_timeout(kind),
            _pad: 0,
            disk,
            bytes: file.len(),
            data_lba: DATA,
            data_sectors: 0,
            boot_lba: ESP,
            digest: Sha256::digest(file),
        })
    }

    pub fn with_layout(
        mut self,
        layout: DiskLayout,
        boot_lba: u64,
        data_lba: u64,
        data_sectors: u64,
    ) -> Self {
        self.layout = layout;
        self.boot_lba = boot_lba;
        self.data_lba = data_lba;
        self.data_sectors = data_sectors;
        self
    }

    pub fn with_timeout(mut self, timeout: u8) -> Self {
        self.timeout = timeout.min(60);
        self
    }

    pub fn digest(&self) -> &[u8; 32] {
        &self.digest
    }

    pub fn data_region(&self, total_sectors: u64) -> Option<DataRegion> {
        let region = if self.layout == DiskLayout::StandaloneGpt && self.data_sectors == 0 {
            DataRegion::standalone(total_sectors)
        } else {
            DataRegion::new(self.data_lba, self.data_sectors)
        };
        if region.sectors == 0
            || region.start == 0
            || region.start.checked_add(region.sectors)? > total_sectors
        {
            return None;
        }
        Some(region)
    }

    fn is_v2_compatible(&self) -> bool {
        self.layout == DiskLayout::StandaloneGpt
            && self.data_lba == DATA
            && self.data_sectors == 0
            && self.boot_lba == ESP
            && self.timeout == Self::default_timeout(self.kind)
    }

    pub fn encode(&self) -> [u8; SECTOR] {
        let mut bytes = [0u8; SECTOR];
        if self.is_v2_compatible() {
            bytes[..8].copy_from_slice(MAGIC_V2);
            bytes[8] = self.kind as u8;
            bytes[12..28].copy_from_slice(&self.disk);
            bytes[28..32].copy_from_slice(&(self.bytes as u32).to_le_bytes());
            bytes[32..64].copy_from_slice(&self.digest);
            let checksum = Sha256::digest(&bytes[..64]);
            bytes[64..96].copy_from_slice(&checksum);
        } else {
            bytes[..8].copy_from_slice(MAGIC_V3);
            bytes[8] = self.kind as u8;
            bytes[9] = self.layout as u8;
            bytes[10] = self.timeout;
            bytes[12..28].copy_from_slice(&self.disk);
            bytes[28..32].copy_from_slice(&(self.bytes as u32).to_le_bytes());
            bytes[32..64].copy_from_slice(&self.digest);
            bytes[64..72].copy_from_slice(&self.data_lba.to_le_bytes());
            bytes[72..80].copy_from_slice(&self.data_sectors.to_le_bytes());
            bytes[80..88].copy_from_slice(&self.boot_lba.to_le_bytes());
            let checksum = Sha256::digest(&bytes[..96]);
            bytes[96..128].copy_from_slice(&checksum);
        }
        bytes
    }

    pub fn decode(data: &[u8; SECTOR]) -> Option<Self> {
        let is_v2 = &data[..8] == MAGIC_V2;
        let is_v3 = &data[..8] == MAGIC_V3;
        if !is_v2 && !is_v3 {
            return None;
        }
        let kind = match data[8] {
            1 => BootKind::Setup,
            2 => BootKind::Installed,
            3 => BootKind::Lab,
            _ => return None,
        };
        let disk: Id = data[12..28].try_into().ok()?;
        let bytes = u32::from_le_bytes(data[28..32].try_into().ok()?) as usize;
        if !(512..=MAX_EFI).contains(&bytes) || disk == [0; 16] {
            return None;
        }
        let digest: [u8; 32] = data[32..64].try_into().ok()?;

        if is_v2 {
            if Sha256::digest(&data[..64])[..] != data[64..96]
                || data[9..12] != [0; 3]
                || data[96..].iter().any(|&b| b != 0)
            {
                return None;
            }
            Some(Self {
                kind,
                layout: DiskLayout::StandaloneGpt,
                timeout: Self::default_timeout(kind),
                _pad: 0,
                disk,
                bytes,
                data_lba: DATA,
                data_sectors: 0,
                boot_lba: ESP,
                digest,
            })
        } else {
            if Sha256::digest(&data[..96])[..] != data[96..128]
                || data[11] != 0
                || data[88..96].iter().any(|&b| b != 0)
                || data[128..].iter().any(|&b| b != 0)
            {
                return None;
            }
            let layout = match data[9] {
                0 => DiskLayout::StandaloneGpt,
                1 => DiskLayout::DualGpt,
                2 => DiskLayout::DualMbr,
                _ => return None,
            };
            let timeout = data[10];
            if timeout > 60 {
                return None;
            }
            let data_lba = u64::from_le_bytes(data[64..72].try_into().ok()?);
            let data_sectors = u64::from_le_bytes(data[72..80].try_into().ok()?);
            let boot_lba = u64::from_le_bytes(data[80..88].try_into().ok()?);
            if layout != DiskLayout::StandaloneGpt
                && (data_lba == 0 || data_sectors < MIN_DUAL_DATA_SECTORS || boot_lba == 0)
            {
                return None;
            }
            Some(Self {
                kind,
                layout,
                timeout,
                _pad: 0,
                disk,
                bytes,
                data_lba,
                data_sectors,
                boot_lba,
                digest,
            })
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v2_and_v3_records_round_trip_and_reject_tampering() {
        let mut efi = [0x5au8; 2048];
        efi[..2].copy_from_slice(b"MZ");
        let v2 = Record::new(BootKind::Installed, [7; 16], &efi).unwrap();
        let raw2 = v2.encode();
        assert_eq!(&raw2[..8], b"LUMENC02");
        assert_eq!(Record::decode(&raw2), Some(v2));

        let v3 = v2
            .with_layout(DiskLayout::DualGpt, 2048, 300_000, 65_536)
            .with_timeout(5);
        let raw3 = v3.encode();
        assert_eq!(&raw3[..8], b"LUMENC03");
        assert_eq!(Record::decode(&raw3), Some(v3));

        for i in 0..raw3.len() {
            let mut bad = raw3;
            bad[i] ^= 1;
            assert_eq!(Record::decode(&bad), None);
        }
    }
}
