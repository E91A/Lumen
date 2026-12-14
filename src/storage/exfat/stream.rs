use super::{u32_at, Block, Entry, Error, Reader, Result, Volume, MAX_FILE, SECTOR};
use crate::storage::CHUNK;

struct Page {
    sector: Option<u64>,
    data: Block,
}
impl Page {
    fn new() -> Self {
        Self {
            sector: None,
            data: [0; SECTOR],
        }
    }

    fn fetch(&mut self, d: &mut impl Reader, sector: u64) -> Result<&Block> {
        if self.sector != Some(sector) {
            d.read(sector, &mut self.data)?;
            self.sector = Some(sector);
        }
        Ok(&self.data)
    }
}

pub(super) struct Stream<'a> {
    volume: &'a Volume,
    current: Option<u32>,
    left: Option<usize>,
    linear: bool,
    fat: Page,
    bitmap: Page,
}

impl<'a> Stream<'a> {
    pub(super) fn new(
        volume: &'a Volume,
        first: u32,
        length: Option<usize>,
        linear: bool,
    ) -> Result<Self> {
        let left = length.map(|bytes| bytes.div_ceil(volume.cluster_bytes()));
        volume.location(first)?;
        if let Some(total) = left {
            if total == 0
                || total > (volume.max_cluster - 1) as usize
                || (linear && total > (volume.max_cluster - first + 1) as usize)
            {
                return Err(Error::Layout);
            }
        } else if linear {
            return Err(Error::Layout);
        }
        Ok(Self {
            volume,
            current: Some(first),
            left,
            linear,
            fat: Page::new(),
            bitmap: Page::new(),
        })
    }

    pub(super) fn next(&mut self, d: &mut impl Reader) -> Result<Option<u32>> {
        let Some(cluster) = self.current else {
            return Ok(None);
        };
        let v = self.volume;
        v.location(cluster)?;
        if let Some(first) = v.bitmap {
            let bit = u64::from(cluster - 2);
            let block = self.bitmap.fetch(d, first + bit / 4096)?;
            if block[(bit % 4096 / 8) as usize] & (1 << (bit % 8)) == 0 {
                return Err(Error::Verification);
            }
        }
        if let Some(n) = &mut self.left {
            *n -= 1;
        }
        self.current = if self.linear {
            (self.left != Some(0)).then_some(cluster + 1)
        } else {
            let table = self.fat.fetch(d, v.fat + u64::from(cluster / 128))?;
            match u32_at(table, (cluster % 128) as usize * 4) {
                0xffff_ffff => None,
                n if n != cluster && (2..=v.max_cluster).contains(&n) => Some(n),
                _ => return Err(Error::Layout),
            }
        };
        if self
            .left
            .is_some_and(|n| (n == 0) != self.current.is_none())
        {
            return Err(Error::Layout);
        }
        Ok(Some(cluster))
    }
}

impl Volume {
    pub fn read_file(&self, d: &mut impl Reader, entry: Entry, out: &mut [u8]) -> Result<()> {
        if entry.kind.container()
            || out.len() != entry.size
            || entry.size > MAX_FILE
            || entry.initialized > entry.size
        {
            return Err(Error::Size);
        }
        if out.is_empty() {
            return Ok(());
        }
        let mut chain = Stream::new(self, entry.cluster, Some(entry.size), entry.linear)?;
        let (mut data, empty) = out.split_at_mut(entry.initialized);
        empty.fill(0);

        while let Some(cluster) = chain.next(d)? {
            let mut lba = self.location(cluster)?;
            let n = data.len().min(self.cluster_bytes());
            let (part, rest) = data.split_at_mut(n);
            data = rest;
            let (full, tail) = part.split_at_mut(n / SECTOR * SECTOR);
            for chunk in full.chunks_mut(CHUNK) {
                d.read(lba, chunk)?;
                lba += (chunk.len() / SECTOR) as u64;
            }
            if !tail.is_empty() {
                let mut sector = [0; SECTOR];
                d.read(lba, &mut sector)?;
                tail.copy_from_slice(&sector[..tail.len()]);
            }
        }
        if !data.is_empty() {
            return Err(Error::Layout);
        }
        Ok(())
    }
}
