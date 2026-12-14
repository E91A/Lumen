#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

pub mod compat;
pub mod desktop;
pub mod fixed;
pub mod input;
pub mod pages;
pub mod profile;
pub mod ui;

pub mod devices;

pub mod transport;

mod checksum;
pub mod storage;

pub mod setup;
