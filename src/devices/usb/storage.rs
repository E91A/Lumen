use crate::storage::SECTOR;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Ready,
    Inquiry,
    Sense,
    Capacity,
    Read { lba: u32, count: u16 },
}

pub const LIMIT: usize = 4096;

impl Command {
    pub fn bytes(self) -> Option<usize> {
        Some(match self {
            Self::Ready => 0,
            Self::Inquiry => 36,
            Self::Sense => 18,
            Self::Capacity => 8,
            Self::Read { lba, count } => {
                let size = usize::from(count) * SECTOR;
                if count == 0 || size > LIMIT || lba.checked_add(u32::from(count) - 1).is_none() {
                    return None;
                }
                size
            }
        })
    }

    pub fn wrapper(self, tag: u32) -> Option<[u8; 31]> {
        let mut b = [0; 31];
        b[0..4].copy_from_slice(b"USBC");
        b[4..8].copy_from_slice(&tag.to_le_bytes());
        b[8..12].copy_from_slice(&(self.bytes()? as u32).to_le_bytes());
        b[12] = 0x80;
        b[14] = if matches!(self, Self::Read { .. } | Self::Capacity) {
            10
        } else {
            6
        };
        match self {
            Self::Ready => (),
            Self::Sense => {
                b[15] = 3;
                b[19] = 18;
            }
            Self::Inquiry => {
                b[15] = 0x12;
                b[19] = 36;
            }
            Self::Capacity => b[15] = 0x25,
            Self::Read { lba, count } => {
                b[15] = 0x28;
                b[17..21].copy_from_slice(&lba.to_be_bytes());
                b[22..24].copy_from_slice(&count.to_be_bytes());
            }
        }
        Some(b)
    }
}

pub fn status(tag: u32, requested: usize, actual: usize, response: &[u8]) -> Option<bool> {
    if response.len() != 13 || &response[..4] != b"USBS" || response[4..8] != tag.to_le_bytes() {
        return None;
    }
    let residue = u32::from_le_bytes(response[8..12].try_into().ok()?) as usize;
    if actual > requested || residue > requested {
        return None;
    }
    match response[12] {
        0 if residue == 0 && actual == requested => Some(true),
        1 => Some(false),
        _ => None,
    }
}

pub fn capacity(response: &[u8; 8]) -> Option<u64> {
    let last = u32::from_be_bytes(response[..4].try_into().ok()?);
    let size = u32::from_be_bytes(response[4..].try_into().ok()?) as usize;
    (last != u32::MAX && size == SECTOR).then_some(u64::from(last) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_read_command_and_exactly_matched_status() {
        let cmd = Command::Read {
            lba: 0x10203040,
            count: 8,
        }
        .wrapper(0x1234)
        .unwrap();
        assert_eq!(&cmd[..15], b"USBC\x34\x12\0\0\0\x10\0\0\x80\0\x0a");
        assert_eq!(&cmd[15..25], [0x28, 0, 16, 32, 48, 64, 0, 0, 8, 0]);
        for (lba, count) in [(0, 0), (0, 9), (u32::MAX, 2)] {
            assert!(Command::Read { lba, count }.wrapper(1).is_none());
        }
        let mut csw = *b"USBS\x34\x12\0\0\0\0\0\0\0";
        assert_eq!(status(0x1234, 4096, 4096, &csw), Some(true));
        assert_eq!(status(0x1234, 4096, 4095, &csw), None);
        assert!(status(1, 4096, 4096, &csw).is_none());
        csw[8] = 1;
        assert!(status(0x1234, 4096, 4096, &csw).is_none());
        csw[12] = 1;
        assert_eq!(status(0x1234, 4096, 4095, &csw), Some(false));
        csw[12] = 2;
        assert!(status(0x1234, 4096, 4095, &csw).is_none());
    }

    #[test]
    fn refuses_large_sector_formats_and_capacity_16_sentinel() {
        assert_eq!(capacity(&[0, 3, 255, 255, 0, 0, 2, 0]), Some(262144));
        assert_eq!(capacity(&[0, 3, 255, 255, 0, 0, 16, 0]), None);
        assert_eq!(capacity(&[255, 255, 255, 255, 0, 0, 2, 0]), None);
    }
}
