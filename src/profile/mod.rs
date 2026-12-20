pub mod journal;
pub mod library;
pub mod vault;

use crate::fixed::Text;

pub const MAX_NOTES: usize = 8;
pub const CAPACITY: usize = 3072;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub title: Text<48>,
    pub body: Text<CAPACITY>,
}

impl Note {
    const EMPTY: Self = Self {
        title: Text::new(),
        body: Text::new(),
    };

    fn new(name: &str, body: &str) -> Self {
        Self {
            title: Text::from_str_lossy(name),
            body: Text::from_str_lossy(body),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub wallpaper: u8,
    pub dark: bool,
    pub french: bool,
    pub web_french: bool,
    pub list_view: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            wallpaper: 0,
            dark: true,
            french: false,
            web_french: false,
            list_view: false,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Profile {
    pub preferences: Preferences,
    pub programs: library::Library,
    notes: [Note; MAX_NOTES],
    count: usize,
}

impl Default for Profile {
    fn default() -> Self {
        let mut notes = [Note::EMPTY; MAX_NOTES];
        notes[0] = Note::new("Welcome to Lumen", include_str!("welcome.txt").trim_end());
        notes[1] = Note::new(
            "Keyboard shortcuts",
            include_str!("shortcuts.txt").trim_end(),
        );
        Self {
            notes,
            count: 2,
            preferences: Preferences::default(),
            programs: Default::default(),
        }
    }
}

impl Profile {
    pub fn notes(&self) -> &[Note] {
        &self.notes[..self.count]
    }

    pub fn edit(&mut self, id: usize) -> Option<&mut Note> {
        self.notes[..self.count].get_mut(id)
    }

    pub fn create(&mut self) -> Option<usize> {
        if self.count == MAX_NOTES {
            return None;
        }
        let idx = self.count;
        let mut i = 1;
        loop {
            let name = crate::text!(48, "Untitled {}", i);
            if !self.notes().iter().any(|n| n.title == name) {
                self.notes[idx] = Note {
                    title: name,
                    ..Note::EMPTY
                };
                break;
            }
            i += 1;
        }
        self.count += 1;
        Some(idx)
    }

    pub fn remove(&mut self, id: usize) -> bool {
        if self.count <= 1 || id >= self.count {
            return false;
        }
        self.notes.copy_within(id + 1..self.count, id);
        self.count -= 1;
        self.notes[self.count] = Note::EMPTY;
        true
    }
}
