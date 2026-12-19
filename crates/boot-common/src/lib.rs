#![no_std]

#[cfg(test)]
extern crate std;

pub mod config;
pub mod disk;
pub mod font;
pub mod handoff;
pub mod memory;
pub mod menu;
pub mod pe;
pub mod record;
pub mod sha256;

pub use handoff::{
    Boot, Firmware, KernelHeader, PixelFormat, Region, Video, ABI_VERSION, BOOT_BANKS, BOOT_MAGIC,
    CANDIDATE_MODES, EXTRA_BANKS, FIXED_PAGES, FLAG_DIAGNOSTICS, FLAG_FORCE_LIVE, FLAG_FRENCH_KBD,
    FLAG_SAFE_VIDEO, KERNEL_MAGIC, MAX_BANKS, PAGE, STACK_PAGES,
};
pub use record::{
    BootKind, DataRegion, DiskLayout, Id, ImageCheck, Record, BIOS_BOOT_SECTORS, BIOS_BOOT_START,
    CHUNK, DATA, ESP, ESP_SECTORS, MAX_EFI, MEDIA_SECTORS, MIN_DUAL_DATA_SECTORS, MIN_SECTORS,
    SECTOR,
};
