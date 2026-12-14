mod directory;
mod stream;
mod system;

use super::{
    files::{u16_at, u32_at, u64_at, utf16, Block, Directory, Entry, Kind, Name, Reader, MAX_FILE},
    partitions::Range,
    Error, Result, SECTOR,
};

#[derive(Clone, Copy)]
pub(super) struct Volume {
    fat: u64,
    heap: u64,
    sectors_per_cluster: u64,
    max_cluster: u32,
    root: u32,
    bitmap: Option<u64>,
    pub label: Name,
}

fn checksum(previous: u32, byte: u8) -> u32 {
    previous.rotate_right(1).wrapping_add(u32::from(byte))
}

fn verify_region(d: &mut impl Reader, lba: u64, sector: &Block) -> Result<()> {
    let mut sum = 0;
    for (pos, &byte) in sector.iter().enumerate() {
        if !matches!(pos, 106 | 107 | 112) {
            sum = checksum(sum, byte);
        }
    }
    let mut block = [0; SECTOR];
    for page in 1..11 {
        d.read(lba + page, &mut block)?;
        if page <= 8 && u32_at(&block, 508) != 0xaa55_0000 {
            return Err(Error::Layout);
        }
        sum = block.into_iter().fold(sum, checksum);
    }
    d.read(lba + 11, &mut block)?;
    if block.chunks_exact(4).any(|word| u32_at(word, 0) != sum) {
        return Err(Error::Verification);
    }
    Ok(())
}

impl Volume {
    pub(super) fn mount(d: &mut impl Reader, range: Range, b: &Block) -> Result<Self> {
        if range.len < 2048
            || &b[..11] != b"\xeb\x76\x90EXFAT   "
            || b[11..64] != [0; 53]
            || b[510..] != [0x55, 0xaa]
            || b[108] != 9
            || b[109] > 16
            || b[110] != 1
            || u16_at(b, 104) != 0x100
            || u16_at(b, 106) & 7 != 0
            || !matches!(b[112], 0..=100 | 255)
        {
            return Err(Error::Layout);
        }
        verify_region(d, range.start, b)?;
        let mut backup = [0; SECTOR];
        d.read(range.start + 12, &mut backup)?;
        if backup[..106] != b[..106] || backup[108..112] != b[108..112] || backup[510..] != b[510..]
        {
            return Err(Error::Verification);
        }
        verify_region(d, range.start + 12, &backup)?;
        let sectors = u64_at(b, 72);
        let fat = u64::from(u32_at(b, 80));
        let fat_len = u64::from(u32_at(b, 84));
        let heap = u64::from(u32_at(b, 88));
        let clusters = u64::from(u32_at(b, 92));
        let root = u32_at(b, 96);
        let spc = 1u64 << b[109];
        if u64_at(b, 64) != 0 && u64_at(b, 64) != range.start {
            return Err(Error::Layout);
        }
        if !(2048..=range.len).contains(&sectors)
            || fat < 24
            || fat_len * 128 < clusters + 2
            || heap < fat + fat_len
            || heap >= sectors
            || clusters == 0
            || clusters != ((sectors - heap) / spc).min(0xffff_fff5)
            || !(2..=clusters as u32 + 1).contains(&root)
        {
            return Err(Error::Layout);
        }
        let mut v = Self {
            fat: range.start + fat,
            heap: range.start + heap,
            sectors_per_cluster: spc,
            max_cluster: clusters as u32 + 1,
            root,
            bitmap: None,
            label: Name::new(),
        };
        v.load_system(d)?;
        Ok(v)
    }

    fn location(&self, cluster: u32) -> Result<u64> {
        if !(2..=self.max_cluster).contains(&cluster) {
            return Err(Error::Layout);
        }
        Ok(self.heap + u64::from(cluster - 2) * self.sectors_per_cluster)
    }

    fn cluster_bytes(&self) -> usize {
        self.sectors_per_cluster as usize * SECTOR
    }
}
