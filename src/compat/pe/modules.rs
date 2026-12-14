use super::{
    collection::{Collection, LIBRARIES},
    exports::Module,
    link, relocate, thread_local, Error, Headers, Result, ThreadCallbacks,
};
use crate::{
    compat::memory::{Access, Space, IMAGE_LIMIT},
    fixed::Text,
};

pub(super) struct Images<'a> {
    header: [Headers<'a>; LIBRARIES + 1],
    order: [usize; LIBRARIES + 1],
    count: usize,
    pub total: usize,
}

fn map(space: &mut Space<'_>, start: usize, h: &Headers<'_>) -> Result<()> {
    if start + h.size > IMAGE_LIMIT {
        return Err(Error::LibraryLimit);
    }
    if !space.map(start, h.header_size, Access::Read) {
        return Err(Error::Layout);
    }
    space
        .initialize(start, &h.source[..h.header_size])
        .ok_or(Error::Layout)?;
    for s in h.sections() {
        let s = s?;
        if !space.map(start + s.rva, s.length, s.access) {
            return Err(Error::Layout);
        }
        space
            .initialize(start + s.rva, s.data)
            .ok_or(Error::Layout)?;
        let r = h.resources;
        if start == 0
            && r.len > 0
            && s.access == Access::Read
            && r.offset >= s.rva
            && r.offset + r.len <= s.rva + s.data.len()
        {
            space.resources = Some((r.offset, r.len));
        }
    }
    if (start == 0 || h.entry != 0) && space.access(start + h.entry) != Access::Code {
        return Err(Error::Entry);
    }
    let delta = space.at(start) as i64 - h.base as i64;
    relocate::apply(space, h.relocations, start, h.size, delta, h.abi)
}

fn topological(first: u8, requires: &[u8], order: &mut [usize]) -> Result<()> {
    let mut visited = first;
    let mut ready = 0;
    for _ in 0..requires.len() {
        for (i, &edges) in requires.iter().enumerate() {
            if visited & (1 << i) != 0 {
                visited |= edges;
            }
        }
    }
    if visited != (1 << requires.len()) - 1 {
        return Err(Error::Import);
    }
    for slot in order {
        let index = requires
            .iter()
            .enumerate()
            .find(|&(i, deps)| ready & (1 << i) == 0 && deps & !ready == 0)
            .ok_or(Error::LibraryCycle)?
            .0;
        ready |= 1 << index;
        *slot = index + 1;
    }
    Ok(())
}

impl<'a> Images<'a> {
    pub fn bind(space: &mut Space<'_>, set: Collection<'a>, main: Headers<'a>) -> Result<Self> {
        map(space, 0, &main)?;
        let mut loaded = Self {
            header: [main; LIBRARIES + 1],
            order: [0; LIBRARIES + 1],
            count: set.libraries().len(),
            total: main.size,
        };
        for (i, file) in set.libraries().iter().enumerate() {
            let h = Headers::library(file.bytes)?;
            if h.abi != main.abi {
                return Err(Error::LibraryArchitecture);
            }
            let start = loaded.total.next_multiple_of(65536);
            map(space, start, &h)?;
            space.modules.list[i] = Module {
                name: Text::from_str_lossy(file.name),
                start,
                size: h.size,
                exports: h.exports,
            };
            space.modules.count += 1;
            loaded.header[i + 1] = h;
            loaded.total = start + h.size;
        }
        let direct = link::bind(space, 0, &main)?;
        let mut requires = [0u8; LIBRARIES];
        for (i, deps) in requires.iter_mut().enumerate().take(loaded.count) {
            *deps = link::bind(space, space.modules.list[i].start, &loaded.header[i + 1])?;
        }
        topological(
            direct,
            &requires[..loaded.count],
            &mut loaded.order[..loaded.count],
        )?;
        Ok(loaded)
    }

    pub fn initialize(&self, space: &mut Space<'_>) -> Result<ThreadCallbacks> {
        let mut calls = ThreadCallbacks::default();
        for &index in &self.order[..=self.count] {
            let offset = if index == 0 {
                0
            } else {
                space.modules.list[index - 1].start
            };
            let header = &self.header[index];
            thread_local::prepare(space, header, offset, index, &mut calls)
                .ok_or(Error::ThreadLocal)?;
            if index != 0 && header.entry != 0 {
                calls
                    .push(space.at(offset), space.at(offset + header.entry), true)
                    .ok_or(Error::ThreadLocal)?;
            }
        }
        Ok(calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependencies_before_callers_and_no_cycles_or_unrelated_code() {
        let mut order = [0; 3];
        topological(1, &[6, 4, 0], &mut order).unwrap();
        assert_eq!(order, [3, 2, 1]);
        assert_eq!(
            topological(1, &[2, 1], &mut order[..2]),
            Err(Error::LibraryCycle)
        );
        assert_eq!(topological(1, &[0, 0], &mut order[..2]), Err(Error::Import));
    }
}
