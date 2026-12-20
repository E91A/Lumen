use super::{Arena, Desktop, Failure};
use crate::{hal::arena::PAGE, log};
use lumen_page_wire::{Frame, RetainedFrame};

#[derive(Default)]
pub(super) struct Surface {
    current: Option<RetainedFrame<'static>>,
    frames: u64,
}

impl Surface {
    pub fn capacity(&self) -> usize {
        self.current.as_ref().map_or(0, RetainedFrame::capacity)
    }

    pub fn frame(&self) -> Option<Frame<'_>> {
        self.current.as_ref()?.frame()
    }

    pub fn clear(&mut self, arena: &mut Arena) {
        if let Some(old) = self.current.take() {
            arena.release(old.release());
        }
        self.frames = 0;
    }

    pub fn present(
        &mut self,
        bytes: &[u8],
        arena: &mut Arena,
        desktop: &mut Desktop,
        worker_bytes: usize,
    ) -> Result<(), Failure> {
        if self
            .current
            .as_ref()
            .is_some_and(|old| old.bytes() == bytes)
        {
            return Ok(());
        }
        let frame = Frame::parse(bytes).ok_or(Failure::Protocol)?;
        if let Some(current) = self
            .current
            .as_mut()
            .filter(|old| old.capacity() >= bytes.len())
        {
            desktop.web_frame(frame, current.frame());
            current.store(frame).ok_or(Failure::Protocol)?;
        } else {
            let allocation = arena
                .scratch(bytes.len().next_multiple_of(PAGE))
                .ok_or(Failure::Memory)?;
            let mut fresh = RetainedFrame::new(allocation);
            if fresh.store(frame).is_none() {
                arena.release(fresh.release());
                return Err(Failure::Protocol);
            }
            desktop.web_frame(frame, self.frame());
            if let Some(old) = self.current.replace(fresh) {
                arena.release(old.release());
            }
        }
        self.frames += 1;
        #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
        super::metrics::surface(frame);
        if self.frames == 1 || cfg!(any(feature = "diagnostics", feature = "trace-apps")) {
            log!(
                "WEB frame={} bytes={} size={}x{} editing={} worker_kib={}",
                self.frames,
                bytes.len(),
                frame.width,
                frame.height,
                frame.editing,
                worker_bytes / 1024
            );
        }
        Ok(())
    }
}
