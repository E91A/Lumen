use super::{Bounds, Frame};

pub struct RetainedFrame<'a> {
    storage: &'a mut [u8],
    length: usize,
    layered: bool,
    anchor: Option<(u8, Bounds)>,
}

impl<'a> RetainedFrame<'a> {
    pub fn new(storage: &'a mut [u8]) -> Self {
        Self {
            storage,
            length: 0,
            layered: false,
            anchor: None,
        }
    }

    pub fn capacity(&self) -> usize {
        self.storage.len()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.storage[..self.length]
    }

    pub fn store(&mut self, frame: Frame<'_>) -> Option<()> {
        self.storage
            .get_mut(..frame.packet.len())?
            .copy_from_slice(frame.packet);
        self.length = frame.packet.len();
        self.layered = frame.layered;
        self.anchor = frame.anchor;
        Some(())
    }

    pub fn frame(&self) -> Option<Frame<'_>> {
        let mut frame = Frame::header(self.bytes())?;
        frame.layered = self.layered;
        frame.anchor = self.anchor;
        Some(frame)
    }

    pub fn release(self) -> &'a mut [u8] {
        self.storage
    }
}
