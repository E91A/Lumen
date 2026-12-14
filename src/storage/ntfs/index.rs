use super::{
    record::{self, DATA, FILE_NAME, INDEX_NAME, UNAVAILABLE},
    u16_at, u32_at, u64_at, utf16, Directory, Entry, Error, Kind, Reader, Record, Result, Runs,
    Volume, MAX_INDEX, MAX_RECORD, ROOT, SECTOR,
};

const NODES: usize = 32;
const MAX_KEYS: usize = 512;
const INDEX_ROOT: u32 = 0x90;
const INDEX_ALLOCATION: u32 = 0xa0;
const BITMAP: u32 = 0xb0;

#[derive(Default)]
struct Walk {
    queue: [u64; NODES],
    count: usize,
    keys: usize,
    dir: Directory,
}

impl Walk {
    fn node(
        &mut self,
        bytes: &[u8],
        min: usize,
        mut visit: impl FnMut(&[u8]) -> Result<Option<Entry>>,
    ) -> Result<()> {
        if bytes.len() < 16 {
            return Err(Error::Layout);
        }
        let start = u32_at(bytes, 0) as usize;
        let used = u32_at(bytes, 4) as usize;
        let allocated = u32_at(bytes, 8) as usize;
        let branch = bytes[12] != 0;
        if bytes[12] > 1
            || start < min
            || !start.is_multiple_of(8)
            || used < start + 16
            || used > allocated
            || allocated > bytes.len()
        {
            return Err(Error::Layout);
        }
        let mut rest = &bytes[start..used];
        while rest.len() >= 16 {
            let length = u16_at(rest, 8) as usize;
            let key = u16_at(rest, 10) as usize;
            let flags = u16_at(rest, 12);
            let last = flags & 2 != 0;
            let child = flags & 1 != 0;
            if flags > 3
                || child != branch
                || length > rest.len()
                || !length.is_multiple_of(8)
                || length < 16 + key + usize::from(child) * 8
                || last != (key == 0)
            {
                return Err(Error::Layout);
            }
            if child {
                let next = u64_at(rest, length - 8);
                if self.queue[..self.count].contains(&next) {
                    return Err(Error::Layout);
                }
                if self.count == NODES {
                    self.dir.truncated = true;
                    return Ok(());
                }
                self.queue[self.count] = next;
                self.count += 1;
            }
            if last {
                return Ok(());
            }
            if self.keys == MAX_KEYS {
                self.dir.truncated = true;
                return Ok(());
            }
            self.keys += 1;
            if let Some(item) = visit(&rest[..16 + key])? {
                if !self.dir.push(item) {
                    return Ok(());
                }
            }
            rest = &rest[length..];
        }
        Err(Error::Layout)
    }
}

impl Volume {
    fn item(
        &self,
        d: &mut impl Reader,
        table: &Runs,
        parent: u64,
        entry: &[u8],
    ) -> Result<Option<Entry>> {
        let reference = u64_at(entry, 0);
        let id = reference & 0xffff_ffff_ffff;
        let seq = (reference >> 48) as u16;
        let key = &entry[16..];
        if key.len() < 66 || 66 + key[64] as usize * 2 != key.len() {
            return Err(Error::Layout);
        }
        if !(16..=u32::MAX as u64).contains(&id)
            || seq == 0
            || !matches!(key[65], 0 | 1 | 3)
            || u64_at(key, 0) != parent
            || u32_at(key, 56) & UNAVAILABLE != 0
        {
            return Ok(None);
        }
        let Some(name) = utf16(key[66..].chunks_exact(2).map(|p| u16_at(p, 0))) else {
            return Ok(None);
        };
        let mut buffer = [0; MAX_RECORD];
        let record = self.record(d, table, id as u32, Some(seq), &mut buffer)?;
        if let Err(e) = record.verify_name(parent, name.as_str()) {
            return if e == Error::Unsupported {
                Ok(None)
            } else {
                Err(e)
            };
        }
        let size = if record.directory() {
            0
        } else {
            let Some(data) = record.attribute(DATA, b"")? else {
                return Ok(None);
            };
            match data.length(self) {
                Ok(length) => usize::try_from(length).map_err(|_| Error::Size)?,
                Err(Error::Unsupported) => return Ok(None),
                Err(e) => return Err(e),
            }
        };
        let mut result = Entry::file(name, record.directory(), size, id as u32);
        result.sequence = seq;
        result.parent = parent;
        Ok(Some(result))
    }

    pub fn read_dir(&self, d: &mut impl Reader, folder: Option<Entry>) -> Result<Directory> {
        let table = self.table(d)?;
        let mut buffer = [0; MAX_RECORD];
        let (number, directory) = match folder {
            Some(e) if e.kind == Kind::Folder => {
                (e.cluster, self.reopen(d, &table, e, &mut buffer)?)
            }
            Some(_) => return Err(Error::Layout),
            None => (ROOT, self.record(d, &table, ROOT, None, &mut buffer)?),
        };
        if !directory.directory() {
            return Err(Error::Layout);
        }
        let parent = u64::from(number) | (u64::from(directory.sequence()) << 48);
        let root = directory.require(INDEX_ROOT, INDEX_NAME)?.resident()?;
        if root.len() < 32
            || u32_at(root, 0) != FILE_NAME
            || u32_at(root, 4) != 1
            || u32_at(root, 8) as usize != self.index_size
        {
            return Err(Error::Layout);
        }
        let mut walk = Walk::default();
        walk.node(&root[16..], 16, |e| self.item(d, &table, parent, e))?;
        if walk.count > 0 && !walk.dir.truncated {
            self.branches(d, &table, parent, &directory, &mut walk)?;
        }
        walk.dir.alphabetical();
        Ok(walk.dir)
    }

    fn branches(
        &self,
        d: &mut impl Reader,
        table: &Runs,
        parent: u64,
        directory: &Record<'_>,
        walk: &mut Walk,
    ) -> Result<()> {
        let index = directory
            .require(INDEX_ALLOCATION, INDEX_NAME)?
            .runs(self)?;
        let bits = directory.require(BITMAP, INDEX_NAME)?;
        let external = if bits.inline() {
            None
        } else {
            Some(bits.runs(self)?)
        };
        let scale = if self.cluster_bytes() <= self.index_size as u64 {
            self.cluster_bytes()
        } else {
            SECTOR as u64
        };
        let mut buffer = [0; MAX_INDEX];
        let page = &mut buffer[..self.index_size];
        let mut n = 0;
        while n < walk.count && !walk.dir.truncated {
            let vcn = walk.queue[n];
            n += 1;
            let offset = vcn.checked_mul(scale).ok_or(Error::Layout)?;
            if !offset.is_multiple_of(self.index_size as u64) {
                return Err(Error::Layout);
            }
            let bit = offset / self.index_size as u64;
            let byte = if let Some(source) = &external {
                let mut value = [0];
                source.read(d, self, bit / 8, &mut value)?;
                value[0]
            } else {
                *bits
                    .resident()?
                    .get((bit / 8) as usize)
                    .ok_or(Error::Layout)?
            };
            if byte & (1 << (bit % 8)) == 0 {
                return Err(Error::Verification);
            }
            index.read(d, self, offset, page)?;
            let end = record::restore(page, b"INDX", 40)?;
            if u64_at(page, 16) != vcn {
                return Err(Error::Verification);
            }
            walk.node(&page[24..], end - 24, |e| self.item(d, table, parent, e))?;
        }
        Ok(())
    }
}
