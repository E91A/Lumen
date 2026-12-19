use crate::storage::{install::write_checked, put16, put32, Device, Error, Result, CHUNK, SECTOR};

const EOC: u32 = 0x0fff_ffff;
const ATTR_DIR: u8 = 0x10;
const ATTR_ARCHIVE: u8 = 0x20;
const DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;

fn u16_le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn u32_le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

#[derive(Clone, Copy, Debug)]
pub struct FatWriter {
    pub part_start: u64,
    pub part_sectors: u64,
    fat_lba: u64,
    fat_sectors: u64,
    copies: u8,
    data_lba: u64,
    spc: u64,
    max_cluster: u32,
    root: u32,
    fsinfo_lba: Option<u64>,
}

impl FatWriter {
    pub fn mount(d: &mut impl Device, part_start: u64, part_sectors: u64) -> Result<Self> {
        let mut bpb = [0u8; SECTOR];
        d.read(part_start, &mut bpb)?;
        let total = u64::from(u32_le(&bpb, 32));
        let spc = u64::from(bpb[13]);
        let reserved = u64::from(u16_le(&bpb, 14));
        let copies = bpb[16];
        let fat_sectors = u64::from(u32_le(&bpb, 36));
        let root = u32_le(&bpb, 44);
        if !matches!(bpb[0], 0xe9 | 0xeb)
            || bpb[510..] != [0x55, 0xaa]
            || u16_le(&bpb, 11) != SECTOR as u16
            || !spc.is_power_of_two()
            || spc > 128
            || reserved == 0
            || !matches!(copies, 1 | 2)
            || u16_le(&bpb, 17) != 0
            || u16_le(&bpb, 19) != 0
            || u16_le(&bpb, 22) != 0
            || u16_le(&bpb, 42) != 0
            || u16_le(&bpb, 40) & 0x80 != 0
            || total > part_sectors
            || fat_sectors == 0
        {
            return Err(Error::Layout);
        }
        let offset = reserved
            .checked_add(
                fat_sectors
                    .checked_mul(u64::from(copies))
                    .ok_or(Error::Layout)?,
            )
            .ok_or(Error::Layout)?;
        let clusters = total.checked_sub(offset).ok_or(Error::Layout)? / spc;
        if !(65525..=0x0fff_ffee).contains(&clusters)
            || clusters + 2 > fat_sectors * 128
            || !(2..=clusters as u32 + 1).contains(&root)
        {
            return Err(Error::Layout);
        }
        let fsinfo_rel = u64::from(u16_le(&bpb, 48));
        let fsinfo_lba =
            (fsinfo_rel > 0 && fsinfo_rel < reserved).then_some(part_start + fsinfo_rel);
        Ok(Self {
            part_start,
            part_sectors,
            fat_lba: part_start + reserved,
            fat_sectors,
            copies,
            data_lba: part_start + offset,
            spc,
            max_cluster: clusters as u32 + 1,
            root,
            fsinfo_lba,
        })
    }

    pub fn cluster_bytes(&self) -> usize {
        self.spc as usize * SECTOR
    }

    fn cluster_lba(&self, cluster: u32) -> Result<u64> {
        if !(2..=self.max_cluster).contains(&cluster) {
            return Err(Error::Layout);
        }
        let lba = self.data_lba + u64::from(cluster - 2) * self.spc;
        if lba + self.spc > self.part_start + self.part_sectors {
            return Err(Error::Layout);
        }
        Ok(lba)
    }

    fn read_fat_entry(&self, d: &mut impl Device, cluster: u32) -> Result<u32> {
        let sec = u64::from(cluster / 128);
        if sec >= self.fat_sectors {
            return Err(Error::Layout);
        }
        let mut buf = [0u8; SECTOR];
        d.read(self.fat_lba + sec, &mut buf)?;
        Ok(u32_le(&buf, (cluster % 128) as usize * 4) & 0x0fff_ffff)
    }

    fn write_fat_entry(
        &self,
        d: &mut impl Device,
        cluster: u32,
        value: u32,
        scratch: &mut [u8; CHUNK],
    ) -> Result<()> {
        let sec = u64::from(cluster / 128);
        if sec >= self.fat_sectors {
            return Err(Error::Layout);
        }
        let mut buf = [0u8; SECTOR];
        d.read(self.fat_lba + sec, &mut buf)?;
        let off = (cluster % 128) as usize * 4;
        let preserved = u32_le(&buf, off) & 0xf000_0000;
        put32(&mut buf, off, preserved | (value & 0x0fff_ffff));
        for copy in 0..u64::from(self.copies) {
            write_checked(
                d,
                self.fat_lba + copy * self.fat_sectors + sec,
                &buf,
                scratch,
            )?;
        }
        Ok(())
    }

