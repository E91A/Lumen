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

    fn attachment_digest(copy: &[u8]) -> Option<[u8; 32]> {
        let body = copy.strip_prefix(b"LUMENAV1")?;
        let (hash, data) = body.split_at_checked(32)?;
        let digest = hash.try_into().ok()?;
        Fingerprint::expected(digest).verify(data).ok()?;
        Some(digest)
    }

    pub fn from_attachment(
        name: &'static str,
        storage: &'static mut [u8],
        len: usize,
    ) -> Result<Self, &'static mut [u8]> {
        let Some(digest) = storage.get(..len).and_then(Self::attachment_digest) else {
            return Err(storage);
        };
        Ok(Self::imported(name, &storage[40..len], digest))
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
        assert!(App::attachment_digest(b"LUMENAV1").is_none());
        assert!(App::attachment_digest(b"MZ").is_none());
    }

    #[test]
    fn rejects_damaged_input_and_returns_the_full_allocation() {
        let data = std::boxed::Box::leak(std::boxed::Box::new([0u8; 4096]));
        let body = b"test program";
        data[..8].copy_from_slice(b"LUMENAV1");
        data[8..40].copy_from_slice(&Sha256::digest(body));
        data[40..40 + body.len()].copy_from_slice(body);
        let data = App::from_attachment("a.exe", data, usize::MAX)
            .err()
            .unwrap();
        let data = App::from_attachment("a.exe", data, 4096).err().unwrap();
        assert_eq!(data.len(), 4096);
        let app = App::from_attachment("a.exe", data, 40 + body.len()).unwrap();
        assert!(app.external() && app.intact());
        assert_eq!(app.binary, body);
    }
}
