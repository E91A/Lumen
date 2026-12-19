use super::{has_signature, u16_le, u32_le, BlockRead, Partition, Record, SECTOR};

const ENTRIES_PER_SECTOR: u32 = SECTOR as u32 / 4;
const MAX_DIR_CLUSTERS: usize = 256;
const FAT_WINDOW_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Fat32 {
    pub part_lba: u64,
    pub fat_lba: u64,
    pub fat_sectors: u64,
    pub data_lba: u64,
    pub sectors_per_cluster: u64,
    pub root_cluster: u32,
    pub max_cluster: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct FatEntry {
    pub cluster: u32,
    pub size: usize,
    pub is_dir: bool,
}

fn to_83(component: &str) -> Option<[u8; 11]> {
    let mut out = [b' '; 11];
    let (base, ext) = match component.split_once('.') {
        Some((b, e)) => (b, e),
        None => (component, ""),
    };
    if base.is_empty() || base.len() > 8 || ext.len() > 3 {
        return None;
    }
    for (i, b) in base.bytes().enumerate() {
        out[i] = b.to_ascii_uppercase();
    }
    for (i, b) in ext.bytes().enumerate() {
        out[8 + i] = b.to_ascii_uppercase();
    }
    Some(out)
}

impl Fat32 {
    pub fn mount(dev: &mut impl BlockRead, part_lba: u64) -> Option<Self> {
        Self::mount_at(dev, part_lba, u64::MAX)
    }

    pub fn mount_partition(dev: &mut impl BlockRead, part: &Partition) -> Option<Self> {
        Self::mount_at(dev, part.start_lba, part.sectors)
    }

    fn mount_at(dev: &mut impl BlockRead, part_lba: u64, sectors: u64) -> Option<Self> {
        let mut bpb = [0; SECTOR];
        if !dev.read_sectors(part_lba, &mut bpb) {
            return None;
        }
        Self::from_bpb(&bpb, part_lba, sectors)
    }

    pub(super) fn from_bpb(bpb: &[u8; SECTOR], part_lba: u64, sectors: u64) -> Option<Self> {
        if !has_signature(bpb) || u16_le(bpb, 11) != SECTOR as u16 {
            return None;
        }
        let spc = u64::from(bpb[13]);
        let reserved = u64::from(u16_le(bpb, 14));
        let fats = u64::from(bpb[16]);
        let total = u64::from(u32_le(bpb, 32));
        let fat_sectors = u64::from(u32_le(bpb, 36));
        let flags = u16_le(bpb, 40);
        let active = if flags & 0x80 == 0 {
            0
        } else {
            u64::from(flags & 0xf)
        };
        let root_cluster = u32_le(bpb, 44);
        if !spc.is_power_of_two()
            || spc > 128
            || reserved == 0
            || !(1..=2).contains(&fats)
            || active >= fats
            || fat_sectors == 0
            || u16_le(bpb, 17) != 0
            || u16_le(bpb, 22) != 0
            || total > sectors
            || part_lba.checked_add(total).is_none()
        {
            return None;
        }
        let offset = reserved + fats * fat_sectors;
        let clusters = total.checked_sub(offset)? / spc;
        if !(65525..=0x0fff_ffee).contains(&clusters)
            || clusters + 2 > fat_sectors * u64::from(ENTRIES_PER_SECTOR)
            || !(2..=clusters as u32 + 1).contains(&root_cluster)
        {
            return None;
        }

        Some(Self {
            part_lba,
            fat_lba: part_lba + reserved + active * fat_sectors,
            fat_sectors,
            data_lba: part_lba + offset,
            sectors_per_cluster: spc,
            root_cluster,
            max_cluster: clusters as u32 + 1,
        })
    }

    fn cluster_lba(&self, cluster: u32) -> Option<u64> {
        if !(2..=self.max_cluster).contains(&cluster) {
            return None;
        }
        Some(self.data_lba + u64::from(cluster - 2) * self.sectors_per_cluster)
    }

    fn find_in_dir(
        &self,
        dev: &mut impl BlockRead,
        mut cluster: u32,
        name: &[u8; 11],
    ) -> Option<FatEntry> {
        let mut cache = FatWindow::<SECTOR>::new();
        let mut chain = CycleGuard::default();
        let mut sector = [0; SECTOR];
        for _ in 0..MAX_DIR_CLUSTERS {
            chain.visit(cluster)?;
            let base = self.cluster_lba(cluster)?;
            for s in 0..self.sectors_per_cluster {
                if !dev.read_sectors(base + s, &mut sector) {
                    return None;
                }
                for entry in sector.chunks_exact(32) {
                    if entry[0] == 0 {
                        return None;
                    }
                    if entry[0] == 0xe5 || entry[11] & 0x08 != 0 || &entry[..11] != name {
                        continue;
                    }
                    return Some(FatEntry {
                        cluster: u32::from(u16_le(entry, 26))
                            | (u32::from(u16_le(entry, 20)) << 16),
                        size: u32_le(entry, 28) as usize,
                        is_dir: entry[11] & 0x10 != 0,
                    });
                }
            }
            cluster = cache.next(self, dev, cluster, 1)??;
        }
        None
    }

    pub fn lookup(&self, dev: &mut impl BlockRead, path: &str) -> Option<FatEntry> {
        let mut parts = path.split(['\\', '/']).filter(|p| !p.is_empty());
        let mut entry = self.find_in_dir(dev, self.root_cluster, &to_83(parts.next()?)?)?;
        for component in parts {
            if !entry.is_dir {
                return None;
            }
            entry = self.find_in_dir(dev, entry.cluster, &to_83(component)?)?;
        }
        Some(entry)
    }

    pub fn read_file(
        &self,
        dev: &mut impl BlockRead,
        entry: FatEntry,
        out: &mut [u8],
    ) -> Option<usize> {
        self.read_prefix(dev, entry, out.get_mut(..entry.size)?)
    }

    pub fn read_prefix(
        &self,
        dev: &mut impl BlockRead,
        entry: FatEntry,
        out: &mut [u8],
    ) -> Option<usize> {
        if entry.is_dir {
            return None;
        }
        let bytes = entry.size.min(out.len());
        if bytes == 0 {
            return Some(0);
        }
        let cluster_bytes = self.sectors_per_cluster as usize * SECTOR;
        let file_clusters = entry.size.div_ceil(cluster_bytes);
        if file_clusters > (self.max_cluster - 1) as usize {
            return None;
        }
        let mut remaining = bytes.div_ceil(cluster_bytes);
        let expect_eof = remaining == file_clusters;
        let mut cluster = entry.cluster;
        let mut offset = 0;
        let mut chain = CycleGuard::default();
        let mut cache = FatWindow::<FAT_WINDOW_BYTES>::new();
        while remaining != 0 {
            chain.visit(cluster)?;
            let start = self.cluster_lba(cluster)?;
            let mut run = 0;
            loop {
                let next = cache.next(self, dev, cluster, remaining)?;
                run += 1;
                remaining -= 1;
                if remaining == 0 {
                    if expect_eof != next.is_none() {
                        return None;
                    }
                    break;
                }
                let previous = cluster;
                cluster = next?;
                if cluster != previous + 1 {
                    break;
                }
            }
            let end = if remaining == 0 {
                bytes
            } else {
                offset + run * cluster_bytes
            };
            read_run(dev, start, &mut out[offset..end])?;
            offset = end;
        }
        Some(bytes)
    }

    pub fn read_record(&self, dev: &mut impl BlockRead) -> Option<Record> {
        let entry = self
            .lookup(dev, r"\EFI\LUMEN\LUMEN.CFG")
            .or_else(|| self.lookup(dev, r"\LUMEN.CFG"))?;
        if entry.size != SECTOR {
            return None;
        }
        let mut buf = [0; SECTOR];
        self.read_file(dev, entry, &mut buf)?;
        Record::decode(&buf)
    }
}

fn read_run(dev: &mut impl BlockRead, lba: u64, out: &mut [u8]) -> Option<()> {
    let aligned = out.len() / SECTOR * SECTOR;
    let (whole, tail) = out.split_at_mut(aligned);
    if !whole.is_empty() && !dev.read_sectors(lba, whole) {
        return None;
    }
    if !tail.is_empty() {
        let mut sector = [0; SECTOR];
        if !dev.read_sectors(lba + (aligned / SECTOR) as u64, &mut sector) {
            return None;
        }
        tail.copy_from_slice(&sector[..tail.len()]);
    }
    Some(())
}

#[derive(Default)]
struct CycleGuard {
    anchor: u32,
    steps: u32,
}

impl CycleGuard {
    fn visit(&mut self, cluster: u32) -> Option<()> {
        if cluster == self.anchor {
            return None;
        }
        self.steps += 1;
        if self.steps.is_power_of_two() {
            self.anchor = cluster;
        }
        Some(())
    }
}

struct FatWindow<const N: usize> {
    first: u32,
    count: u32,
    data: [u8; N],
}

impl<const N: usize> FatWindow<N> {
    fn new() -> Self {
        Self {
            first: 0,
            count: 0,
            data: [0; N],
        }
    }

    fn next(
        &mut self,
        fat: &Fat32,
        dev: &mut impl BlockRead,
        cluster: u32,
        remaining: usize,
    ) -> Option<Option<u32>> {
        if cluster.wrapping_sub(self.first) >= self.count {
            let sector = u64::from(cluster / ENTRIES_PER_SECTOR);
            let available = fat.fat_sectors.checked_sub(sector)?;
            let sequential = self.count == 0 || cluster == self.first + self.count;
            let entries = if sequential { remaining.min(N / 4) } else { 1 };
            let index = (cluster % ENTRIES_PER_SECTOR) as usize;
            let wanted = (entries + index).div_ceil(ENTRIES_PER_SECTOR as usize);
            let sectors = wanted.min(N / SECTOR).min(available as usize);
            if sectors == 0
                || !dev.read_sectors(fat.fat_lba + sector, &mut self.data[..sectors * SECTOR])
            {
                return None;
            }
            self.first = cluster - index as u32;
            self.count = sectors as u32 * ENTRIES_PER_SECTOR;
        }
        let value = u32_le(&self.data, (cluster - self.first) as usize * 4) & 0x0fff_ffff;
        match value {
            0x0fff_fff8..=0x0fff_ffff => Some(None),
            n if (2..=fat.max_cluster).contains(&n) && n != cluster => Some(Some(n)),
            _ => None,
        }
    }
}
