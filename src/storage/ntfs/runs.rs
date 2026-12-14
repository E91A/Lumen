use super::{u16_at, u64_at, Error, Reader, Result, Volume, SECTOR};
use crate::storage::CHUNK;

const LIMIT: usize = 64;

#[derive(Clone, Copy, Default)]
struct Extent {
    lcn: u64,
    clusters: u64,
}

pub(super) struct Runs {
    ranges: [Extent; LIMIT],
    count: usize,
    pub length: u64,
    valid: u64,
}

fn number(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .rev()
        .fold(0, |n, &byte| (n << 8) | u64::from(byte))
}

impl Runs {
    pub fn parse(v: &Volume, raw: &[u8], start: usize) -> Result<Self> {
        if raw.len() < 64
            || start < 64
            || start >= raw.len()
            || u64_at(raw, 16) != 0
            || u16_at(raw, 12) != 0
            || u16_at(raw, 34) != 0
        {
            return Err(Error::Unsupported);
        }
        let allocated = u64_at(raw, 40);
        let mut runs = Self {
            ranges: [Extent::default(); LIMIT],
            count: 0,
            length: u64_at(raw, 48),
            valid: u64_at(raw, 56),
        };
        if runs.valid > runs.length || runs.length > allocated {
            return Err(Error::Layout);
        }
        let mut pos = start;
        let mut previous = 0u64;
        let mut total = 0u64;
        loop {
            let tag = *raw.get(pos).ok_or(Error::Layout)?;
            if tag == 0 {
                break;
            }
            pos += 1;
            let (len, off) = ((tag & 15) as usize, (tag >> 4) as usize);
            if !(1..=8).contains(&len) || !(1..=8).contains(&off) || pos + len + off > raw.len() {
                return Err(Error::Layout);
            }
            let clusters = number(&raw[pos..pos + len]);
            let delta = number(&raw[pos + len..pos + len + off]);
            let shift = 64 - off * 8;
            let signed = ((delta << shift) as i64) >> shift;
            let lcn = previous.checked_add_signed(signed).ok_or(Error::Layout)?;
            pos += len + off;
            if lcn == 0 || clusters == 0 || clusters > v.clusters || lcn > v.clusters - clusters {
                return Err(Error::Layout);
            }
            if runs.ranges[..runs.count]
                .iter()
                .any(|e| e.lcn < lcn + clusters && lcn < e.lcn + e.clusters)
            {
                return Err(Error::Layout);
            }
            let slot = runs.ranges.get_mut(runs.count).ok_or(Error::Unsupported)?;
            *slot = Extent { lcn, clusters };
            runs.count += 1;
            total = total.checked_add(clusters).ok_or(Error::Layout)?;
            previous = lcn;
        }
        if total == 0
            || total - 1 != u64_at(raw, 24)
            || total.checked_mul(v.cluster_bytes()) != Some(allocated)
        {
            return Err(Error::Layout);
        }
        Ok(runs)
    }

    pub fn first(&self) -> u64 {
        self.ranges[0].lcn
    }

    pub fn read(&self, d: &mut impl Reader, v: &Volume, offset: u64, out: &mut [u8]) -> Result<()> {
        let end = offset.checked_add(out.len() as u64).ok_or(Error::Size)?;
        if end > self.length {
            return Err(Error::Size);
        }
        let initialized = end.min(self.valid).saturating_sub(offset) as usize;
        let (mut output, unused) = out.split_at_mut(initialized);
        unused.fill(0);
        let mut skip = offset;
        for run in &self.ranges[..self.count] {
            if output.is_empty() {
                break;
            }
            let span = run.clusters * v.cluster_bytes();
            if skip >= span {
                skip -= span;
                continue;
            }
            let n = (span - skip).min(output.len() as u64) as usize;
            let (part, rest) = output.split_at_mut(n);
            read_range(d, v.lba(run.lcn)?, skip, part)?;
            skip = 0;
            output = rest;
        }
        if !output.is_empty() {
            return Err(Error::Layout);
        }
        Ok(())
    }
}

fn read_range(d: &mut impl Reader, base: u64, mut offset: u64, mut out: &mut [u8]) -> Result<()> {
    while !out.is_empty() {
        let lba = base + offset / SECTOR as u64;
        let begin = (offset % SECTOR as u64) as usize;
        let n = if begin == 0 && out.len() >= SECTOR {
            let size = out.len().min(CHUNK) / SECTOR * SECTOR;
            d.read(lba, &mut out[..size])?;
            size
        } else {
            let mut page = [0; SECTOR];
            d.read(lba, &mut page)?;
            let n = (SECTOR - begin).min(out.len());
            out[..n].copy_from_slice(&page[begin..begin + n]);
            n
        };
        offset += n as u64;
        out = &mut out[n..];
    }
    Ok(())
}
