use super::{ps2, usb};
use lumen::input::{Motion, Stroke};

#[derive(Clone, Copy)]
pub enum Event {
    Key(Stroke),
    Pointer(Motion),
}

pub struct Input {
    legacy: ps2::Driver,
    usb: Option<&'static usb::Shared>,
}

impl Input {
    pub fn init(usb: Option<&'static usb::Shared>) -> Self {
        Self {
            legacy: ps2::Driver::init(),
            usb,
        }
    }

    pub fn poll(&mut self, french: bool) -> Option<Event> {
        self.usb
            .and_then(|bus| bus.poll(french))
            .or_else(|| self.legacy.poll(french))
    }
}
