use super::{
    memory::Space,
    pe::{self, Inspection},
    App, Report,
};

pub const MAX_PROGRAMS: usize = 21;
pub const MAX_ATTACHMENT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_ATTACHMENTS: usize = 6;
const EMPTY: App = App::bundled("", &[], [0; 32]);

#[derive(Debug, PartialEq, Eq)]
pub struct Attachment<'a> {
    pub name: &'a str,
    pub size: usize,
    pub selector: u16,
}

impl<'a> Attachment<'a> {
    pub fn from_entry(entry: &'a [u8]) -> Option<Self> {
        if entry.len() != 64 {
            return None;
        }
        let size = u32::from_be_bytes(entry[..4].try_into().ok()?) as usize;
        let selector = u16::from_be_bytes(entry[4..6].try_into().ok()?);
        if !(41..=MAX_ATTACHMENT_BYTES + 40).contains(&size) || !(0x20..0x4000).contains(&selector)
        {
            return None;
        }
        let field = &entry[8..];
        let nul = field.iter().position(|&b| b == 0)?;
        let name = core::str::from_utf8(&field[..nul])
            .ok()?
            .strip_prefix("opt/lumen/apps/")?;
        let stem = name.strip_suffix(".exe")?;
        if stem.len() > 32
            || !stem.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !stem
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        {
            return None;
        }
        Some(Self {
            name,
            size,
            selector,
        })
    }
}

pub struct Catalog {
    entries: [App; MAX_PROGRAMS],
    details: [Inspection; MAX_PROGRAMS],
    len: usize,
}

impl Catalog {
    pub fn new(builtins: &[App]) -> Self {
        let mut entries = [EMPTY; MAX_PROGRAMS];
        entries[..builtins.len()].copy_from_slice(builtins);
        Self {
            entries,
            details: [Err(pe::Error::Integrity); MAX_PROGRAMS],
            len: builtins.len(),
        }
    }

    pub fn as_slice(&self) -> &[App] {
        &self.entries[..self.len]
    }

    pub fn details(&self) -> &[Inspection] {
        &self.details[..self.len]
    }

    pub fn inspect(&mut self, scratch: &mut Space<'_>) -> Report {
        self.inspect_with(scratch, |_, _| {})
    }

    pub fn inspect_with(
        &mut self,
        scratch: &mut Space<'_>,
        mut verified: impl FnMut(usize, &[u8]),
    ) -> Report {
        let mut report = Report {
            checked: self.len,
            ..Report::default()
        };
        for (i, (app, details)) in self.entries[..self.len]
            .iter()
            .zip(&mut self.details)
            .enumerate()
        {
            report.imported += usize::from(app.external());
            *details = match app.verify() {
                Ok(()) => {
                    verified(i, app.binary);
                    pe::inspect(scratch, app.binary)
                }
                Err(reason) => {
                    report.failed += 1;
                    Err(reason)
                }
            };
        }
        report
    }

    pub fn available(&self, name: &str) -> bool {
        self.len < MAX_PROGRAMS
            && !self
                .as_slice()
                .iter()
                .any(|a| a.name.eq_ignore_ascii_case(name))
    }

    pub fn insert(&mut self, app: App) -> bool {
        if !self.available(app.name) {
            return false;
        }
        self.entries[self.len] = app;
        self.len += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, size: u32, key: u16) -> [u8; 64] {
        let mut e = [0; 64];
        e[..4].copy_from_slice(&size.to_be_bytes());
        e[4..6].copy_from_slice(&key.to_be_bytes());
        e[8..8 + name.len()].copy_from_slice(name.as_bytes());
        e
    }

    #[test]
    fn bounded_app_entries_ignore_other_firmware_files() {
        let good = entry("opt/lumen/apps/test-1.0.exe", 600, 32);
        assert_eq!(
            Attachment::from_entry(&good),
            Some(Attachment {
                name: "test-1.0.exe",
                size: 600,
                selector: 32
            })
        );
        for e in [
            entry("etc/boot-fail-wait", 4, 32),
            entry("opt/lumen/apps/../a.exe", 4, 32),
            entry("opt/lumen/apps/a.exe", 0, 32),
            entry("opt/lumen/apps/a.exe", u32::MAX, 32),
            entry("opt/lumen/apps/a.exe", 100, 0x4010),
            entry("opt/lumen/apps/.exe", 4, 32),
        ] {
            assert!(Attachment::from_entry(&e).is_none());
        }
        for i in 0..64 {
            assert!(Attachment::from_entry(&good[..i]).is_none());
        }
    }

    #[test]
    fn firmware_files_cannot_shadow_builtins() {
        let original = App::bundled("hello.exe", b"original", [0; 32]);
        let mut c = Catalog::new(&[original]);
        assert!(!c.insert(App::imported("HELLO.exe", b"other", [0; 32])));
        assert_eq!(c.as_slice()[0].binary, b"original");
    }

    #[test]
    fn damaged_entries_are_not_sent_to_the_icon_decoder() {
        let bad = App::bundled("bad.exe", b"modified", [0; 32]);
        let mut catalog = Catalog::new(&[bad]);
        let mut scratch = Space::dormant();
        let report = catalog.inspect_with(&mut scratch, |_, _| panic!("unverified bytes"));
        assert_eq!((report.checked, report.failed), (1, 1));
    }
}
