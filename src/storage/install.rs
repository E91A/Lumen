use super::{
    fat, gpt::Headers, BootKind, Device, Error, Record, Result, CHUNK, MIN_SECTORS, SECTOR,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Checking(u8),
    Copying(u8),
    Verifying,
}

fn occupied(data: &[u8]) -> bool {
    let (words, tail) = data.as_chunks::<8>();
    words.iter().any(|w| u64::from_ne_bytes(*w) != 0) || tail.iter().any(|&v| v != 0)
}

pub fn candidate(d: &mut impl Device) -> Result<()> {
    if d.read_only() {
        return Err(Error::Unsupported);
    }
    let total = d.sectors();
    if total < MIN_SECTORS {
        return Err(Error::Size);
    }
    let mut edges = [0; 34 * SECTOR];
    for start in [0, total - 34] {
        d.read(start, &mut edges)?;
        if occupied(&edges) {
            return Err(Error::Occupied);
        }
    }
    Ok(())
}

pub(super) fn write_checked(
    d: &mut impl Device,
    lba: u64,
    data: &[u8],
    scratch: &mut [u8; CHUNK],
) -> Result<()> {
    let check = scratch.get_mut(..data.len()).ok_or(Error::Size)?;
    d.write(lba, data)?;
    d.read(lba, check)?;
    if check != data {
        return Err(Error::Verification);
    }
    Ok(())
}

fn percent(current: u64, total: u64) -> u8 {
    ((u128::from(current) * 100) / u128::from(total)) as u8
}

pub fn install(
    d: &mut impl Device,
    record: &Record,
    efi: &[u8],
    mut progress: impl FnMut(Progress) -> bool,
) -> Result<()> {
    if !record.matches(efi) {
        return Err(Error::Verification);
    }
    candidate(d)?;
    let total = d.sectors();
    let mut scratch = [0; CHUNK];
    let mut lba = 0;
    let mut last = None;
    while lba < total {
        let n = (total - lba).min((CHUNK / SECTOR) as u64);
        let piece = &mut scratch[..n as usize * SECTOR];
        d.read(lba, piece)?;
        if occupied(piece) {
            return Err(Error::Occupied);
        }
        lba += n;
        let status = Progress::Checking(percent(lba, total));
        if last != Some(status) {
            if !progress(status) {
                return Err(Error::Interrupted);
            }
            last = Some(status);
        }
    }
    if d.sectors() != total {
        return Err(Error::Size);
    }
    candidate(d)?;
    for (i, piece) in efi.chunks(CHUNK).enumerate() {
        let pos = i * CHUNK;
        let start = fat::PAYLOAD + (pos / SECTOR) as u64;
        if piece.len().is_multiple_of(SECTOR) {
            write_checked(d, start, piece, &mut scratch)?;
        } else {
            let len = piece.len().next_multiple_of(SECTOR);
            let mut end = [0; CHUNK];
            end[..piece.len()].copy_from_slice(piece);
            write_checked(d, start, &end[..len], &mut scratch)?;
        }
        let status = Progress::Copying(percent((pos + piece.len()) as u64, efi.len() as u64));
        if last != Some(status) {
            progress(status);
            last = Some(status);
        }
    }
    progress(Progress::Verifying);
    fat::format(d, record, &mut scratch)?;
    d.flush()?;
    let gpt = Headers::new(total, record.disk);
    write_checked(d, total - 33, &gpt.table, &mut scratch)?;
    write_checked(d, total - 1, &gpt.backup, &mut scratch)?;
    d.flush()?;
    write_checked(d, 2, &gpt.table, &mut scratch)?;
    write_checked(d, 1, &gpt.primary, &mut scratch)?;
    write_checked(d, 0, &gpt.mbr, &mut scratch)?;
    d.flush()?;
    recognize(d, record)
}

pub fn recognize(d: &mut impl Device, record: &Record) -> Result<()> {
    let total = d.sectors();
    if total < MIN_SECTORS {
        return Err(Error::Size);
    }
    let mut block = [0; SECTOR];
    d.read(fat::RECORD, &mut block)?;
    if Record::decode(&block) != Some(*record) {
        return Err(Error::Layout);
    }
    let gpt = Headers::new(total, record.disk);
    let mut table = [0; super::gpt::TABLE];
    for (lba, data) in [(1, &gpt.primary), (total - 1, &gpt.backup)] {
        d.read(lba, &mut block)?;
        if block != *data {
            return Err(Error::Layout);
        }
    }
    for lba in [2, total - 33] {
        d.read(lba, &mut table)?;
        if table != gpt.table {
            return Err(Error::Layout);
        }
    }
    if record.kind == BootKind::Installed {
        d.read(0, &mut block)?;
        if block[446..] != gpt.mbr[446..] {
            return Err(Error::Layout);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_media_cannot_be_install_targets() {
        struct Locked;

        impl Device for Locked {
            fn sectors(&self) -> u64 {
                MIN_SECTORS
            }

            fn read_only(&self) -> bool {
                true
            }

            fn read(&mut self, _: u64, _: &mut [u8]) -> Result<()> {
                panic!()
            }

            fn write(&mut self, _: u64, _: &[u8]) -> Result<()> {
                panic!()
            }

            fn flush(&mut self) -> Result<()> {
                panic!()
            }
        }

        assert_eq!(candidate(&mut Locked), Err(Error::Unsupported));
    }

    #[test]
    fn blank_scan_catches_unaligned_words_and_short_tails() {
        let mut bytes = [0u8; 521];
        for len in 512..520 {
            assert!(!super::occupied(&bytes[1..=len]));
            for i in 1..=len {
                bytes[i] = 1;
                assert!(super::occupied(&bytes[1..=len]));
                bytes[i] = 0;
            }
        }
    }
}
