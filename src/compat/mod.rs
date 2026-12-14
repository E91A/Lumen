pub mod abi;
pub mod api;
pub mod broker;
pub mod catalog;
pub mod guard;
pub mod memory;
pub mod pe;

mod integrity;
mod legacy;
pub use integrity::{App, Report};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Running,
    Sleep(u64),
    Input(broker::ReadRequest),
    Dialog,
    Message,
    Exited(u32),
    Fault(u64),
    Unsupported(api::Api),
    Stopped,
}

impl State {
    pub fn active(self) -> bool {
        matches!(
            self,
            Self::Running | Self::Sleep(_) | Self::Input(_) | Self::Dialog | Self::Message
        )
    }
}
