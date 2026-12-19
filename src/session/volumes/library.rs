use super::{pe, Fingerprint, KernelMap, Kind, Origin, Process, Volumes, BUSY, READ, SPACE};
use crate::hal::{arena::Arena, disk::Disk};
use lumen::{
    compat::{App, Report},
    profile::{
        vault::{Error, Snapshot},
        Profile,
    },
};

const UNAVAILABLE: &str = "Unlock the installed profile to save a program.";

pub fn describe(error: Error) -> &'static str {
    match error {
        Error::Full => "No program slot is available on this drive.",
        Error::Occupied => "A program with this name is already saved.",
        Error::Locked => UNAVAILABLE,
        Error::Random => "The hardware random number generator is unavailable.",
        Error::Verification => "Could not verify this program or the system disk.",
        _ => "Could not update the installed profile.",
    }
}

impl Volumes {
    pub fn store(
        &mut self,
        disk: &mut Disk,
        profile: &mut Profile,
        apps: &[App],
        id: usize,
    ) -> Result<u64, &'static str> {
        let (origin, digest) = self.approval.take().ok_or(READ)?;
        if origin != Origin::Drive(id) {
            return Err(READ);
        }
        let entry = self.explorer.view().entries().get(id).ok_or(READ)?;
        if entry.kind != Kind::Executable || entry.size > self.length {
            return Err(READ);
        }
        let name = entry.name.as_str();
        if apps.iter().any(|app| app.name.eq_ignore_ascii_case(name)) {
            return Err(describe(Error::Occupied));
        }
        let buffer = self.content.as_deref_mut().ok_or(SPACE)?;
        digest.verify(&buffer[..self.length]).map_err(|_| READ)?;
        let set = pe::Collection::decode(&buffer[..self.length]).map_err(|_| READ)?;
        if set.executable.len() != entry.size {
            return Err(READ);
        }
        let snapshot = Snapshot {
            name,
            buffer,
            length: self.length,
        };
        let result = disk.store_program(profile, snapshot).map_err(describe);
        self.clear();
        result
    }

    pub fn prepare_saved(
        &mut self,
        disk: &mut Disk,
        profile: &Profile,
        slot: usize,
        process: &mut Process,
        arena: &mut Arena,
    ) -> Result<bool, &'static str> {
        self.clear();
        if process.active() {
            return Err(BUSY);
        }
        let length = profile.programs.get(slot).ok_or(READ)?.bytes;
        self.reserve(arena, length)?;
        let buffer = self.content.as_deref_mut().ok_or(SPACE)?;
        self.length = disk.program(profile, slot, buffer).map_err(describe)?;
        Ok(self.inspect(Origin::Saved(slot), process, arena))
    }

    pub fn run_saved(
        &mut self,
        profile: &Profile,
        slot: usize,
        process: &mut Process,
        kernel: &KernelMap,
    ) -> Result<(), pe::Error> {
        let (origin, identity) = self.approval.take().ok_or(pe::Error::Integrity)?;
        if origin != Origin::Saved(slot) || process.active() {
            return Err(pe::Error::Integrity);
        }
        let record = profile.programs.get(slot).ok_or(pe::Error::Integrity)?;
        let file = self
            .content
            .as_deref()
            .and_then(|b| b.get(..self.length))
            .ok_or(pe::Error::Integrity)?;
        if file.len() != record.bytes {
            return Err(pe::Error::Integrity);
        }
        let result = process.open_file(
            kernel,
            record.name.as_str(),
            file,
            identity,
            self.arguments.as_str(),
        );
        self.clear();
        result.map(|_| ())
    }

    pub fn verify_saved(
        &mut self,
        report: &mut Report,
        disk: &mut Disk,
        profile: &Profile,
        arena: &mut Arena,
    ) {
        self.clear();
        self.icons.clear_saved();
        for (slot, record) in profile.programs.entries() {
            report.checked += 1;
            report.imported += 1;
            let good = self.reserve(arena, record.bytes).is_ok()
                && self.content.as_deref_mut().is_some_and(|buf| {
                    let Ok(length) = disk.program(profile, slot, buf) else {
                        return false;
                    };
                    self.length = length;
                    if Fingerprint::check(&buf[..length]).is_err() {
                        return false;
                    }
                    let Ok(set) = pe::Collection::decode(&buf[..length]) else {
                        return false;
                    };
                    if set.check().is_err() {
                        return false;
                    }
                    self.icons.saved(slot, set.executable);
                    true
                });
            if !good {
                report.failed += 1;
            }
            self.clear();
        }
    }
}
