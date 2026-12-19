use super::{
    entropy,
    storage::{self, Drive},
};
use lumen::{
    profile::{
        journal::{self, SECTOR, SLOT},
        vault::{Block, Error, Vault},
        Profile,
    },
    storage::{self as layout, Device, Record},
};

const LAB_TAG: &[u8] = b"LUMEN-VIRTUAL-PROFILE-01";
const SECTORS: u64 = (SLOT / SECTOR) as u64;

enum Content {
    Temporary(u64),
    Sealed {
        record: Record,
        vault: Option<Vault>,
    },
}

pub struct Disk {
    drive: Drive,
    content: Content,
}

impl Disk {
    pub fn lab() -> Option<(Self, Profile)> {
        let mut drive = storage::lab()?;
        let mut id = [0; SECTOR];
        drive.read(0, &mut id).ok()?;
        if !id.starts_with(LAB_TAG) {
            return None;
        }
        let mut a = [0; SLOT];
        let mut b = [0; SLOT];
        drive.read(1, &mut a).ok()?;
        drive.read(1 + SECTORS, &mut b).ok()?;
        let (generation, profile) = match journal::latest(&a, &b) {
            Some(data) => data,
            None if a.iter().chain(&b).all(|&b| b == 0) => (0, Profile::default()),
            None => return None,
        };
        Some((
            Self {
                drive,
                content: Content::Temporary(generation),
            },
            profile,
        ))
    }

    pub fn sealed(drive: Drive, record: Record) -> Self {
        Self {
            drive,
            content: Content::Sealed {
                record,
                vault: None,
            },
        }
    }

    pub fn encrypted(&self) -> bool {
        matches!(self.content, Content::Sealed { .. })
    }

    pub fn lock(&mut self) {
        if let Content::Sealed { vault, .. } = &mut self.content {
            *vault = None;
        }
    }

    pub fn open(
        &mut self,
        password: &[u8],
        create: bool,
        french: bool,
        memory: &mut [Block],
    ) -> Result<Profile, Error> {
        let Content::Sealed { record, vault } = &mut self.content else {
            return Err(Error::Locked);
        };
        layout::recognize(&mut self.drive, record).map_err(|_| Error::Verification)?;
        let region = record
            .data_region(self.drive.sectors())
            .ok_or(Error::Verification)?;
        if create {
            let mut profile = Profile::default();
            profile.preferences.french = french;
            *vault = Some(Vault::create_at(
                &mut self.drive,
                record.disk,
                region,
                password,
                memory,
                &profile,
                entropy::random().ok_or(Error::Random)?,
            )?);
            Ok(profile)
        } else {
            let (key, profile) =
                Vault::open_at(&mut self.drive, record.disk, region, password, memory)?;
            *vault = Some(key);
            Ok(profile)
        }
    }

    fn authenticated(&mut self) -> Result<(&mut Drive, &mut Vault), Error> {
        let Content::Sealed {
            record,
            vault: Some(vault),
            ..
        } = &mut self.content
        else {
            return Err(Error::Locked);
        };
        layout::recognize(&mut self.drive, record).map_err(|_| Error::Verification)?;
        Ok((&mut self.drive, vault))
    }

    pub fn program(
        &mut self,
        profile: &Profile,
        id: usize,
        buffer: &mut [u8],
    ) -> Result<usize, Error> {
        let (drive, vault) = self.authenticated()?;
        vault.read_program(drive, profile, id, buffer)
    }

    pub fn store_program(
        &mut self,
        profile: &mut Profile,
        snapshot: lumen::profile::vault::Snapshot<'_>,
    ) -> Result<u64, Error> {
        let (drive, vault) = self.authenticated()?;
        let body = entropy::random().ok_or(Error::Random)?;
        let journal = entropy::random().ok_or(Error::Random)?;
        vault.save_program(drive, profile, snapshot, [body, journal])
    }

    pub fn remove_program(&mut self, profile: &mut Profile, id: usize) -> Result<u64, Error> {
        let (drive, vault) = self.authenticated()?;
        vault.remove_program(drive, profile, id, entropy::random().ok_or(Error::Random)?)
    }

    pub fn commit(&mut self, profile: &Profile) -> Option<u64> {
        match &mut self.content {
            Content::Temporary(generation) => {
                let next = generation.checked_add(1)?;
                let mut slot = [0; SLOT];
                let count = journal::encode(profile, next, &mut slot);
                let start = 1 + (*generation % 2) * SECTORS;
                self.drive
                    .write(start + 1, &slot[SECTOR..count * SECTOR])
                    .ok()?;
                self.drive.flush().ok()?;
                self.drive.write(start, &slot[..SECTOR]).ok()?;
                self.drive.flush().ok()?;
                *generation = next;
                Some(next)
            }
            Content::Sealed { record, vault, .. } => {
                layout::recognize(&mut self.drive, record).ok()?;
                vault
                    .as_mut()?
                    .save(&mut self.drive, profile, entropy::random()?)
                    .ok()
            }
        }
    }

    pub fn generation(&self) -> u64 {
        match &self.content {
            Content::Temporary(generation) => *generation,
            Content::Sealed { vault, .. } => vault.as_ref().map(Vault::generation).unwrap_or(0),
        }
    }
}
