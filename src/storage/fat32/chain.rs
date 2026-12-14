use super::{u32_at, Block, Entry, Error, Reader, Result, Volume, MAX_FILE, SECTOR};
use crate::storage::CHUNK;

pub(super) struct Chain<'a> {
    volume: &'a Volume,
    cached: Option<u64>,
    table: Block,
}

impl<'a> Chain<'a> {
    pub fn new(volume: &'a Volume) -> Self {
        Self {
            volume,
            cached: None,
            table: [0; SECTOR],
        }
    }

    pub fn next(&mut self, d: &mut impl Reader, current: u32) -> Result<Option<u32>> {
        let v = self.volume;
        v.location(current)?;
        let page = u64::from(current / 128);
        if page >= v.fat_len {
            return Err(Error::Layout);
        }
        if self.cached != Some(page) {
            d.read(v.fat + page, &mut self.table)?;
            if v.copies == 2 {
                let mut other = [0; SECTOR];
                d.read(v.fat + v.fat_len + page, &mut other)?;
                if self.table != other {
                    return Err(Error::Verification);
                }
            }
            self.cached = Some(page);
        }
        let next = u32_at(&self.table, 4 * (current % 128) as usize) & 0x0fff_ffff;
        match next {
            0x0fff_fff8..=0x0fff_ffff => Ok(None),
            n if (2..=v.max_cluster).contains(&n) && n != current => Ok(Some(n)),
            _ => Err(Error::Layout),
        }
    }
}

impl Volume {
    pub fn read_file(&self, d: &mut impl Reader, entry: Entry, out: &mut [u8]) -> Result<()> {
        if entry.kind.container() || out.len() != entry.size || entry.size > MAX_FILE {
            return Err(Error::Size);
        }
        if entry.size == 0 {
            return Ok(());
        }
        let mut chain = Chain::new(self);
        let cluster_size = self.sectors_per_cluster as usize * SECTOR;
        let mut remaining = entry.size.div_ceil(cluster_size);
        let mut current = entry.cluster;
        let mut written = 0;
        while remaining > 0 {
            let lba = self.location(current)?;
            let mut consecutive = 0;
            loop {
                let next = chain.next(d, current)?;
                consecutive += 1;
                remaining -= 1;
                if remaining == 0 {
                    if next.is_some() {
                        return Err(Error::Layout);
                    }
                    break;
                }
                let previous = current;
                current = next.ok_or(Error::Layout)?;
                if current != previous + 1 || consecutive * cluster_size >= CHUNK {
                    break;
                }
            }
            let n = (consecutive * cluster_size).min(out.len() - written);
            let aligned = n / SECTOR * SECTOR;
            if aligned > 0 {
                d.read(lba, &mut out[written..written + aligned])?;
            }
            if n > aligned {
                let mut sector = [0; SECTOR];
                d.read(lba + (aligned / SECTOR) as u64, &mut sector)?;
                out[written + aligned..written + n].copy_from_slice(&sector[..n - aligned]);
            }
            written += n;
        }
        Ok(())
    }
}
