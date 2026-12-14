use super::{guard::Fingerprint, pe};
#[cfg(test)]
use sha2::{Digest, Sha256};

#[derive(Clone, Copy)]
pub struct App {
    pub name: &'static str,
    pub binary: &'static [u8],
    digest: [u8; 32],
    imported: bool,
}

impl App {
    pub const fn bundled(name: &'static str, binary: &'static [u8], digest: [u8; 32]) -> Self {
        Self {
            name,
            binary,
            digest,
            imported: false,
        }
    }

    pub const fn imported(name: &'static str, binary: &'static [u8], digest: [u8; 32]) -> Self {
        Self {
            name,
            binary,
            digest,
            imported: true,
        }
    }

    pub fn from_attachment(name: &'static str, copy: &'static [u8]) -> Option<Self> {
        let body = copy.strip_prefix(b"LUMENAV1")?;
        let (hash, data) = body.split_at_checked(32)?;
        let app = Self::imported(name, data, hash.try_into().ok()?);
        app.intact().then_some(app)
    }

    pub fn external(self) -> bool {
        self.imported
    }

    pub fn intact(self) -> bool {
        self.verify().is_ok()
    }

    pub fn verify(self) -> Result<(), pe::Error> {
        Fingerprint::expected(self.digest).verify(self.binary)
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub checked: usize,
    pub imported: usize,
    pub failed: usize,
}

impl Report {
    pub fn verify(apps: &[App]) -> Self {
        Self {
            checked: apps.len(),
            imported: apps.iter().filter(|a| a.external()).count(),
            failed: apps.iter().filter(|a| !a.intact()).count(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_changed_programs_and_truncated_scan_envelopes() {
        let bytes = b"test program";
        let digest = Sha256::digest(bytes).into();
        let correct = App::bundled("demo.exe", bytes, digest);
        let changed = App::imported("copy.exe", b"Test program", digest);
        assert!(correct.intact());
        assert!(!changed.intact());
        assert_eq!(
            Report::verify(&[correct, changed]),
            Report {
                checked: 2,
                imported: 1,
                failed: 1
            }
        );
        assert!(App::from_attachment("x.exe", b"LUMENAV1").is_none());
        assert!(App::from_attachment("x.exe", b"MZ").is_none());
    }
}
