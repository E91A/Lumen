use super::{
    AeadInPlace, Device, Error, KeyInit, Profile, Tag, Vault, XChaCha20Poly1305, XNonce, Zeroize,
    Zeroizing, SECTOR,
};
use crate::{
    compat::guard::Fingerprint,
    fixed::Text,
    profile::library::{self, Program},
};

pub struct Snapshot<'a> {
    pub name: &'a str,
    pub buffer: &'a mut [u8],
    pub length: usize,
}

fn additional(disk: [u8; 16], slot: usize, app: &Program) -> [u8; 96] {
    let mut aad = [0; 96];
    aad[..8].copy_from_slice(b"LUMENAP1");
    aad[8..24].copy_from_slice(&disk);
    aad[24] = slot as u8;
    aad[25..29].copy_from_slice(&(app.bytes as u32).to_le_bytes());
    let name = app.name.as_str().as_bytes();
    aad[29..29 + name.len()].copy_from_slice(name);
    aad
}

impl Vault {
    fn program_cipher(&self) -> Result<XChaCha20Poly1305, Error> {
        let hk = hkdf::Hkdf::<sha2_kdf::Sha256>::new(Some(&self.disk), &*self.key);
        let mut key = Zeroizing::new([0u8; 32]);
        hk.expand(b"Lumen application storage v1", &mut *key)
            .map_err(|_| Error::Derivation)?;
        Ok(XChaCha20Poly1305::new((&*key).into()))
    }

    pub fn read_program(
        &self,
        device: &mut impl Device,
        profile: &Profile,
        slot: usize,
        out: &mut [u8],
    ) -> Result<usize, Error> {
        let app = profile.programs.get(slot).ok_or(Error::Verification)?;
        let lba = library::location(slot, device.sectors()).ok_or(Error::Verification)?;
        let body = out
            .get_mut(..app.bytes.next_multiple_of(SECTOR))
            .ok_or(Error::Full)?;
        if let Err(error) = self.read_body(device, lba, slot, app, body) {
            body.zeroize();
            return Err(error);
        }
        Ok(app.bytes)
    }

    fn read_body(
        &self,
        device: &mut impl Device,
        lba: u64,
        slot: usize,
        app: &Program,
        body: &mut [u8],
    ) -> Result<(), Error> {
        device.read(lba, body).map_err(|_| Error::Io)?;
        self.program_cipher()?
            .decrypt_in_place_detached(
                XNonce::from_slice(&app.nonce),
                &additional(self.disk, slot, app),
                body,
                Tag::from_slice(&app.tag),
            )
            .map_err(|_| Error::Verification)?;
        if body[app.bytes..].iter().any(|&byte| byte != 0) {
            return Err(Error::Verification);
        }
        Ok(())
    }

    pub fn save_program(
        &mut self,
        device: &mut impl Device,
        profile: &mut Profile,
        file: Snapshot<'_>,
        nonces: [[u8; 24]; 2],
    ) -> Result<u64, Error> {
        let [nonce, journal] = nonces;
        let library = &profile.programs;
        if !Program::valid(file.name, file.length) {
            return Err(Error::Verification);
        }
        if library.contains(file.name) {
            return Err(Error::Occupied);
        }
        if nonce == [0; 24]
            || nonce == journal
            || journal == [0; 24]
            || library.entries().any(|(_, record)| record.nonce == nonce)
        {
            return Err(Error::Random);
        }
        let slot = library
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or(Error::Full)?;
        let lba = library::location(slot, device.sectors()).ok_or(Error::Full)?;
        let body = file
            .buffer
            .get_mut(..file.length.next_multiple_of(SECTOR))
            .ok_or(Error::Full)?;
        let mut app = Program {
            name: Text::from_str_lossy(file.name),
            bytes: file.length,
            nonce,
            tag: [0; 16],
        };
        let identity = Fingerprint::check(&body[..file.length]).map_err(|_| Error::Verification)?;
        body[file.length..].fill(0);
        let tag = self
            .program_cipher()?
            .encrypt_in_place_detached(
                XNonce::from_slice(&nonce),
                &additional(self.disk, slot, &app),
                body,
            )
            .map_err(|_| Error::Verification)?;
        app.tag.copy_from_slice(&tag);
        device.write(lba, body).map_err(|_| Error::Io)?;
        device.flush().map_err(|_| Error::Io)?;
        let checked = self.read_body(device, lba, slot, &app, body).and_then(|_| {
            identity
                .verify(&body[..file.length])
                .map_err(|_| Error::Verification)
        });
        body.zeroize();
        checked?;
        self.change_program(device, profile, slot, Some(app), journal)
    }

    pub fn remove_program(
        &mut self,
        device: &mut impl Device,
        profile: &mut Profile,
        slot: usize,
        nonce: [u8; 24],
    ) -> Result<u64, Error> {
        profile.programs.get(slot).ok_or(Error::Verification)?;
        self.change_program(device, profile, slot, None, nonce)
    }

    fn change_program(
        &mut self,
        device: &mut impl Device,
        profile: &mut Profile,
        slot: usize,
        app: Option<Program>,
        nonce: [u8; 24],
    ) -> Result<u64, Error> {
        let previous = core::mem::replace(&mut profile.programs.slots[slot], app);
        let result = self.save(device, profile, nonce);
        if result.is_err() {
            profile.programs.slots[slot] = previous;
        }
        result
    }
}
