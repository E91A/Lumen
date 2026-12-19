mod programs;
use super::{
    journal::{self, SECTOR, SLOT},
    Profile,
};
use crate::storage::{DataRegion, Device, Id, DATA};
pub use argon2::Block;
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{aead::AeadInPlace, KeyInit, Tag, XChaCha20Poly1305, XNonce};
pub use programs::Snapshot;
use zeroize::{Zeroize, Zeroizing};

pub const MEMORY_KIB: usize = 19 * 1024;
pub const MIN_PASSWORD: usize = 12;
pub const MAX_PASSWORD: usize = 96;
pub const SLOT_SECTORS: u64 = (SLOT / SECTOR + 1) as u64;
const MAGIC: &[u8; 8] = b"LUMENV01";
const AAD: usize = SECTOR - 16;
const _: () = assert!(core::mem::size_of::<Block>() == 1024);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Io,
    Password,
    Locked,
    Derivation,
    Verification,
    Random,
    Full,
    Occupied,
}

pub struct Vault {
    disk: Id,
    region: DataRegion,
    key: Zeroizing<[u8; 32]>,
    generation: u64,
}

pub fn fresh_at(device: &mut impl Device, region: DataRegion) -> Result<bool, Error> {
    if region.sectors < 2 * SLOT_SECTORS {
        return Err(Error::Io);
    }
    let mut slot = [0; SLOT + SECTOR];
    for start in [region.start, region.start + SLOT_SECTORS] {
        device.read(start, &mut slot).map_err(|_| Error::Io)?;
        if slot.iter().any(|&b| b != 0) {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn fresh(device: &mut impl Device) -> Result<bool, Error> {
    fresh_at(
        device,
        DataRegion::new(DATA, device.sectors().saturating_sub(DATA)),
    )
}

impl Vault {
    fn derive(
        disk: Id,
        region: DataRegion,
        password: &[u8],
        memory: &mut [Block],
    ) -> Result<Self, Error> {
        if !(MIN_PASSWORD..=MAX_PASSWORD).contains(&password.len())
            || !password.iter().all(|b| (32..=126).contains(b))
            || password.iter().all(|b| *b == b' ')
        {
            return Err(Error::Password);
        }
        if disk == [0; 16] || memory.len() != MEMORY_KIB || region.sectors < 2 * SLOT_SECTORS {
            return Err(Error::Derivation);
        }
        let params =
            Params::new(MEMORY_KIB as u32, 2, 1, Some(32)).map_err(|_| Error::Derivation)?;
        let kdf = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut key = Zeroizing::new([0; 32]);
        let result = kdf.hash_password_into_with_memory(password, &disk, &mut *key, &mut *memory);
        for block in memory {
            block.as_mut().zeroize();
        }
        result.map_err(|_| Error::Derivation)?;
        Ok(Self {
            disk,
            region,
            key,
            generation: 0,
        })
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new((&*self.key).into())
    }

    fn decode(
        &self,
        index: u64,
        header: &[u8; SECTOR],
        body: &mut [u8; SLOT],
    ) -> Option<(u64, Profile)> {
        if &header[..8] != MAGIC
            || header[8..24] != self.disk
            || header[24] != index as u8
            || header[25..32] != [0; 7]
            || header[56..AAD].iter().any(|&b| b != 0)
        {
            return None;
        }
        self.cipher()
            .decrypt_in_place_detached(
                XNonce::from_slice(&header[32..56]),
                &header[..AAD],
                body,
                Tag::from_slice(&header[AAD..]),
            )
            .ok()?;
        let (generation, profile) = journal::decode(body)?;
        ((generation - 1) % 2 == index).then_some((generation, profile))
    }

    pub fn create_at(
        device: &mut impl Device,
        disk: Id,
        region: DataRegion,
        password: &[u8],
        memory: &mut [Block],
        profile: &Profile,
        nonce: [u8; 24],
    ) -> Result<Self, Error> {
        if !fresh_at(device, region)? {
            return Err(Error::Occupied);
        }
        let mut vault = Self::derive(disk, region, password, memory)?;
        vault.save(device, profile, nonce)?;
        Ok(vault)
    }

    pub fn create(
        device: &mut impl Device,
        disk: Id,
        password: &[u8],
        memory: &mut [Block],
        profile: &Profile,
        nonce: [u8; 24],
    ) -> Result<Self, Error> {
        let region = DataRegion::new(DATA, device.sectors().saturating_sub(DATA));
        Self::create_at(device, disk, region, password, memory, profile, nonce)
    }

    pub fn open_at(
        device: &mut impl Device,
        disk: Id,
        region: DataRegion,
        password: &[u8],
        memory: &mut [Block],
    ) -> Result<(Self, Profile), Error> {
        let mut vault = Self::derive(disk, region, password, memory)?;
        let mut newest = None;
        let mut header = [0; SECTOR];
        let mut body = Zeroizing::new([0; SLOT]);
        for index in 0..2 {
            let start = region.start + SLOT_SECTORS * index;
            device.read(start, &mut header).map_err(|_| Error::Io)?;
            device.read(start + 1, &mut *body).map_err(|_| Error::Io)?;
            if let Some((n, profile)) = vault.decode(index, &header, &mut body) {
                if n > vault.generation {
                    vault.generation = n;
                    newest = Some(profile);
                }
            }
        }
        Ok((vault, newest.ok_or(Error::Locked)?))
    }

    pub fn open(
        device: &mut impl Device,
        disk: Id,
        password: &[u8],
        memory: &mut [Block],
    ) -> Result<(Self, Profile), Error> {
        let region = DataRegion::new(DATA, device.sectors().saturating_sub(DATA));
        Self::open_at(device, disk, region, password, memory)
    }

    pub fn save(
        &mut self,
        device: &mut impl Device,
        profile: &Profile,
        nonce: [u8; 24],
    ) -> Result<u64, Error> {
        if nonce == [0; 24] {
            return Err(Error::Random);
        }
        let next = self.generation.checked_add(1).ok_or(Error::Full)?;
        let index = self.generation % 2;
        let base = self.region.start;
        let start = base + index * SLOT_SECTORS;
        let mut header = [0; SECTOR];
        for lba in [base, base + SLOT_SECTORS] {
            device.read(lba, &mut header).map_err(|_| Error::Io)?;
            if header[32..56] == nonce {
                return Err(Error::Random);
            }
        }
        header.fill(0);
        header[..8].copy_from_slice(MAGIC);
        header[8..24].copy_from_slice(&self.disk);
        header[24] = index as u8;
        header[32..56].copy_from_slice(&nonce);
        let mut body = Zeroizing::new([0; SLOT]);
        journal::encode(profile, next, &mut body);
        let tag = self
            .cipher()
            .encrypt_in_place_detached(XNonce::from_slice(&nonce), &header[..AAD], &mut *body)
            .map_err(|_| Error::Verification)?;
        header[AAD..].copy_from_slice(&tag);
        device.write(start + 1, &*body).map_err(|_| Error::Io)?;
        device.flush().map_err(|_| Error::Io)?;
        device.write(start, &header).map_err(|_| Error::Io)?;
        device.flush().map_err(|_| Error::Io)?;
        device.read(start, &mut header).map_err(|_| Error::Io)?;
        device.read(start + 1, &mut *body).map_err(|_| Error::Io)?;
        let (n, saved) = self
            .decode(index, &header, &mut body)
            .ok_or(Error::Verification)?;
        if n != next || &saved != profile {
            return Err(Error::Verification);
        }
        self.generation = next;
        Ok(next)
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}
