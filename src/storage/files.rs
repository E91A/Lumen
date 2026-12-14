use super::{exfat, fat32, ntfs, partitions::Partitions, Device, Result, SECTOR};
use crate::fixed::Text;

pub(super) type Block = [u8; SECTOR];
pub type Name = Text<60>;
pub const MAX_ENTRIES: usize = 128;
pub const MAX_FILE: usize = 4 * 1024 * 1024;

pub trait Reader {
    fn sectors(&self) -> u64;

    fn read(&mut self, lba: u64, dst: &mut [u8]) -> Result<()>;
}
impl<D: Device> Reader for D {
    fn sectors(&self) -> u64 {
        Device::sectors(self)
    }

    fn read(&mut self, lba: u64, dst: &mut [u8]) -> Result<()> {
        Device::read(self, lba, dst)
    }
}

pub(super) fn u16_at(b: &[u8], p: usize) -> u16 {
    u16::from_le_bytes([b[p], b[p + 1]])
}

pub(super) fn u32_at(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]])
}

pub(super) fn u64_at(b: &[u8], p: usize) -> u64 {
    u64::from(u32_at(b, p)) | (u64::from(u32_at(b, p + 4)) << 32)
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Volume,
    Folder,
    Executable,
    Text,
    Html,
    #[default]
    Other,
}

impl Kind {
    pub fn container(self) -> bool {
        matches!(self, Self::Volume | Self::Folder)
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Folder => "Folder",
            Self::Volume => "Storage volume",
            Self::Executable => "Windows app",
            Self::Text => "Text document",
            Self::Html => "Web page",
            Self::Other => "File",
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Entry {
    pub name: Name,
    pub size: usize,
    pub kind: Kind,

    pub(super) cluster: u32,
    pub(super) sequence: u16,
    pub(super) parent: u64,
    pub(super) linear: bool,
    pub(super) initialized: usize,
}

impl Entry {
    pub(super) fn cluster(self) -> u32 {
        self.cluster
    }

    pub(super) fn file(name: Name, directory: bool, size: usize, cluster: u32) -> Self {
        let suffix = name
            .as_str()
            .rsplit_once('.')
            .map(|(_, ext)| ext)
            .unwrap_or_default();
        let kind = if directory {
            Kind::Folder
        } else if suffix.eq_ignore_ascii_case("exe") {
            Kind::Executable
        } else if ["html", "htm"]
            .iter()
            .any(|ext| suffix.eq_ignore_ascii_case(ext))
        {
            Kind::Html
        } else if [
            "txt", "md", "log", "ini", "csv", "json", "css", "js", "ts", "rs", "cpp", "py", "xml",
            "yaml", "toml",
        ]
        .iter()
        .any(|ext| suffix.eq_ignore_ascii_case(ext))
        {
            Kind::Text
        } else {
            Kind::Other
        };
        Self {
            name,
            size,
            kind,
            cluster,
            initialized: size,
            ..Self::default()
        }
    }

    pub(super) fn disk(name: Name, index: usize) -> Self {
        Self {
            name,
            kind: Kind::Volume,
            cluster: index as u32,
            ..Self::default()
        }
    }
}

pub struct Directory {
    entries: [Entry; MAX_ENTRIES],
    count: usize,
    pub truncated: bool,
    pub path: Text<192>,
}

impl Default for Directory {
    fn default() -> Self {
        Self {
            entries: [Entry::default(); MAX_ENTRIES],
            count: 0,
            truncated: false,
            path: Text::new(),
        }
    }
}
impl Directory {
    pub fn entries(&self) -> &[Entry] {
        &self.entries[..self.count]
    }

    pub(super) fn alphabetical(&mut self) {
        self.entries[..self.count].sort_unstable_by(|a, b| {
            let lower = |byte: u8| byte.to_ascii_lowercase();
            b.kind.container().cmp(&a.kind.container()).then_with(|| {
                a.name
                    .as_str()
                    .bytes()
                    .map(lower)
                    .cmp(b.name.as_str().bytes().map(lower))
            })
        });
    }

    pub(super) fn push(&mut self, entry: Entry) -> bool {
        if self.count == MAX_ENTRIES {
            self.truncated = true;
            return false;
        }
        self.entries[self.count] = entry;
        self.count += 1;
        true
    }
}

pub(super) fn valid_char(c: char) -> bool {
    !c.is_control()
        && !matches!(c,'/'|'\\'|':'|'*'|'?'|'"'|'<'|'>'|'|'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'..='\u{200f}'|'\u{feff}')
}

pub(super) fn finish(name: Name) -> Option<Name> {
    let s = name.as_str();
    if s.is_empty() || s.ends_with(['.', ' ']) || s.starts_with(' ') {
        return None;
    }
    Some(name)
}

pub(super) fn utf16(units: impl Iterator<Item = u16>) -> Option<Name> {
    let mut name = Name::new();
    for decoded in char::decode_utf16(units) {
        let ch = decoded.ok()?;
        if !valid_char(ch) || ch == '\u{ffff}' || !name.push(ch) {
            return None;
        }
    }
    finish(name)
}

#[derive(Clone, Copy)]
pub(super) enum Volume {
    Fat32(fat32::Volume),
    ExFat(exfat::Volume),
    Ntfs(ntfs::Volume),
}

pub(super) fn scan(d: &mut impl Reader, mut visit: impl FnMut(Volume)) -> Result<()> {
    let parts = Partitions::scan(d)?;
    for &range in parts.items() {
        let mut b = [0; SECTOR];
        if d.read(range.start, &mut b).is_err() {
            continue;
        }
        if &b[3..11] == b"NTFS    " {
            if let Ok(volume) = ntfs::Volume::mount(d, range, &b) {
                visit(Volume::Ntfs(volume));
            }
        } else if &b[3..11] == b"EXFAT   " {
            if let Ok(volume) = exfat::Volume::mount(d, range, &b) {
                visit(Volume::ExFat(volume));
            }
        } else if let Ok(volume) = fat32::Volume::mount(range, &b) {
            visit(Volume::Fat32(volume));
        }
    }
    Ok(())
}

impl Volume {
    pub fn format(&self) -> &'static str {
        match self {
            Self::Fat32(_) => "FAT32",
            Self::ExFat(_) => "exFAT",
            Self::Ntfs(_) => "NTFS",
        }
    }

    pub fn label(&self) -> &Name {
        match self {
            Self::Fat32(v) => &v.label,
            Self::ExFat(v) => &v.label,
            Self::Ntfs(v) => &v.label,
        }
    }

    pub fn read_dir(&self, d: &mut impl Reader, folder: Option<Entry>) -> Result<Directory> {
        match self {
            Self::Fat32(v) => v.read_dir(d, folder),
            Self::ExFat(v) => v.read_dir(d, folder),
            Self::Ntfs(v) => v.read_dir(d, folder),
        }
    }

    pub fn read_file(&self, d: &mut impl Reader, entry: Entry, out: &mut [u8]) -> Result<()> {
        match self {
            Self::Fat32(v) => v.read_file(d, entry, out),
            Self::ExFat(v) => v.read_file(d, entry, out),
            Self::Ntfs(v) => v.read_file(d, entry, out),
        }
    }
}
