use super::{files::Item, Context};
use crate::{
    compat::{
        catalog::MAX_PROGRAMS,
        pe::{read_icon, ICON_PIXELS},
        App,
    },
    profile::library,
    storage::files::{Kind, MAX_ENTRIES},
    ui::{Canvas, Rect},
};

const SAVED: usize = MAX_PROGRAMS;
const DRIVE: usize = SAVED + library::LIMIT;

pub struct ProgramIcons<'a>(&'a mut [u32]);
impl<'a> ProgramIcons<'a> {
    pub const PIXELS: usize = (DRIVE + MAX_ENTRIES) * ICON_PIXELS;

    pub fn new(buffer: &'a mut [u32]) -> Self {
        buffer.fill(0);
        Self(buffer)
    }

    fn set(&mut self, slot: usize, bytes: &[u8]) -> bool {
        self.0
            .chunks_exact_mut(ICON_PIXELS)
            .nth(slot)
            .is_some_and(|p| read_icon(bytes, p))
    }

    pub fn catalogue(&mut self, apps: &[App]) -> usize {
        let mut count = 0;
        for (i, &app) in apps.iter().take(MAX_PROGRAMS).enumerate() {
            if app.intact() && self.set(i, app.binary) {
                count += 1;
            }
        }
        count
    }

    pub fn saved(&mut self, slot: usize, bytes: &[u8]) {
        if slot < library::LIMIT {
            self.set(SAVED + slot, bytes);
        }
    }

    pub fn drive(&mut self, id: usize, bytes: &[u8]) {
        if id < MAX_ENTRIES {
            self.set(DRIVE + id, bytes);
        }
    }

    pub fn clear_drive(&mut self) {
        if let Some(items) = self.0.get_mut(DRIVE * ICON_PIXELS..) {
            items.fill(0);
        }
    }

    pub fn clear_saved(&mut self) {
        if let Some(items) = self.0.get_mut(SAVED * ICON_PIXELS..DRIVE * ICON_PIXELS) {
            items.fill(0);
        }
    }

    fn get(&self, item: Item) -> Option<&[u32]> {
        let slot = match item {
            Item::Executable(i) if i < MAX_PROGRAMS => i,
            Item::Saved(i) if i < library::LIMIT => SAVED + i,
            Item::Stored(i, Kind::Executable) if i < MAX_ENTRIES => DRIVE + i,
            _ => return None,
        };
        self.0.chunks_exact(ICON_PIXELS).nth(slot)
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
