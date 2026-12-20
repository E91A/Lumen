mod layout;
mod shared;
mod stack;
use core::ops::Range;
use layout::Layout;
pub use shared::Backing;
use shared::SharedImage;

pub const PAGE: usize = 4096;
pub const MIB: usize = 1024 * 1024;
pub const SIZE: usize = 12 * MIB;
pub const IMAGE_LIMIT: usize = 4 * MIB;
pub const GATES: usize = IMAGE_LIMIT + PAGE;
pub const GATE_BYTES: usize = PAGE * 2;
pub const COMMAND: usize = GATES + GATE_BYTES + PAGE;
pub const CALLBACK_RETURN: usize = GATES + GATE_BYTES - 16;
pub const RUNTIME: usize = COMMAND + PAGE;
pub const THREAD: usize = RUNTIME + 4 * PAGE;
pub const PROCESS: usize = THREAD + PAGE;
pub const TLS_ARRAY: usize = PROCESS + PAGE;
pub const LEGACY: usize = TLS_ARRAY + 2 * PAGE;
pub const TLS_DATA: usize = IMAGE_LIMIT + 0x20000;
pub const TLS_LIMIT: usize = 0x10000;
pub const HEAP: usize = 5 * MIB;
pub const HEAP_SIZE: usize = 5 * MIB;
pub const STACK: usize = SIZE - MIB;
pub const INITIAL_STACK: usize = 16 * PAGE;
const BROWSER_STACK: usize = SIZE - 1792 * 1024;

pub const WORKING: usize = TLS_DATA + TLS_LIMIT + INITIAL_STACK;
const _: () = assert!(LEGACY + PAGE <= TLS_DATA && TLS_DATA + TLS_LIMIT <= HEAP);
const _: () = assert!(HEAP + HEAP_SIZE + PAGE <= BROWSER_STACK && BROWSER_STACK <= STACK);
const SLOTS: usize = SIZE / PAGE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    None,
    Read,
    Data,
    Code,
}

pub struct Space<'a> {
    bytes: &'a mut [u8],
    shared: SharedImage,
    pages: [Access; SLOTS],
    base: u64,
    layout: Layout,
    stack_floor: usize,
    pub(super) resources: Option<(usize, usize)>,
    pub(super) imports: super::api::Imports,
    pub(super) modules: super::pe::Modules,
}

impl<'a> Space<'a> {
    pub fn new(storage: &'a mut [u8]) -> Self {
        assert!((WORKING..=SIZE).contains(&storage.len()) && storage.len().is_multiple_of(PAGE));
        Self {
            bytes: storage,
            shared: SharedImage::default(),
            pages: [Access::None; SLOTS],
            base: 0,
            layout: Layout::Linear,
            stack_floor: STACK,
            resources: None,
            imports: Default::default(),
            modules: Default::default(),
        }
    }

    pub fn dormant() -> Self {
        Self {
            bytes: &mut [],
            shared: SharedImage::default(),
            pages: [Access::None; SLOTS],
            base: 0,
            layout: Layout::Linear,
            stack_floor: STACK,
            resources: None,
            imports: Default::default(),
            modules: Default::default(),
        }
    }

    pub fn backed(&self) -> bool {
        !self.bytes.is_empty()
    }

    pub fn backing_bytes(&self) -> usize {
        self.bytes.len()
    }

