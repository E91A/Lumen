mod configuration;
mod hid;
pub mod storage;
pub use configuration::{Endpoint, Function, Interface, Speed};
pub use hid::{mouse, Keyboard};
