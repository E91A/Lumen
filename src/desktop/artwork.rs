use super::{files::Item, Context};
use crate::{
    compat::{
        catalog::MAX_PROGRAMS,
        pe::{read_icon, ICON_PIXELS},
    },
    profile::library,
    storage::files::{Kind, MAX_ENTRIES},
    ui::{Canvas, Rect},
};

const SAVED: usize = MAX_PROGRAMS;
const DRIVE: usize = SAVED + library::LIMIT;
const GROUP: usize = 5;
const GROUP_PIXELS: usize = GROUP * ICON_PIXELS;

pub struct ProgramIcons<'a> {
    local: &'a mut [u32],
    drive: [Option<&'a mut [u32]>; MAX_ENTRIES.div_ceil(GROUP)],
}

impl<'a> ProgramIcons<'a> {
    pub const PIXELS: usize = DRIVE * ICON_PIXELS;

    pub fn new(buffer: &'a mut [u32]) -> Self {
        buffer.fill(0);
        Self {
            local: buffer,
            drive: core::array::from_fn(|_| None),
        }
    }

    fn set(&mut self, slot: usize, bytes: &[u8]) -> bool {
        self.local
            .chunks_exact_mut(ICON_PIXELS)
            .nth(slot)
            .is_some_and(|p| read_icon(bytes, p))
    }

    pub fn bundled(&mut self, slot: usize, binary: &[u8]) -> bool {
        slot < MAX_PROGRAMS && self.set(slot, binary)
    }

    pub fn saved(&mut self, slot: usize, bytes: &[u8]) {
        if slot < library::LIMIT {
            self.set(SAVED + slot, bytes);
        }
    }

    pub fn drive(
        &mut self,
        id: usize,
        bytes: &[u8],
        allocate: impl FnOnce(usize) -> Option<&'a mut [u32]>,
    ) {
        if id >= MAX_ENTRIES {
            return;
        }
        let group = &mut self.drive[id / GROUP];
        let offset = id % GROUP * ICON_PIXELS;
        if let Some(pixels) = group {
            read_icon(bytes, &mut pixels[offset..offset + ICON_PIXELS]);
            return;
        }
        let mut icon = [0; ICON_PIXELS];
        if read_icon(bytes, &mut icon) {
            if let Some(pixels) = allocate(GROUP_PIXELS) {
                pixels[..GROUP_PIXELS].fill(0);
                pixels[offset..offset + ICON_PIXELS].copy_from_slice(&icon);
                *group = Some(pixels);
            }
        }
    }

    pub fn clear_drive(&mut self, mut release: impl FnMut(&'a mut [u32])) {
        for group in &mut self.drive {
            if let Some(pixels) = group.take() {
                release(pixels);
            }
        }
    }

    pub fn clear_saved(&mut self) {
        if let Some(items) = self.local.get_mut(SAVED * ICON_PIXELS..DRIVE * ICON_PIXELS) {
            items.fill(0);
        }
    }

    fn get(&self, item: Item) -> Option<&[u32]> {
        let slot = match item {
            Item::Executable(i) if i < MAX_PROGRAMS => i,
            Item::Saved(i) if i < library::LIMIT => SAVED + i,
            Item::Stored(i, Kind::Executable) if i < MAX_ENTRIES => {
                return self.drive[i / GROUP]
                    .as_deref()?
                    .chunks_exact(ICON_PIXELS)
                    .nth(i % GROUP);
            }
            _ => return None,
        };
        self.local.chunks_exact(ICON_PIXELS).nth(slot)
    }
}

impl Item {
    pub(super) fn artwork(self, c: &mut Canvas<'_>, area: Rect, ctx: &Context<'_>) -> bool {
        ctx.media
            .icons
            .and_then(|items| items.get(self))
            .is_some_and(|p| c.program_icon(area, p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_drive_icons_do_not_allocate_and_navigation_releases_groups() {
        let mut icons = ProgramIcons::new(&mut []);
        icons.drive(0, b"not an executable", |_| panic!("unexpected allocation"));
        icons.drive(MAX_ENTRIES, &[], |_| panic!("invalid index"));
        let mut buffer = [1u32; GROUP_PIXELS];
        icons.drive[1] = Some(&mut buffer);
        assert!(icons.get(Item::Stored(GROUP, Kind::Executable)).is_some());
        assert!(icons.get(Item::Stored(0, Kind::Executable)).is_none());
        let mut released = 0;
        icons.clear_drive(|pixels| released += pixels.len());
        icons.clear_drive(|_| panic!("double release"));
        assert_eq!(released, GROUP_PIXELS);
        assert!(icons.get(Item::Stored(GROUP, Kind::Executable)).is_none());
    }
}
