use super::{Abi, Arena, KernelMap, Process, ProcessMap, Space};

pub(crate) struct Commit<'a> {
    space: &'a mut Space<'static>,
    map: &'a mut ProcessMap,
    kernel: &'a KernelMap,
    arena: &'a mut Arena,
}

impl<'a> Commit<'a> {
    pub fn new(
        space: &'a mut Space<'static>,
        map: &'a mut ProcessMap,
        kernel: &'a KernelMap,
        arena: &'a mut Arena,
    ) -> Self {
        Self {
            space,
            map,
            kernel,
            arena,
        }
    }

    fn reserve(&mut self, bytes: usize) -> Option<&'static mut [u8]> {
        let arena = &mut *self.arena;
        if bytes == 0
            || self
                .space
                .reserve_in_place(bytes, |current, len| arena.expand(current, len))
        {
            Some(&mut [])
        } else {
            arena.scratch(bytes)
        }
    }

    fn remap(&mut self, released: &'static mut [u8]) -> bool {
        let base = self.space.base() as usize;
        let (region, perms) = self.space.mapping();
        let ready = self.map.rebuild(self.kernel, base, region, perms);
        self.arena.release(released);
        ready
    }

    pub fn heap(&mut self, needed: usize) -> bool {
        let Some(bytes) = self.space.growth(needed) else {
            return true;
        };
        let Some(next) = self.reserve(bytes) else {
            return true;
        };
        match self.space.extend(needed, next) {
            Ok(previous) => self.remap(previous),
            Err(unused) => {
                self.arena.release(unused);
                true
            }
        }
    }

    pub fn stack(&mut self, abi: Abi, address: u64) -> bool {
        let Some(bytes) = self.space.stack_growth(address) else {
            return false;
        };
        let Some(next) = self.reserve(bytes) else {
            return false;
        };
        match self.space.expand_stack(abi, address, next) {
            Ok(previous) => self.remap(previous),
            Err(unused) => {
                self.arena.release(unused);
                false
            }
        }
    }
}

impl Process {
    pub fn backing_kib(&self) -> usize {
        (self.mem.backing_bytes()
            + self.resources.backing_bytes()
            + self.map.as_ref().map_or(0, ProcessMap::backing_bytes))
            / 1024
    }

    pub(super) fn commit_heap(
        &mut self,
        kernel: &KernelMap,
        arena: &mut Arena,
        needed: usize,
    ) -> bool {
        let Some(map) = self.map.as_mut() else {
            return false;
        };
        Commit::new(&mut self.mem, map, kernel, arena).heap(needed)
    }

    pub(super) fn commit_stack(
        &mut self,
        kernel: &KernelMap,
        arena: &mut Arena,
        address: u64,
    ) -> bool {
        let Some(map) = self.map.as_mut() else {
            return false;
        };
        let ready = Commit::new(&mut self.mem, map, kernel, arena).stack(self.abi, address);
        if ready && cfg!(any(feature = "trace-apps", feature = "diagnostics")) {
            crate::log!(
                "APP stack_kib={} id={}",
                (lumen::compat::memory::SIZE - self.mem.stack_start()) / 1024,
                self.id
            );
        }
        ready
    }
}
