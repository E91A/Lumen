use super::Headers;
use crate::compat::memory::{Access, Space, PAGE, THREAD, TLS_ARRAY, TLS_DATA, TLS_LIMIT};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadCallbacks {
    entries: [u64; 32],
    modules: [u64; 32],
    entry_points: u32,
    count: usize,
}

impl ThreadCallbacks {
    pub fn entries(&self) -> &[u64] {
        &self.entries[..self.count]
    }

    pub(super) fn push(&mut self, base: u64, entry: u64, main: bool) -> Option<()> {
        *self.entries.get_mut(self.count)? = entry;
        self.modules[self.count] = base;
        if main {
            self.entry_points |= 1 << self.count;
        }
        self.count += 1;
        Some(())
    }

    pub(crate) fn sequence(
        &self,
        detach: bool,
        mut visit: impl FnMut(u64, u64, bool) -> Option<()>,
    ) -> Option<()> {
        let invoke = |i: usize, visit: &mut dyn FnMut(u64, u64, bool) -> Option<()>| {
            visit(
                self.modules[i],
                self.entries[i],
                self.entry_points & (1 << i) != 0,
            )
        };
        if !detach {
            for i in 0..self.count {
                invoke(i, &mut visit)?;
            }
        } else {
            let mut end = self.count;
            while end > 0 {
                let base = self.modules[end - 1];
                let mut start = end - 1;
                while start > 0 && self.modules[start - 1] == base {
                    start -= 1;
                }
                let main = self.entry_points & (1 << (end - 1)) != 0;
                if main {
                    invoke(end - 1, &mut visit)?;
                }
                for i in start..end - usize::from(main) {
                    invoke(i, &mut visit)?;
                }
                end = start;
            }
        }
        Some(())
    }
}

pub(super) fn prepare(
    space: &mut Space<'_>,
    header: &Headers<'_>,
    start: usize,
    slot: usize,
    callbacks: &mut ThreadCallbacks,
) -> Option<()> {
    let dir = header.thread_local;
    if dir.len == 0 {
        return Some(());
    }
    let abi = header.abi;
    let width = abi.width();
    let record_len = 4 * width + 8;

    if dir.len < record_len {
        if width != 8 || dir.len != 24 {
            return None;
        }
        let present = header.sections().flatten().any(|s| {
            s.access != Access::Code
                && s.rva <= dir.offset
                && dir.offset + record_len <= s.rva + s.data.len()
        });
        if !present {
            return None;
        }
    }
    if !dir.offset.is_multiple_of(width) {
        return None;
    }
    let read = |n| abi.pointer(space, space.at(start + dir.offset + n * width));
    let first = read(0usize)?;
    let end = read(1usize)?;
    let index = read(2usize)?;
    let list = read(3usize)?;
    let padding = space.read_u32(space.at(start + dir.offset + 4 * width))? as usize;
    let flags = space.read_u32(space.at(start + dir.offset + 4 * width + 4))?;
    let boundary = space.at(start + header.size);
    let base = space.at(start);
    if flags & !0x00f0_0000 != 0
        || flags >> 20 == 15
        || index < base
        || index.checked_add(4)? > boundary
        || !index.is_multiple_of(4)
        || !space.writable(index, 4)
    {
        return None;
    }
    let bytes = usize::try_from(end.checked_sub(first)?).ok()?;
    if (first != 0 || end != 0) && (first < base || end > boundary) {
        return None;
    }
    let total = bytes.checked_add(padding)?;
    if total > TLS_LIMIT {
        return None;
    }
    if list != 0 {
        if list < base || !list.is_multiple_of(width as u64) {
            return None;
        }
        let mut count = 0;
        loop {
            let at = list.checked_add((count * width) as u64)?;
            if at.checked_add(width as u64)? > boundary {
                return None;
            }
            let target = abi.pointer(space, at)?;
            if target == 0 {
                break;
            }
            if target < base || target >= boundary || !space.user_code(target) {
                return None;
            }
            callbacks.push(base, target, false)?;
            count += 1;
        }
    }

    let data = TLS_DATA + TLS_LIMIT * slot;
    if space.access(TLS_ARRAY) == Access::None {
        if !space.map(TLS_ARRAY, PAGE, Access::Data) {
            return None;
        }
        abi.put_pointer(space, THREAD + 11 * width, space.at(TLS_ARRAY))?;
    }
    if !space.map(data, total.max(1), Access::Data) {
        return None;
    }
    if bytes != 0 {
        space.copy(space.at(data), first, bytes)?;
    }
    abi.put_pointer(space, TLS_ARRAY + slot * width, space.at(data))?;
    space.write(index, &(slot as u32).to_le_bytes())?;
    Some(())
}

const _: () = assert!(
    TLS_DATA + TLS_LIMIT * (1 + super::collection::LIBRARIES) <= crate::compat::memory::HEAP
);
