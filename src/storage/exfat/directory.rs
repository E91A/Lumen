use super::{
    stream::Stream, u16_at, u32_at, u64_at, utf16, Directory, Entry, Error, Kind, Reader, Result,
    Volume, SECTOR,
};

const MAX_PAGES: usize = 256;
const RECORD: usize = 32;
const MAX_SET: usize = 19 * RECORD;

impl Volume {
    pub(super) fn records(
        &self,
        d: &mut impl Reader,
        folder: Option<Entry>,
        mut accept: impl FnMut(&[u8]) -> Result<bool>,
    ) -> Result<bool> {
        let mut chain = match folder {
            None => Stream::new(self, self.root, None, false)?,
            Some(e) if e.kind == Kind::Folder => {
                Stream::new(self, e.cluster, Some(e.size), e.linear)?
            }
            _ => return Err(Error::Layout),
        };
        let mut visited = [0; MAX_PAGES];
        let mut pages = 0;
        for i in 0..MAX_PAGES {
            let Some(cluster) = chain.next(d)? else {
                return Ok(false);
            };
            if visited[..i].contains(&cluster) {
                return Err(Error::Layout);
            }
            visited[i] = cluster;
            let lba = self.location(cluster)?;
            for page in 0..self.sectors_per_cluster {
                if pages == MAX_PAGES {
                    return Ok(true);
                }
                pages += 1;
                let mut sector = [0; SECTOR];
                d.read(lba + page, &mut sector)?;
                for row in sector.chunks_exact(RECORD) {
                    if row[0] == 0 || !accept(row)? {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }

    pub fn read_dir(&self, d: &mut impl Reader, folder: Option<Entry>) -> Result<Directory> {
        let mut dir = Directory::default();
        let mut buf = [0; MAX_SET];
        let mut used = 0;
        let mut total = 0;
        let capped = self.records(d, folder, |row| {
            if used == 0 {
                if row[0] != 0x85 {
                    return Ok(true);
                }
                if !(2..=18).contains(&row[1]) {
                    return Err(Error::Unsupported);
                }
                total = RECORD * (1 + row[1] as usize);
            } else if row[0] & 0xc0 != 0xc0 {
                return Err(Error::Layout);
            }
            buf[used..used + RECORD].copy_from_slice(row);
            used += RECORD;
            if used != total {
                return Ok(true);
            }
            used = 0;
            match self.entry(&buf[..total])? {
                Some(e) => Ok(dir.push(e)),
                None => Ok(true),
            }
        })?;
        if used != 0 && !capped {
            return Err(Error::Layout);
        }
        dir.truncated |= capped;
        Ok(dir)
    }

    fn entry(&self, bytes: &[u8]) -> Result<Option<Entry>> {
        let mut sum = 0u16;
        for (index, &byte) in bytes.iter().enumerate() {
            if !matches!(index, 2 | 3) {
                sum = sum.rotate_right(1).wrapping_add(u16::from(byte));
            }
        }
        if sum != u16_at(bytes, 2) {
            return Err(Error::Verification);
        }
        let attr = u16_at(bytes, 4);

        if attr & !0x31 != 0 {
            return Ok(None);
        }
        let folder = attr & 0x10 != 0;
        let stream = &bytes[32..64];
        if stream[0] != 0xc0 || !matches!(stream[1], 1 | 3) {
            return Err(Error::Layout);
        }
        let count = stream[3] as usize;
        let names = &bytes[64..];
        if count == 0
            || count.div_ceil(15) * RECORD != names.len()
            || names
                .chunks_exact(RECORD)
                .any(|n| n[0] != 0xc1 || n[1] != 0)
        {
            return Ok(None);
        }
        let Some(name) = utf16((0..count).map(|p| u16_at(names, p / 15 * RECORD + 2 + p % 15 * 2)))
        else {
            return Ok(None);
        };
        let linear = stream[1] == 3;
        let first = u32_at(stream, 20);
        let size = u64_at(stream, 24) as usize;
        let valid = u64_at(stream, 8) as usize;
        if valid > size
            || (size == 0 && (first != 0 || linear || folder))
            || (folder && (valid != size || !size.is_multiple_of(self.cluster_bytes())))
        {
            return Err(Error::Layout);
        }
        if size != 0 {
            self.location(first)?;
            let n = size.div_ceil(self.cluster_bytes());
            if n > (self.max_cluster - 1) as usize
                || (linear && n > (self.max_cluster - first + 1) as usize)
            {
                return Err(Error::Layout);
            }
        }
        let mut entry = Entry::file(name, folder, size, first);
        entry.linear = linear;
        entry.initialized = valid;
        Ok(Some(entry))
    }
}
