use super::{pe, Arena, Fingerprint, KernelMap, Kind, Origin, Process, Volumes};
use pe::{Collection, Error};

impl Volumes {
    fn append_dependency(&mut self, name: &str) -> Result<(), Error> {
        let mut matches = self
            .explorer
            .view()
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, e)| e.name.as_str().eq_ignore_ascii_case(name));
        let Some((index, entry)) = matches.next() else {
            return Err(Error::MissingLibrary(lumen::fixed::Text::from_str_lossy(
                name,
            )));
        };
        if entry.kind != Kind::Other || matches.next().is_some() {
            return Err(Error::Import);
        }
        let devices = self.drives.as_mut().ok_or(Error::Integrity)?;
        let buffer = self.content.as_deref_mut().ok_or(Error::Integrity)?;
        let area = Collection::reserve(buffer, self.length, name, entry.size)?;
        self.length = area.end;
        self.explorer
            .read(devices, index, &mut buffer[area])
            .map_err(|_| Error::Integrity)?;
        Ok(())
    }

    fn link_program(
        &mut self,
        origin: Origin,
        process: &mut Process,
        arena: &mut Arena,
    ) -> pe::Inspection {
        let mut raw = matches!(origin, Origin::Drive(_));
        loop {
            let bytes = self
                .content
                .as_deref()
                .and_then(|b| b.get(..self.length))
                .ok_or(Error::Integrity)?;
            let digest = Fingerprint::check(bytes)?;
            if raw && !bytes.starts_with(b"MZ") {
                return Err(Error::Signature);
            }
            let set = Collection::decode(bytes)?;
            if set.executable.len() != bytes.len() {
                set.check()?;
            }
            self.dependencies = set.labels();
            if let Origin::Drive(id) = origin {
                if raw {
                    self.icons
                        .drive(id, set.executable, |count| arena.icon_storage(count));
                }
            }
            match process.inspect_file(set) {
                Err(Error::MissingLibrary(name)) if matches!(origin, Origin::Drive(_)) => {
                    self.append_dependency(name.as_str())?;
                    raw = false;
                }
                Ok(description) => {
                    self.approval = Some((origin, digest));
                    return Ok(description);
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub(super) fn inspect(
        &mut self,
        origin: Origin,
        process: &mut Process,
        arena: &mut Arena,
    ) -> bool {
        let result = self.link_program(origin, process, arena);
        self.inspection = Some((origin, result));
        result.is_ok()
    }

    pub fn run(
        &mut self,
        id: usize,
        process: &mut Process,
        kernel: &KernelMap,
    ) -> Result<(), Error> {
        let (index, fingerprint) = self.approval.take().ok_or(Error::Integrity)?;
        if Origin::Drive(id) != index || process.active() {
            return Err(Error::Integrity);
        }
        let entry = self
            .explorer
            .view()
            .entries()
            .get(id)
            .ok_or(Error::Integrity)?;
        let bytes = self
            .content
            .as_deref()
            .and_then(|b| b.get(..self.length))
            .ok_or(Error::Integrity)?;
        if entry.kind != Kind::Executable
            || entry.size != Collection::decode(bytes)?.executable.len()
        {
            return Err(Error::Integrity);
        }
        let result = process.open_file(
            kernel,
            entry.name.as_str(),
            bytes,
            fingerprint,
            self.arguments.as_str(),
        );
        self.clear();
        result.map(|_| ())
    }
}
