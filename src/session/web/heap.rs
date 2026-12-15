use super::{Arena, Failure, PageSource, Viewport};
use crate::arch::paging::{ProcessMap, WEB_HEAP};
use lumen::pages::PageWindow;
use lumen_page_wire::MAX_HEAP;
use zeroize::Zeroize;

const MIB: usize = 1024 * 1024;
const BLOCK: usize = 256 * 1024;
const INITIAL: usize = 2 * BLOCK;
const PASSIVE: usize = 13 * MIB;
const LARGE_DOCUMENT: usize = 10 * MIB;
const ACTIVE: usize = 48 * MIB;
const HEADROOM: usize = 2 * MIB;

#[derive(Default)]
pub(super) struct Heap {
    region: PageWindow<'static, { MAX_HEAP / BLOCK }, BLOCK>,
    pub limit: usize,
}

impl Heap {
    pub fn committed(&self) -> usize {
        self.region.committed()
    }

    pub fn offset(&self, address: u64, length: usize) -> Option<usize> {
        let start = (address as usize).checked_sub(WEB_HEAP)?;
        self.region.contains(start, length).then_some(start)
    }

    pub fn view(&self, offset: usize, length: usize) -> Option<&[u8]> {
        self.region.contiguous(offset, length)
    }

    pub fn read(&self, at: usize, target: &mut [u8]) -> Result<(), Failure> {
        self.region.read(at, target).ok_or(Failure::Protocol)
    }

    pub fn write(&mut self, at: usize, source: &[u8]) -> Option<()> {
        self.region.write(at, source)
    }

    pub fn init(
        &mut self,
        arena: &mut Arena,
        map: &mut ProcessMap,
        view: Viewport,
        source_size: usize,
    ) -> Result<(), Failure> {
        if self.committed() != 0 {
            return Err(Failure::Protocol);
        }
        let max = if matches!(view.source, PageSource::Remote { scripts: true }) {
            if view.external {
                MAX_HEAP
            } else {
                ACTIVE
            }
        } else {
            let extra = source_size
                .saturating_sub(384 * 1024)
                .next_multiple_of(BLOCK);
            let assets = if view.external { 4 * MIB } else { 0 };
            let layout = if extra > 0 { LARGE_DOCUMENT } else { 0 };
            (PASSIVE + layout + assets + 3 * extra).min(ACTIVE)
        };
        let available = arena.available().saturating_sub(HEADROOM);
        self.limit = (available / BLOCK * BLOCK).min(max);
        if self.limit < INITIAL || self.grow(INITIAL, arena, map)? < INITIAL {
            return Err(Failure::Memory);
        }
        Ok(())
    }

    pub fn grow(
        &mut self,
        requested: usize,
        arena: &mut Arena,
        map: &mut ProcessMap,
    ) -> Result<usize, Failure> {
        if requested > self.limit {
            return Ok(self.committed());
        }
        while self.committed() < requested {
            if arena.available() < BLOCK + HEADROOM {
                break;
            }
            let Some(data) = arena.zeroed(BLOCK) else {
                break;
            };
            if !map.map_heap(self.committed(), data) {
                arena.release(data);
                return Err(Failure::Protocol);
            }
            if let Err(unused) = self.region.append(data) {
                arena.release(unused);
                return Err(Failure::Protocol);
            }
        }
        Ok(self.committed())
    }

    pub fn trim(
        &mut self,
        retained: usize,
        arena: &mut Arena,
        map: &mut ProcessMap,
    ) -> Result<(), Failure> {
        let before = self.committed();
        if retained < INITIAL
            || !retained.is_multiple_of(BLOCK)
            || !map.unmap_heap(retained, before)
        {
            return Err(Failure::Protocol);
        }
        while self.committed() > retained {
            let bytes = self.region.pop().ok_or(Failure::Protocol)?;
            bytes.zeroize();
            arena.release(bytes);
        }
        if cfg!(any(feature = "trace-apps", feature = "diagnostics")) {
            crate::log!(
                "WEB temporary_kib={} retained_kib={}",
                (before - retained) / 1024,
                retained / 1024
            );
        }
        Ok(())
    }

    pub fn remap(&mut self, map: &mut ProcessMap) -> bool {
        self.region
            .blocks()
            .all(|(at, bytes)| map.map_heap(at, bytes))
    }

    pub fn clear(&mut self, arena: &mut Arena) {
        while let Some(bytes) = self.region.pop() {
            bytes.zeroize();
            arena.release(bytes);
        }
        self.limit = 0;
    }
}