    pub fn free_bytes(&self, d: &mut impl Device) -> Result<u64> {
        let mut buf = [0u8; CHUNK];
        let mut free_clusters = 0u64;
        let mut cluster = 0u32;
        let max = self.max_cluster;
        let mut sec = 0u64;
        while sec < self.fat_sectors && cluster <= max {
            let take = (self.fat_sectors - sec).min((CHUNK / SECTOR) as u64);
            let slice = &mut buf[..take as usize * SECTOR];
            d.read(self.fat_lba + sec, slice)?;
            for raw in slice.chunks_exact(4) {
                if cluster >= 2 && cluster <= max {
                    let val = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) & 0x0fff_ffff;
                    if val == 0 {
                        free_clusters += 1;
                    }
                }
                cluster = cluster.saturating_add(1);
            }
            sec += take;
        }
        Ok(free_clusters * self.spc * SECTOR as u64)
    }

    fn next_cluster(&self, d: &mut impl Device, cluster: u32) -> Result<Option<u32>> {
        let val = self.read_fat_entry(d, cluster)?;
        match val {
            0x0fff_fff8..=0x0fff_ffff => Ok(None),
            n if (2..=self.max_cluster).contains(&n) && n != cluster => Ok(Some(n)),
            _ => Err(Error::Layout),
        }
    }

    fn alloc_one(
        &self,
        d: &mut impl Device,
        hint: &mut u32,
        scratch: &mut [u8; CHUNK],
    ) -> Result<u32> {
        let mut buf = [0u8; CHUNK];
        let start_cluster = (*hint).clamp(2, self.max_cluster);
        let start_sec = u64::from(start_cluster / 128);
        let mut sec = start_sec;
        while sec < self.fat_sectors {
            let take = (self.fat_sectors - sec).min((CHUNK / SECTOR) as u64);
            let slice = &mut buf[..take as usize * SECTOR];
            d.read(self.fat_lba + sec, slice)?;
            for (idx, raw) in slice.chunks_exact(4).enumerate() {
                let c = (sec as u32) * 128 + idx as u32;
                if c < start_cluster {
                    continue;
                }
                if c > self.max_cluster {
                    return Err(Error::Size);
                }
                let val = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) & 0x0fff_ffff;
                if val == 0 {
                    self.write_fat_entry(d, c, EOC, scratch)?;
                    *hint = c.saturating_add(1);
                    return Ok(c);
                }
            }
            sec += take;
        }
        Err(Error::Size)
    }

    fn find_entry(
        &self,
        d: &mut impl Device,
        dir: u32,
        name83: &[u8; 11],
    ) -> Result<Option<(u64, usize, [u8; 32])>> {
        let mut cluster = dir;
        let mut sec = [0u8; SECTOR];
        for _ in 0..256 {
            let lba = self.cluster_lba(cluster)?;
            for s in 0..self.spc {
                d.read(lba + s, &mut sec)?;
                for (i, raw) in sec.chunks_exact(32).enumerate() {
                    if raw[0] == 0 {
                        return Ok(None);
                    }
                    if raw[0] == 0xe5 || raw[11] == 0x0f || (raw[11] & 0x08) != 0 {
                        continue;
                    }
                    if &raw[..11] == name83 {
                        let mut copy = [0u8; 32];
                        copy.copy_from_slice(raw);
                        return Ok(Some((lba + s, i * 32, copy)));
                    }
                }
            }
            let Some(next) = self.next_cluster(d, cluster)? else {
                return Ok(None);
            };
            cluster = next;
        }
        Ok(None)
    }

    fn insert_entry(
        &self,
        d: &mut impl Device,
        dir: u32,
        entry: &[u8; 32],
        hint: &mut u32,
        scratch: &mut [u8; CHUNK],
    ) -> Result<()> {
        let mut cluster = dir;
        let mut sec = [0u8; SECTOR];
        for _ in 0..256 {
            let lba = self.cluster_lba(cluster)?;
            for s in 0..self.spc {
                d.read(lba + s, &mut sec)?;
                for i in 0..(SECTOR / 32) {
                    let off = i * 32;
                    if sec[off] == 0 || sec[off] == 0xe5 {
                        sec[off..off + 32].copy_from_slice(entry);
                        write_checked(d, lba + s, &sec, scratch)?;
                        return Ok(());
                    }
                }
            }
            if let Some(next) = self.next_cluster(d, cluster)? {
                cluster = next;
            } else {
                // Grow directory by allocating a fresh zeroed cluster.
                let new_c = self.alloc_one(d, hint, scratch)?;
                let new_lba = self.cluster_lba(new_c)?;
                let zero = [0u8; SECTOR];
                for s in 0..self.spc {
                    if s == 0 {
                        let mut first = [0u8; SECTOR];
                        first[..32].copy_from_slice(entry);
                        write_checked(d, new_lba, &first, scratch)?;
                    } else {
                        write_checked(d, new_lba + s, &zero, scratch)?;
                    }
                }
                self.write_fat_entry(d, cluster, new_c, scratch)?;
                return Ok(());
            }
        }
        Err(Error::Size)
    }

    fn make_dirent(name83: &[u8; 11], attrs: u8, cluster: u32, len: usize) -> [u8; 32] {
        let mut out = [0u8; 32];
        out[..11].copy_from_slice(name83);
        out[11] = attrs;
        for offset in [16, 18, 24] {
            put16(&mut out, offset, DATE);
        }
        put16(&mut out, 20, (cluster >> 16) as u16);
        put16(&mut out, 26, cluster as u16);
        put32(&mut out, 28, len as u32);
        out
    }

    fn ensure_dir(
        &self,
        d: &mut impl Device,
        parent: u32,
        name83: &[u8; 11],
        hint: &mut u32,
        scratch: &mut [u8; CHUNK],
    ) -> Result<u32> {
        if let Some((_, _, raw)) = self.find_entry(d, parent, name83)? {
            if raw[11] & ATTR_DIR == 0 {
                return Err(Error::Layout);
            }
            let c = u32::from(u16_le(&raw, 26)) | (u32::from(u16_le(&raw, 20)) << 16);
            return Ok(c);
        }
        let c = self.alloc_one(d, hint, scratch)?;
        let lba = self.cluster_lba(c)?;
        let dot_parent = if parent == self.root { 0 } else { parent };
        let mut first = [0u8; SECTOR];
        first[..32].copy_from_slice(&Self::make_dirent(b".          ", ATTR_DIR, c, 0));
        first[32..64].copy_from_slice(&Self::make_dirent(b"..         ", ATTR_DIR, dot_parent, 0));
        write_checked(d, lba, &first, scratch)?;
        let zero = [0u8; SECTOR];
        for s in 1..self.spc {
            write_checked(d, lba + s, &zero, scratch)?;
        }
        let dirent = Self::make_dirent(name83, ATTR_DIR, c, 0);
        self.insert_entry(d, parent, &dirent, hint, scratch)?;
        Ok(c)
    }

    fn write_file_data(
        &self,
        d: &mut impl Device,
        dir: u32,
        name83: &[u8; 11],
        data: &[u8],
        hint: &mut u32,
        scratch: &mut [u8; CHUNK],
    ) -> Result<()> {
        let cbytes = self.cluster_bytes();
        let clusters_needed = data.len().div_ceil(cbytes).max(1);
        let mut first_cluster = 0u32;
        let mut prev_cluster = 0u32;
        let mut pos = 0usize;

        for _ in 0..clusters_needed {
            let c = self.alloc_one(d, hint, scratch)?;
            if first_cluster == 0 {
                first_cluster = c;
            } else {
                self.write_fat_entry(d, prev_cluster, c, scratch)?;
            }
            prev_cluster = c;

            let lba = self.cluster_lba(c)?;
            let take = (data.len() - pos).min(cbytes);
            let mut written = 0usize;
            while written < cbytes {
                let sec_take = take.saturating_sub(written).min(SECTOR);
                let mut block = [0u8; SECTOR];
                if sec_take > 0 {
                    block[..sec_take]
                        .copy_from_slice(&data[pos + written..pos + written + sec_take]);
                }
                write_checked(d, lba + (written / SECTOR) as u64, &block, scratch)?;
                written += SECTOR;
            }
            pos += take;
        }

        let dirent = Self::make_dirent(name83, ATTR_ARCHIVE, first_cluster, data.len());
        if let Some((slot_lba, slot_off, _)) = self.find_entry(d, dir, name83)? {
            let mut sec = [0u8; SECTOR];
            d.read(slot_lba, &mut sec)?;
            sec[slot_off..slot_off + 32].copy_from_slice(&dirent);
            write_checked(d, slot_lba, &sec, scratch)?;
        } else {
            self.insert_entry(d, dir, &dirent, hint, scratch)?;
        }
        Ok(())
    }

    fn invalidate_fsinfo(&self, d: &mut impl Device, scratch: &mut [u8; CHUNK]) -> Result<()> {
        let Some(lba) = self.fsinfo_lba else {
            return Ok(());
        };
        let mut sec = [0u8; SECTOR];
        d.read(lba, &mut sec)?;
        if u32_le(&sec, 0) == 0x4161_5252 && u32_le(&sec, 484) == 0x6141_7272 {
            // Set free_count & next_free to 0xFFFFFFFF (unknown) per FAT32 spec so any OS recalculates cleanly.
            put32(&mut sec, 488, 0xffff_ffff);
            put32(&mut sec, 492, 0xffff_ffff);
            write_checked(d, lba, &sec, scratch)?;
        }
        Ok(())
    }

    /// Coexists non-destructively on an existing FAT32 ESP without modifying any other OS files.
    /// If `write_kernel` is true, also stores `LUMEN.EFI` and `LUMEN.CFG` inside `\EFI\LUMEN\`.
    pub fn install_lumen_files(
        &self,
        d: &mut impl Device,
        uefi_boot: &[u8],
        kernel: Option<&[u8]>,
        record_sector: Option<&[u8; SECTOR]>,
        scratch: &mut [u8; CHUNK],
    ) -> Result<()> {
        let mut need = (uefi_boot.len() as u64).saturating_mul(2) + 256 * 1024;
        if let Some(k) = kernel {
            need = need.saturating_add(k.len() as u64);
        }
        if self.free_bytes(d)? < need {
            return Err(Error::Size);
        }

        let mut hint = 2u32;
        let efi = self.ensure_dir(d, self.root, b"EFI        ", &mut hint, scratch)?;
        let boot = self.ensure_dir(d, efi, b"BOOT       ", &mut hint, scratch)?;
        let lumen = self.ensure_dir(d, efi, b"LUMEN      ", &mut hint, scratch)?;

        // Safely back up any pre-existing \EFI\BOOT\BOOTX64.EFI -> \EFI\BOOT\PREVBOOT.EFI
        if let Some((_, _, existing)) = self.find_entry(d, boot, b"BOOTX64 EFI")? {
            if self.find_entry(d, boot, b"PREVBOOTEFI")?.is_none() {
                let mut backup = existing;
                backup[..11].copy_from_slice(b"PREVBOOTEFI");
                self.insert_entry(d, boot, &backup, &mut hint, scratch)?;
            }
        }

        self.write_file_data(d, lumen, b"BOOTX64 EFI", uefi_boot, &mut hint, scratch)?;
        if let Some(k) = kernel {
            self.write_file_data(d, lumen, b"LUMEN   EFI", k, &mut hint, scratch)?;
        }
        if let Some(cfg) = record_sector {
            self.write_file_data(d, lumen, b"LUMEN   CFG", cfg, &mut hint, scratch)?;
        }
        // Replace default fallback \EFI\BOOT\BOOTX64.EFI last (after backup and kernel are verified!)
        self.write_file_data(d, boot, b"BOOTX64 EFI", uefi_boot, &mut hint, scratch)?;
        self.invalidate_fsinfo(d, scratch)?;
        d.flush()?;
        Ok(())
    }

    pub fn read_lumen_cfg(&self, d: &mut impl Device) -> Result<[u8; SECTOR]> {
        let entry = if let Some((_, _, efi)) = self.find_entry(d, self.root, b"EFI        ")? {
            let efi_c = u32::from(u16_le(&efi, 26)) | (u32::from(u16_le(&efi, 20)) << 16);
            if let Some((_, _, lumen)) = self.find_entry(d, efi_c, b"LUMEN      ")? {
                let lumen_c = u32::from(u16_le(&lumen, 26)) | (u32::from(u16_le(&lumen, 20)) << 16);
                self.find_entry(d, lumen_c, b"LUMEN   CFG")?
            } else {
                None
            }
        } else {
            None
        };
        let entry = match entry {
            Some(e) => e,
            None => self
                .find_entry(d, self.root, b"LUMEN   CFG")?
                .ok_or(Error::Layout)?,
        };
        let raw = entry.2;
        if u32_le(&raw, 28) as usize != SECTOR {
            return Err(Error::Layout);
        }
        let cluster = u32::from(u16_le(&raw, 26)) | (u32::from(u16_le(&raw, 20)) << 16);
        let lba = self.cluster_lba(cluster)?;
        let mut out = [0u8; SECTOR];
        d.read(lba, &mut out)?;
        Ok(out)
    }
}
