use super::{
    checksum, stream::Stream, u16_at, u32_at, u64_at, utf16, Error, Reader, Result, Volume, SECTOR,
};

#[derive(Clone, Copy)]
struct Metadata {
    first: u32,
    bytes: usize,
    sum: u32,
}
impl Metadata {
    fn parse(row: &[u8]) -> Self {
        Self {
            first: u32_at(row, 20),
            bytes: u64_at(row, 24) as usize,
            sum: u32_at(row, 4),
        }
    }
}

impl Volume {
    pub(super) fn load_system(&mut self, d: &mut impl Reader) -> Result<()> {
        let mut bitmap = None;
        let mut upper = None;
        let mut label = None;
        self.records(d, None, |row| {
            match row[0] {
                0x81 if bitmap.is_none() && row[1] == 0 => bitmap = Some(Metadata::parse(row)),
                0x82 if upper.is_none() => upper = Some(Metadata::parse(row)),
                0x83 if label.is_none() && row[1] <= 11 => {
                    label = Some(
                        utf16((0..row[1] as usize).map(|i| u16_at(row, 2 + 2 * i)))
                            .unwrap_or_default(),
                    );
                }
                0x85 => (),

                n if n & 0xe0 == 0x80 => return Err(Error::Unsupported),
                _ => (),
            }
            Ok(true)
        })?;
        let bits = bitmap.ok_or(Error::Layout)?;
        let table = upper.ok_or(Error::Layout)?;
        self.label = label.unwrap_or_default();
        let count = bits.bytes.div_ceil(self.cluster_bytes());
        if bits.bytes != (self.max_cluster as usize - 1).div_ceil(8)
            || count > 16384
            || !(2..=131072).contains(&table.bytes)
            || !table.bytes.is_multiple_of(2)
            || bits.first == self.root
            || table.first == self.root
        {
            return Err(Error::Layout);
        }
        let mut chain = Stream::new(self, bits.first, Some(bits.bytes), false)?;
        for i in 0..count {
            let cluster = chain.next(d)?.ok_or(Error::Layout)?;
            if Some(cluster) != bits.first.checked_add(i as u32)
                || cluster == table.first
                || cluster == self.root
            {
                return Err(Error::Unsupported);
            }
        }
        self.bitmap = Some(self.location(bits.first)?);

        let mut check = Stream::new(self, bits.first, Some(bits.bytes), true)?;
        while check.next(d)?.is_some() {}
        Stream::new(self, self.root, None, false)?.next(d)?;
        self.check_upcase(d, table)
    }

    fn check_upcase(&self, d: &mut impl Reader, table: Metadata) -> Result<()> {
        let mut chain = Stream::new(self, table.first, Some(table.bytes), false)?;
        let mut remaining = table.bytes;
        let mut sum = 0;
        while let Some(cluster) = chain.next(d)? {
            let lba = self.location(cluster)?;
            for page in 0..self.sectors_per_cluster {
                let mut sector = [0; SECTOR];
                d.read(lba + page, &mut sector)?;
                let n = remaining.min(SECTOR);
                sum = sector[..n].iter().copied().fold(sum, checksum);
                remaining -= n;
                if remaining == 0 {
                    break;
                }
            }
        }
        if remaining != 0 || sum != table.sum {
            return Err(Error::Verification);
        }
        Ok(())
    }
}
