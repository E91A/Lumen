mod chain;
mod names;
pub mod write;

use super::{
    files::{u16_at, u32_at, Block, Directory, Entry, Kind, Name, Reader, MAX_FILE},
    partitions::Range,
    Error, Result, SECTOR,
};
use chain::Chain;
use names::Names;

fn decode(name: Name, raw: &[u8]) -> Option<Entry> {
    let directory = raw[11] & 0x10 != 0;
    let size = u32_at(raw, 28) as usize;
    if directory && size != 0 {
        return None;
    }
    let cluster = u32::from(u16_at(raw, 26)) | (u32::from(u16_at(raw, 20)) << 16);
    Some(Entry::file(name, directory, size, cluster))
}

#[derive(Clone, Copy)]
pub struct Volume {
    range: Range,
    fat: u64,
    fat_len: u64,
    copies: u8,
    base: u64,
    sectors_per_cluster: u64,
    max_cluster: u32,
    root: u32,
    pub label: Name,
}

impl Volume {
    pub(super) fn mount(range: Range, sector: &Block) -> Result<Self> {
        let b = *sector;
        let sector_count = u64::from(u32_at(&b, 32));
        let spc = u64::from(b[13]);
        let reserved = u64::from(u16_at(&b, 14));
        let copies = b[16];
        let fat_len = u64::from(u32_at(&b, 36));
        let root = u32_at(&b, 44);
        if !matches!(b[0], 0xe9 | 0xeb)
            || b[510..] != [0x55, 0xaa]
            || u16_at(&b, 11) != SECTOR as u16
            || !spc.is_power_of_two()
            || spc > 128
            || reserved == 0
            || !matches!(copies, 1 | 2)
            || u16_at(&b, 17) != 0
            || u16_at(&b, 19) != 0
            || u16_at(&b, 22) != 0
            || u16_at(&b, 42) != 0
            || u16_at(&b, 40) & 0x80 != 0
            || sector_count > range.len
            || fat_len == 0
        {
            return Err(Error::Layout);
        }
        let offset = reserved + fat_len * u64::from(copies);
        let clusters = sector_count.checked_sub(offset).ok_or(Error::Layout)? / spc;
        if !(65525..=0x0fff_ffee).contains(&clusters)
            || clusters + 2 > fat_len * 128
            || !(2..=clusters as u32 + 1).contains(&root)
        {
            return Err(Error::Layout);
        }
        let mut label = Name::new();
        if b[66] == 0x29
            && b[71..82]
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-'))
        {
            let s = core::str::from_utf8(&b[71..82]).unwrap_or_default().trim();
            if !s.eq_ignore_ascii_case("NO NAME") {
                label = Name::from_str_lossy(s);
            }
        }
        Ok(Self {
            range,
            fat: range.start + reserved,
            fat_len,
            copies,
            base: range.start + offset,
            sectors_per_cluster: spc,
            max_cluster: clusters as u32 + 1,
            root,
            label,
        })
    }

    fn location(&self, cluster: u32) -> Result<u64> {
        if !(2..=self.max_cluster).contains(&cluster) {
            return Err(Error::Layout);
        }
        let lba = self.base + u64::from(cluster - 2) * self.sectors_per_cluster;
        if lba > self.range.start + self.range.len - self.sectors_per_cluster {
            return Err(Error::Layout);
        }
        Ok(lba)
    }

    pub fn read_dir(&self, d: &mut impl Reader, folder: Option<Entry>) -> Result<Directory> {
        let mut cluster = match folder {
            None => self.root,
            Some(e) if e.kind == Kind::Folder => e.cluster,
            Some(_) => return Err(Error::Layout),
        };
        let mut out = Directory::default();
        let mut names = Names::default();
        let mut chain = Chain::new(self);
        let mut seen = [0u32; 256];
        let mut remaining = 256;
        for i in 0..seen.len() {
            if seen[..i].contains(&cluster) {
                return Err(Error::Layout);
            }
            seen[i] = cluster;
            let lba = self.location(cluster)?;
            let next = chain.next(d, cluster)?;
            for page in 0..self.sectors_per_cluster {
                if remaining == 0 {
                    out.truncated = true;
                    return Ok(out);
                }
                remaining -= 1;
                let mut sector = [0; SECTOR];
                d.read(lba + page, &mut sector)?;
                for raw in sector.chunks_exact(32) {
                    match raw[0] {
                        0 => return Ok(out),
                        0xe5 => {
                            names.reset();
                            continue;
                        }
                        _ => (),
                    }
                    if raw[11] == 0x0f {
                        names.append(raw);
                        continue;
                    }

                    let name = names.take(raw);
                    if raw[11] & 0xce != 0 || raw[0] == b'.' {
                        continue;
                    }
                    let Some(entry) = name.and_then(|n| decode(n, raw)) else {
                        continue;
                    };
                    if (entry.size > 0 || entry.kind.container())
                        && self.location(entry.cluster).is_err()
                    {
                        continue;
                    }
                    if !out.push(entry) {
                        return Ok(out);
                    }
                }
            }
            let Some(more) = next else {
                return Ok(out);
            };
            cluster = more;
        }
        out.truncated = true;
        Ok(out)
    }
}
