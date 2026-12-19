use super::vault::SLOT_SECTORS;
use crate::{
    fixed::Text,
    storage::{files::MAX_FILE, DataRegion, SECTOR},
};

pub const LIMIT: usize = 8;
const ENTRY: usize = 112;
pub(super) const SIZE: usize = ENTRY * LIMIT;
const BLOCKS: u64 = (MAX_FILE / SECTOR) as u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Program {
    pub name: Text<60>,
    pub bytes: usize,
    pub(super) nonce: [u8; 24],
    pub(super) tag: [u8; 16],
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Library {
    pub(super) slots: [Option<Program>; LIMIT],
}

pub fn capacity_in(region: DataRegion) -> usize {
    let available = region.sectors.saturating_sub(2 * SLOT_SECTORS) / BLOCKS;
    available.min(LIMIT as u64) as usize
}

pub(super) fn location_in(index: usize, region: DataRegion) -> Option<u64> {
    if index >= capacity_in(region) {
        return None;
    }
    Some(region.start + 2 * SLOT_SECTORS + index as u64 * BLOCKS)
}

pub fn capacity(sectors: u64) -> usize {
    capacity_in(DataRegion::standalone(sectors))
}

#[cfg(test)]
pub(super) fn location(index: usize, sectors: u64) -> Option<u64> {
    location_in(index, DataRegion::standalone(sectors))
}

impl Program {
    pub(super) fn valid(name: &str, bytes: usize) -> bool {
        (1..=MAX_FILE).contains(&bytes)
            && (5..=60).contains(&name.len())
            && !name.starts_with([' ', '.'])
            && name.as_bytes()[name.len() - 4..].eq_ignore_ascii_case(b".exe")
            && !name.chars().any(|ch| {
                ch.is_control()
                    || matches!(ch,'/'|'\\'|':'|'*'|'?'|'"'|'<'|'>'|'|'
                |'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
    }
}

impl Library {
    pub fn entries(&self) -> impl Iterator<Item = (usize, &Program)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| slot.as_ref().map(|app| (i, app)))
    }

    pub fn get(&self, slot: usize) -> Option<&Program> {
        self.slots.get(slot)?.as_ref()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entries()
            .any(|(_, app)| app.name.as_str().eq_ignore_ascii_case(name))
    }

    pub fn count(&self) -> usize {
        self.entries().count()
    }

    pub(super) fn encode(&self, dst: &mut [u8]) {
        dst.fill(0);
        for (i, app) in self.entries() {
            let row = &mut dst[i * ENTRY..(i + 1) * ENTRY];
            let name = app.name.as_str().as_bytes();
            row[..4].copy_from_slice(&(app.bytes as u32).to_le_bytes());
            row[4] = name.len() as u8;
            row[5..5 + name.len()].copy_from_slice(name);
            row[72..96].copy_from_slice(&app.nonce);
            row[96..].copy_from_slice(&app.tag);
        }
    }

    pub(super) fn decode(src: &[u8]) -> Option<Self> {
        if src.len() != SIZE {
            return None;
        }
        let mut library = Self::default();
        for (i, row) in src.chunks_exact(ENTRY).enumerate() {
            if row.iter().all(|&b| b == 0) {
                continue;
            }
            let n = usize::from(row[4]);
            let bytes = u32::from_le_bytes(row[..4].try_into().ok()?) as usize;
            if n > 60 || row[5 + n..72].iter().any(|&b| b != 0) {
                return None;
            }
            let name = core::str::from_utf8(&row[5..5 + n]).ok()?;
            if !Program::valid(name, bytes) || library.contains(name) {
                return None;
            }
            let nonce: [u8; 24] = row[72..96].try_into().ok()?;
            if nonce == [0; 24] || library.entries().any(|(_, v)| v.nonce == nonce) {
                return None;
            }
            library.slots[i] = Some(Program {
                name: Text::from_str_lossy(name),
                bytes,
                nonce,
                tag: row[96..].try_into().ok()?,
            });
        }
        Some(library)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_names_duplicates_and_gpt_tail() {
        for name in [
            "..\\bad.exe",
            "",
            ".exe",
            "c:app.exe",
            "too.exe.",
            "x\u{202e}jpg.exe",
            "note.txt",
        ] {
            assert!(!Program::valid(name, 2048));
        }
        assert!(Program::valid("My App.EXE", MAX_FILE));
        let base = crate::storage::DATA + 2 * SLOT_SECTORS;
        assert_eq!(capacity(crate::storage::MIN_SECTORS), 1);
        assert_eq!(capacity(u64::MAX), LIMIT);
        assert!(location(1, base + BLOCKS * 2 + 32).is_none());
        assert_eq!(location(1, base + BLOCKS * 2 + 33), Some(base + BLOCKS));
        let mut data = [0; SIZE];
        let app = Program {
            name: Text::from_str_lossy("Clock.exe"),
            bytes: 2048,
            nonce: [1; 24],
            tag: [2; 16],
        };
        let mut lib = Library::default();
        lib.slots[2] = Some(app);
        lib.encode(&mut data);
        assert_eq!(Library::decode(&data), Some(lib));
        data.copy_within(ENTRY * 2..ENTRY * 3, 0);
        assert!(Library::decode(&data).is_none());
        data[4] = 255;
        assert!(Library::decode(&data).is_none());
    }
}
