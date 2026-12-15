use super::{
    files::{self, Directory, Entry, Kind, Name, Reader, Volume},
    Error, Result,
};
use crate::{fixed::Text, text};
use core::fmt::Write;

const MOUNTS: usize = 16;
const DEPTH: usize = 16;

#[derive(Clone, Copy)]
struct Mount {
    drive: usize,
    volume: Volume,
    title: Name,
}

#[derive(Default)]
pub struct Explorer {
    mounts: [Option<Mount>; MOUNTS],
    count: usize,
    active: Option<Mount>,
    path: [Entry; DEPTH],
    depth: usize,
    view: Directory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Scan,
    Up,
    Open(usize),
    Preview(usize),
    Check(usize),
}

impl Explorer {
    pub fn view(&self) -> &Directory {
        &self.view
    }

    pub fn scan<D: Reader>(&mut self, devices: &mut [Option<D>]) {
        *self = Self::default();
        for (drive, d) in devices.iter_mut().enumerate() {
            let Some(d) = d else {
                continue;
            };
            let _ = files::scan(d, |volume| {
                if self.count >= MOUNTS {
                    return;
                }
                let label = volume.label().as_str();
                let title = if label.is_empty() {
                    text!(60, "Drive {}  ·  {}", self.count + 1, volume.format())
                } else {
                    text!(
                        60,
                        "{}  ·  {}  ·  Drive {}",
                        label,
                        volume.format(),
                        self.count + 1
                    )
                };
                self.mounts[self.count] = Some(Mount {
                    drive,
                    volume,
                    title,
                });
                self.count += 1;
            });
        }
        self.root();
    }

    fn root(&mut self) {
        self.view = Directory::default();
        self.active = None;
        self.depth = 0;
        for (i, d) in self.mounts.iter().flatten().enumerate() {
            self.view.push(Entry::disk(d.title, i));
        }
    }

    fn list<D: Reader>(
        &mut self,
        drives: &mut [Option<D>],
        mount: Mount,
        depth: usize,
    ) -> Result<()> {
        let d = drives
            .get_mut(mount.drive)
            .and_then(Option::as_mut)
            .ok_or(Error::Read)?;
        let folder = depth.checked_sub(1).and_then(|i| self.path.get(i)).copied();
        let mut next = mount.volume.read_dir(d, folder)?;
        let mut title = Text::<192>::from_str_lossy(mount.title.as_str());
        for e in &self.path[..depth] {
            if title.len() + e.name.len() + 5 > 192 {
                title = Text::from_str_lossy("…");
            }
            let _ = write!(title, "  /  {}", e.name.as_str());
        }
        next.path = title;
        self.active = Some(mount);
        self.depth = depth;
        self.view = next;
        Ok(())
    }

    pub fn up<D: Reader>(&mut self, devices: &mut [Option<D>]) -> Result<()> {
        if let (Some(mount), Some(level)) = (self.active, self.depth.checked_sub(1)) {
            self.list(devices, mount, level)
        } else {
            self.root();
            Ok(())
        }
    }

    pub fn enter<D: Reader>(&mut self, devices: &mut [Option<D>], id: usize) -> Result<()> {
        let e = *self.view.entries().get(id).ok_or(Error::Layout)?;
        match e.kind {
            Kind::Volume if self.active.is_none() => {
                let mount = self
                    .mounts
                    .get(e.cluster() as usize)
                    .copied()
                    .flatten()
                    .ok_or(Error::Layout)?;
                self.list(devices, mount, 0)
            }
            Kind::Folder => {
                let mount = self.active.ok_or(Error::Layout)?;
                if self.depth >= DEPTH
                    || self.path[..self.depth]
                        .iter()
                        .any(|old| old.cluster() == e.cluster())
                {
                    return Err(Error::Layout);
                }
                self.path[self.depth] = e;
                self.list(devices, mount, self.depth + 1)
            }
            _ => Err(Error::Layout),
        }
    }

    pub fn read<D: Reader>(
        &self,
        devices: &mut [Option<D>],
        id: usize,
        dst: &mut [u8],
    ) -> Result<()> {
        let e = *self.view.entries().get(id).ok_or(Error::Layout)?;
        let mount = self.active.ok_or(Error::Layout)?;
        let drive = devices
            .get_mut(mount.drive)
            .and_then(Option::as_mut)
            .ok_or(Error::Read)?;
        mount.volume.read_file(drive, e, dst)
    }
}
