mod index;
mod record;
mod runs;
#[cfg(test)]
mod tests;

use super::{
    files::{u16_at, u32_at, u64_at, utf16, Block, Directory, Entry, Kind, Name, Reader, MAX_FILE},
    partitions::Range,
    Error, Result, SECTOR,
};
use record::{Record, DATA};
use runs::Runs;

const MAX_RECORD: usize = 4096;
const MAX_INDEX: usize = 16384;
const ROOT: u32 = 5;

#[derive(Clone, Copy)]
pub(super) struct Volume {
    start: u64,
    clusters: u64,
    sectors_per_cluster: u64,
    mft: u64,
    record_size: usize,
    index_size: usize,
    pub label: Name,
}

fn block_size(encoded: u8, cluster: u64, limit: usize) -> Result<usize> {
    let bytes = match encoded as i8 {
        n if n > 0 => cluster * n as u64,
        -16..=-9 => 1u64 << (-(encoded as i8)),
        _ => return Err(Error::Layout),
    };
    if !bytes.is_power_of_two() || !(512..=limit as u64).contains(&bytes) {
        return Err(Error::Unsupported);
    }
    Ok(bytes as usize)
}

impl Volume {
    pub fn mount(d: &mut impl Reader, range: Range, b: &Block) -> Result<Self> {
        let spc = u64::from(b[13]);
        let sectors = u64_at(b, 40);
        let mft = u64_at(b, 48);
        let blank_boot = b[..3] == [0; 3] && b[84..].iter().all(|&b| b == 0);
        if &b[3..11] != b"NTFS    "
            || (!blank_boot && b[510..] != [0x55, 0xaa])
            || u16_at(b, 11) != SECTOR as u16
            || !spc.is_power_of_two()
            || spc > 128
            || sectors < 2048
            || sectors > range.len
            || sectors > u64::MAX / SECTOR as u64
            || mft == 0
            || mft >= sectors / spc
            || b[14..21] != [0; 7]
            || u16_at(b, 22) != 0
            || u32_at(b, 32) != 0
        {
            return Err(Error::Layout);
        }
        let bytes = spc * SECTOR as u64;
        let mut v = Self {
            start: range.start,
            clusters: sectors / spc,
            sectors_per_cluster: spc,
            mft,
            record_size: block_size(b[64], bytes, MAX_RECORD)?,
            index_size: block_size(b[68], bytes, MAX_INDEX)?,
            label: Name::new(),
        };
        let table = v.table(d)?;
        let mut buffer = [0; MAX_RECORD];
        let volume = v.record(d, &table, 3, None, &mut buffer)?;
        let info = volume.require(0x70, b"")?.resident()?;
        if info.len() < 12 || info[8] != 3 || info[9] > 1 || u16_at(info, 10) & 0xc007 != 0 {
            return Err(Error::Unsupported);
        }
        if let Some(label) = volume.attribute(0x60, b"")? {
            let bytes = label.resident()?;
            if bytes.len().is_multiple_of(2) && bytes.len() <= 256 {
                v.label = utf16(bytes.chunks_exact(2).map(|p| u16_at(p, 0))).unwrap_or_default();
            }
        }
        if !v.record(d, &table, ROOT, None, &mut buffer)?.directory() {
            return Err(Error::Layout);
        }
        Ok(v)
    }

    fn cluster_bytes(&self) -> u64 {
        self.sectors_per_cluster * SECTOR as u64
    }

    fn lba(&self, lcn: u64) -> Result<u64> {
        if lcn >= self.clusters {
            return Err(Error::Layout);
        }
        Ok(self.start + lcn * self.sectors_per_cluster)
    }

    fn table(&self, d: &mut impl Reader) -> Result<Runs> {
        let mut buffer = [0; MAX_RECORD];
        let first = &mut buffer[..self.record_size];
        if (self.clusters - self.mft) * self.cluster_bytes() < self.record_size as u64 {
            return Err(Error::Layout);
        }
        d.read(self.lba(self.mft)?, first)?;
        let record = Record::parse(first, 0, None)?;
        let table = record.require(DATA, b"")?.runs(self)?;
        if table.first() != self.mft || !table.length.is_multiple_of(self.record_size as u64) {
            return Err(Error::Verification);
        }
        Ok(table)
    }

    fn record<'a>(
        &self,
        d: &mut impl Reader,
        table: &Runs,
        number: u32,
        sequence: Option<u16>,
        buffer: &'a mut [u8; MAX_RECORD],
    ) -> Result<Record<'a>> {
        let record = &mut buffer[..self.record_size];
        table.read(d, self, u64::from(number) * self.record_size as u64, record)?;
        Record::parse(record, number, sequence)
    }

    fn reopen<'a>(
        &self,
        d: &mut impl Reader,
        table: &Runs,
        entry: Entry,
        buffer: &'a mut [u8; MAX_RECORD],
    ) -> Result<Record<'a>> {
        if entry.cluster < 16 {
            return Err(Error::Layout);
        }
        let record = self.record(d, table, entry.cluster, Some(entry.sequence), buffer)?;
        record.verify_name(entry.parent, entry.name.as_str())?;
        if record.directory() != (entry.kind == Kind::Folder) {
            return Err(Error::Verification);
        }
        Ok(record)
    }

    pub fn read_file(&self, d: &mut impl Reader, entry: Entry, out: &mut [u8]) -> Result<()> {
        if entry.kind.container() || out.len() != entry.size || entry.size > MAX_FILE {
            return Err(Error::Size);
        }
        let table = self.table(d)?;
        let mut buffer = [0; MAX_RECORD];
        let record = self.reopen(d, &table, entry, &mut buffer)?;
        let data = record.require(DATA, b"")?;
        if data.inline() {
            let bytes = data.resident()?;
            if bytes.len() != out.len() {
                return Err(Error::Verification);
            }
            out.copy_from_slice(bytes);
            Ok(())
        } else {
            let runs = data.runs(self)?;
            if runs.length != out.len() as u64 {
                return Err(Error::Verification);
            }
            runs.read(d, self, 0, out)
        }
    }
}