    pub fn release(&mut self) -> &'a mut [u8] {
        self.reset(0);
        core::mem::take(&mut self.bytes)
    }

    pub fn base(&self) -> u64 {
        self.base
    }

    pub fn at(&self, offset: usize) -> u64 {
        self.base + offset as u64
    }

    pub(super) fn reset(&mut self, base: u64) {
        self.shared = SharedImage::default();
        self.pages.fill(Access::None);
        self.base = base;
        self.layout = Layout::Linear;
        self.stack_floor = STACK;
        self.resources = None;
        self.imports = Default::default();
        self.modules = Default::default();
    }

    pub(super) fn map(&mut self, start: usize, len: usize, kind: Access) -> bool {
        if !start.is_multiple_of(PAGE) || start >= SIZE || len == 0 || len > SIZE - start {
            return false;
        }
        let end = (start + len).next_multiple_of(PAGE);
        let slots = &mut self.pages[start / PAGE..end / PAGE];
        if slots.iter().any(|a| *a != Access::None) {
            return false;
        }

        let Some(range) = self.layout.range(start, end, &self.shared) else {
            return false;
        };
        let Some(bytes) = self.bytes.get_mut(range) else {
            return false;
        };
        bytes.fill(0);
        slots.fill(kind);
        true
    }

    pub(super) fn pack(&mut self, images: usize) -> Option<()> {
        if !matches!(self.layout, Layout::Linear)
            || self.bytes.len() < WORKING
            || self.pages[HEAP / PAGE..].iter().any(|a| *a != Access::None)
        {
            return None;
        }
        let image = images.checked_next_multiple_of(PAGE)?;
        let records = self.pages[IMAGE_LIMIT / PAGE..HEAP / PAGE]
            .iter()
            .rposition(|a| *a != Access::None)
            .map_or(0, |n| (n + 1) * PAGE);
        let layout = Layout::new(image, records)?;
        if self.pages[image / PAGE..IMAGE_LIMIT / PAGE]
            .iter()
            .any(|a| *a != Access::None)
        {
            return None;
        }
        self.bytes
            .copy_within(IMAGE_LIMIT..IMAGE_LIMIT + records, image);
        self.layout = layout;
        Some(())
    }

    pub fn trim(&mut self) -> &'a mut [u8] {
        let keep = self.layout.required().min(self.bytes.len());
        let (live, extra) = core::mem::take(&mut self.bytes).split_at_mut(keep);
        self.bytes = live;
        extra
    }

    pub fn reserve_in_place(
        &mut self,
        len: usize,
        resize: impl FnOnce(&'a mut [u8], usize) -> &'a mut [u8],
    ) -> bool {
        if self.bytes.len() >= len {
            return true;
        }
        let previous = self.bytes.len();
        self.bytes = resize(core::mem::take(&mut self.bytes), len);
        assert!(self.bytes.len() == previous || self.bytes.len() == len);
        self.bytes.len() == len
    }

    pub fn heap_capacity(&self) -> usize {
        self.layout.capacity()
    }

    pub fn growth(&self, needed: usize) -> Option<usize> {
        let bytes = self.layout.grow(needed)?.required();
        Some(if bytes <= self.bytes.len() { 0 } else { bytes })
    }

    pub fn extend(
        &mut self,
        needed: usize,
        next: &'a mut [u8],
    ) -> Result<&'a mut [u8], &'a mut [u8]> {
        let Some(layout) = self.layout.grow(needed) else {
            return Err(next);
        };
        let old = self.layout.required();
        let k = layout.required();
        if self.bytes.len() < old
            || !(if k > self.bytes.len() {
                next.len() == k
            } else {
                next.is_empty()
            })
        {
            return Err(next);
        }
        let released = if next.is_empty() {
            next
        } else {
            next[..old].copy_from_slice(&self.bytes[..old]);
            core::mem::replace(&mut self.bytes, next)
        };

        self.bytes[old..k].fill(0);
        let first = (HEAP + self.layout.capacity()) / PAGE;
        let end = (HEAP + layout.capacity()) / PAGE;
        self.pages[first..end].fill(Access::Data);
        self.layout = layout;
        Ok(released)
    }

    pub fn mapping(
        &mut self,
    ) -> (
        &mut [u8],
        impl Iterator<Item = (usize, Backing, Access)> + '_,
    ) {
        let layout = self.layout;
        let shared = &self.shared;
        (
            self.bytes,
            self.pages
                .iter()
                .copied()
                .enumerate()
                .filter_map(move |(i, a)| {
                    if a == Access::None {
                        return None;
                    }
                    let va = i * PAGE;
                    let backing = if let Some(page) = shared.page(va) {
                        Backing::SharedImage(page)
                    } else {
                        Backing::Private(
                            layout
                                .offset(va, shared)
                                .expect("mapped virtual page missing backing"),
                        )
                    };
                    Some((va, backing, a))
                }),
        )
    }

    pub fn access(&self, offset: usize) -> Access {
        self.pages
            .get(offset / PAGE)
            .copied()
            .unwrap_or(Access::None)
    }

    fn permitted(&self, va: u64, len: usize, write: bool) -> Option<Range<usize>> {
        let start = usize::try_from(va.checked_sub(self.base)?).ok()?;
        let end = start.checked_add(len)?;
        if end > SIZE || start >= SIZE || self.bytes.is_empty() {
            return None;
        }
        if len > 0
            && self.pages[start / PAGE..=(end - 1) / PAGE]
                .iter()
                .any(|&a| a == Access::None || write && a != Access::Data)
        {
            return None;
        }
        Some(start..end)
    }

    fn range(&self, va: u64, len: usize, write: bool) -> Option<Range<usize>> {
        let span = self.permitted(va, len, write)?;
        self.layout
            .range(span.start, span.end, &self.shared)
            .filter(|r| r.end <= self.bytes.len())
    }

    pub(super) fn initialize(&mut self, offset: usize, data: &[u8]) -> Option<()> {
        let range = self.range(self.base.checked_add(offset as u64)?, data.len(), false)?;
        self.bytes[range].copy_from_slice(data);
        Some(())
    }

    pub fn read(&self, va: u64, len: usize) -> Option<&[u8]> {
        if !self.shared.is_empty() && len != 0 {
            let offset = usize::try_from(va.checked_sub(self.base)?).ok()?;
            if let Some(bytes) = self.shared.read(offset, len) {
                return Some(bytes);
            }
        }
        self.bytes.get(self.range(va, len, false)?)
    }

    pub fn read_into(&self, va: u64, target: &mut [u8]) -> Option<()> {
        if let Some(data) = self.read(va, target.len()) {
            target.copy_from_slice(data);
            return Some(());
        }
        if self.shared.is_empty() {
            return None;
        }
        let span = self.permitted(va, target.len(), false)?;
        let mut filled = 0;
        while filled < target.len() {
            let at = span.start + filled;
            let len = (PAGE - at % PAGE).min(target.len() - filled);
            let data = self.read(self.at(at), len)?;
            target[filled..filled + len].copy_from_slice(data);
            filled += len;
        }
        Some(())
    }

    pub fn writable(&self, va: u64, len: usize) -> bool {
        self.range(va, len, true).is_some()
    }

    pub fn write(&mut self, va: u64, data: &[u8]) -> Option<()> {
        let range = self.range(va, data.len(), true)?;
        self.bytes[range].copy_from_slice(data);
        Some(())
    }

    pub(super) fn zero(&mut self, va: u64, len: usize) -> Option<()> {
        let range = self.range(va, len, true)?;
        self.bytes[range].fill(0);
        Some(())
    }

    pub(super) fn fill(&mut self, address: u64, length: usize, value: u8) -> Option<()> {
        let r = self.range(address, length, true)?;
        self.bytes[r].fill(value);
        Some(())
    }

    pub(super) fn lowercase(&mut self, addr: u64, length: usize) -> Option<()> {
        let r = self.range(addr, length, true)?;
        self.bytes[r].make_ascii_lowercase();
        Some(())
    }

    pub(super) fn copy(&mut self, to: u64, from: u64, length: usize) -> Option<()> {
        let dst = self.range(to, length, true)?;
        let src = self.range(from, length, false)?;
        self.bytes.copy_within(src, dst.start);
        Some(())
    }

    pub(super) fn user_code(&self, va: u64) -> bool {
        va.checked_sub(self.base).is_some_and(|off| {
            off < IMAGE_LIMIT as u64 && self.access(off as usize) == Access::Code
        })
    }

    pub fn read_u32(&self, va: u64) -> Option<u32> {
        Some(u32::from_le_bytes(self.read(va, 4)?.try_into().ok()?))
    }

    pub fn read_u64(&self, va: u64) -> Option<u64> {
        Some(u64::from_le_bytes(self.read(va, 8)?.try_into().ok()?))
    }

    pub fn c_str(&self, va: u64, limit: usize) -> Option<&[u8]> {
        let start = usize::try_from(va.checked_sub(self.base)?).ok()?;

        let mut offset = start;
        let end = start.checked_add(limit)?.min(SIZE);
        while offset < end && self.access(offset) != Access::None {
            let until = (offset + 1).next_multiple_of(PAGE).min(end);
            if let Some(n) = self
                .read(self.at(offset), until - offset)?
                .iter()
                .position(|&b| b == 0)
            {
                return self.read(va, offset + n - start);
            }
            offset = until;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    #[test]
    fn entire_range_must_have_permission() {
        let mut bytes = vec![0; SIZE];
        let mut app = Space::new(&mut bytes);
        app.reset(0x140000000);
        assert!(app.map(0, PAGE, Access::Data));
        assert!(app.map(PAGE, PAGE, Access::Code));
        assert!(app.write(app.at(PAGE - 1), b"x").is_some());
        assert!(app.write(app.at(PAGE - 1), b"xx").is_none());
        assert!(app.read(app.at(PAGE - 1), 2).is_some());
        assert!(app.read(app.at(PAGE * 2 - 1), 2).is_none());
        assert!(app.read(u64::MAX, usize::MAX).is_none());
        assert!(app.read(0, 0).is_none());
        assert!(!app.map(0, 1, Access::Read));
    }

    #[test]
    fn recycling_clears_all_bytes_including_padding() {
        let mut bytes = vec![0; SIZE];
        let mut app = Space::new(&mut bytes);
        app.reset(0x140000000);
        assert!(app.map(0, PAGE, Access::Data));
        app.write(app.at(0), b"old process").unwrap();
        app.reset(0x140000000);
        assert!(app.read(app.at(0), 1).is_none());
        assert!(app.map(0, 1, Access::Read));
        assert_eq!(app.read(app.at(0), 11).unwrap(), [0; 11]);
    }
}
