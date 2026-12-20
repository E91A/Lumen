use super::{library, Note, Preferences, Profile, MAX_NOTES};
use crate::fixed::Text;

pub const SECTOR: usize = 512;
pub const SLOT: usize = 32 * 1024;
const BASE_VERSION: u32 = 1;
const LIBRARY_VERSION: u32 = 2;
const WEB_LANGUAGE: usize = 28;
const _: () = assert!(SECTOR + 5 + MAX_NOTES * (48 + super::CAPACITY + 4) + library::SIZE <= SLOT);
const MAGIC: &[u8; 8] = b"LUMENPF1";

use crate::checksum::crc32;

pub fn encode(profile: &Profile, generation: u64, slot: &mut [u8; SLOT]) -> usize {
    slot.fill(0);
    slot[4..12].copy_from_slice(MAGIC);
    let version = if profile.programs.count() == 0 {
        BASE_VERSION
    } else {
        LIBRARY_VERSION
    };
    slot[12..16].copy_from_slice(&version.to_le_bytes());
    slot[16..24].copy_from_slice(&generation.to_le_bytes());
    let p = profile.preferences;
    slot[WEB_LANGUAGE] = p.web_french as u8;
    slot[SECTOR..SECTOR + 5].copy_from_slice(&[
        p.wallpaper,
        p.dark as u8,
        p.french as u8,
        p.list_view as u8,
        profile.count as u8,
    ]);
    let mut end = SECTOR + 5;
    for note in profile.notes() {
        for s in [note.title.as_str(), note.body.as_str()] {
            slot[end..end + 2].copy_from_slice(&(s.len() as u16).to_le_bytes());
            end += 2;
            slot[end..end + s.len()].copy_from_slice(s.as_bytes());
            end += s.len();
        }
    }
    if version == LIBRARY_VERSION {
        profile.programs.encode(&mut slot[end..end + library::SIZE]);
        end += library::SIZE;
    }
    slot[24..28].copy_from_slice(&(end as u32).to_le_bytes());
    let crc = crc32(&slot[4..end]);
    slot[..4].copy_from_slice(&crc.to_le_bytes());
    end.div_ceil(SECTOR)
}

fn field<const N: usize>(stream: &mut &[u8]) -> Option<Text<N>> {
    let n = u16::from_le_bytes(stream.get(..2)?.try_into().ok()?) as usize;
    if n > N {
        return None;
    }
    let s = core::str::from_utf8(stream.get(2..2 + n)?).ok()?;
    *stream = &stream[2 + n..];
    Some(Text::from_str_lossy(s))
}

pub fn decode(slot: &[u8; SLOT]) -> Option<(u64, Profile)> {
    let version = u32::from_le_bytes(slot[12..16].try_into().ok()?);
    if &slot[4..12] != MAGIC || !matches!(version, BASE_VERSION | LIBRARY_VERSION) {
        return None;
    }
    let generation = u64::from_le_bytes(slot[16..24].try_into().ok()?);
    let end = u32::from_le_bytes(slot[24..28].try_into().ok()?) as usize;
    if !(SECTOR + 5..=SLOT).contains(&end) || generation == 0 {
        return None;
    }
    if crc32(&slot[4..end]).to_le_bytes() != slot[..4] {
        return None;
    }
    let [wallpaper, dark, french, list_view, count]: [u8; 5] =
        slot[SECTOR..SECTOR + 5].try_into().ok()?;
    if wallpaper > 2
        || dark > 1
        || french > 1
        || slot[WEB_LANGUAGE] > 1
        || list_view > 1
        || !(1..=MAX_NOTES).contains(&(count as usize))
    {
        return None;
    }
    let mut result = Profile {
        preferences: Preferences {
            wallpaper,
            dark: dark != 0,
            french: french != 0,
            web_french: slot[WEB_LANGUAGE] != 0,
            list_view: list_view != 0,
        },
        count: count as usize,
        programs: Default::default(),
        notes: [Note::EMPTY; MAX_NOTES],
    };
    let mut stream = &slot[SECTOR + 5..end];
    for note in &mut result.notes[..count as usize] {
        note.title = field(&mut stream)?;
        note.body = field(&mut stream)?;
        if note.title.as_str().chars().any(char::is_control) {
            return None;
        }
    }
    if version == LIBRARY_VERSION {
        result.programs = library::Library::decode(stream)?;
    } else if !stream.is_empty() {
        return None;
    }
    Some((generation, result))
}

pub fn latest(a: &[u8; SLOT], b: &[u8; SLOT]) -> Option<(u64, Profile)> {
    match (decode(a), decode(b)) {
        (Some(a), Some(b)) => Some(if a.0 >= b.0 { a } else { b }),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torn_write_preserves_previous_generation() {
        let mut a = [0; SLOT];
        let mut b = [0; SLOT];
        let mut p = Profile::default();
        p.preferences.french = true;
        encode(&p, 1, &mut a);
        p.edit(1).unwrap().body.push('é');
        encode(&p, 2, &mut b);
        assert_eq!(latest(&a, &b).unwrap(), (2, p));
        for offset in [0, 5, 17, 26, SECTOR, SECTOR + 55] {
            b[offset] ^= 0x44;
            assert_eq!(latest(&a, &b).unwrap().0, 1);
            b[offset] ^= 0x44;
        }
        b[..SECTOR].fill(0);
        assert_eq!(latest(&a, &b).unwrap().0, 1);
    }

    #[test]
    fn web_language_is_independent_of_keyboard_and_checked_by_the_journal() {
        let mut slot = [0; SLOT];
        let mut profile = Profile::default();
        profile.preferences.web_french = true;
        encode(&profile, 1, &mut slot);
        assert_eq!(decode(&slot), Some((1, profile)));
        slot[WEB_LANGUAGE] = 0;
        assert!(decode(&slot).is_none());
    }

    #[test]
    fn maximum_notebook_fits_one_slot() {
        let mut p = Profile::default();
        while p.create().is_some() {}
        for note in &mut p.notes {
            note.body = Text::from_str_lossy(&"x".repeat(super::super::CAPACITY));
            note.title = Text::from_str_lossy(&"y".repeat(48));
        }
        let mut a = [0; SLOT];
        assert!(encode(&p, 9, &mut a) <= SLOT / SECTOR);
        let (generation, saved) = decode(&a).unwrap();
        assert_eq!(generation, 9);
        assert_eq!(saved, p);
        assert!(p.remove(0));
        assert!(!p.remove(MAX_NOTES));
    }
}
