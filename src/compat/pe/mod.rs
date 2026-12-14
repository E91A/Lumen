mod collection;
mod exports;
mod headers;
mod modules;
pub use collection::Collection;
pub(crate) use exports::{Modules, Symbol};
mod icon;
pub(crate) mod resources;
pub use icon::{read_icon, ICON_PIXELS, ICON_SIDE};
mod environment;
pub(crate) mod link;
mod relocate;
mod thread_local;
pub use thread_local::ThreadCallbacks;

use super::abi::Abi;
use super::{
    api::{Api, Imports},
    memory::{Access, Space, COMMAND, GATES, HEAP, HEAP_SIZE, PAGE, SIZE, THREAD},
};
use crate::fixed::Text;
use core::fmt;
use headers::Headers;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Integrity,
    Blocked,
    Signature,
    Truncated,
    Architecture,
    Driver,
    Unsupported,
    Layout,
    Address,
    WriteExecute,
    Entry,
    Import,
    Missing(Text<96>),
    MissingLibrary(Text<60>),
    LibraryLimit,
    LibraryArchitecture,
    LibraryCycle,
    Relocation,
    CommandLine,
    ThreadLocal,
}
type Result<T> = core::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Integrity => "Application integrity check failed",
            Self::Blocked => "This file matches a blocked security signature.",
            Self::Signature => "Not a Windows executable",
            Self::Truncated => "Incomplete executable",
            Self::Architecture => "Requires i386 PE32 or AMD64 PE32+",
            Self::Driver => "This file requires the Windows kernel.",
            Self::Unsupported => "Unsupported Windows runtime or image type",
            Self::Layout => "Invalid section or directory bounds",
            Self::Address => "Image base outside the application range",
            Self::WriteExecute => "A page requests both write and execute access",
            Self::Entry => "Entry point outside executable code",
            Self::Import => "Invalid import table",
            Self::Missing(name) => return write!(f, "Unsupported import {name}"),
            Self::MissingLibrary(name) => return write!(f, "Missing library {name}"),
            Self::LibraryLimit => "This program needs more than four DLLs or 4 MB.",
            Self::LibraryArchitecture => "The program and its DLLs must use the same architecture.",
            Self::LibraryCycle => "Circular DLL dependencies are unsupported.",
            Self::Relocation => "Invalid or unsupported relocation",
            Self::ThreadLocal => "Invalid or oversized thread-local storage",
            Self::CommandLine => "Command line is too long",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Image {
    pub abi: Abi,
    pub graphical: bool,
    pub entry: u64,
    pub stack: u64,
    pub imports: Imports,
    pub bytes: usize,
    pub relocated: bool,
    pub thread_callbacks: ThreadCallbacks,
}

pub fn architecture(file: &[u8]) -> Result<Abi> {
    Headers::decode(file).map(|h| h.abi)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Description {
    pub abi: Abi,
    pub graphical: bool,
    pub services: u32,
}

pub type Inspection = core::result::Result<Description, Error>;

pub fn inspect(space: &mut Space<'_>, file: &[u8]) -> Inspection {
    inspect_collection(space, Collection::standalone(file))
}

pub fn inspect_collection(space: &mut Space<'_>, set: Collection<'_>) -> Inspection {
    let result = load_inner(space, set, "", 1, Use::Inspect).map(|image| Description {
        abi: image.abi,
        graphical: image.graphical,
        services: image.imports.count(),
    });
    space.reset(0);
    result
}

pub fn load(space: &mut Space<'_>, file: &[u8], command: &str, slide: u16) -> Result<Image> {
    load_collection(space, Collection::standalone(file), command, slide)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Inspect,
    Linear,
    Process,
}

pub fn load_collection(
    space: &mut Space<'_>,
    set: Collection<'_>,
    command: &str,
    slide: u16,
) -> Result<Image> {
    prepare(space, set, command, slide, Use::Linear)
}

pub fn load_process(
    space: &mut Space<'_>,
    set: Collection<'_>,
    command: &str,
    slide: u16,
) -> Result<Image> {
    prepare(space, set, command, slide, Use::Process)
}

fn prepare(
    space: &mut Space<'_>,
    set: Collection<'_>,
    command: &str,
    slide: u16,
    usage: Use,
) -> Result<Image> {
    let result = load_inner(space, set, command, slide, usage);
    if result.is_err() {
        space.reset(0);
    }
    result
}

fn load_inner(
    space: &mut Space<'_>,
    set: Collection<'_>,
    command: &str,
    slide: u16,
    usage: Use,
) -> Result<Image> {
    let h = Headers::decode(set.executable)?;
    let delta = if h.relocations.len > 0 {
        h.abi.slide(h.base, slide)
    } else {
        0
    };
    let base = h.base + delta;
    if base + SIZE as u64 > 1 << 39 {
        return Err(Error::Address);
    }
    space.reset(base);
    let loaded = modules::Images::bind(space, set, h)?;
    let mut imports = space.imports;

    imports.allow(Api::ExitProcess);
    for (offset, len, kind) in [
        (GATES, super::memory::GATE_BYTES, Access::Code),
        (super::memory::LEGACY, PAGE, Access::Data),
        (COMMAND, PAGE, Access::Read),
        (super::memory::RUNTIME, 6 * PAGE, Access::Data),
    ] {
        if !space.map(offset, len, kind) {
            return Err(Error::Layout);
        }
    }
    space.imports = imports;
    link::install_gates(space, imports, h.abi)?;
    if command.len() >= 1024 || command.as_bytes().contains(&0) {
        return Err(Error::CommandLine);
    }
    space
        .initialize(COMMAND, command.as_bytes())
        .ok_or(Error::CommandLine)?;
    for (i, c) in command.encode_utf16().enumerate() {
        space
            .initialize(COMMAND + 1024 + i * 2, &c.to_le_bytes())
            .ok_or(Error::CommandLine)?;
    }
    environment::populate(space, h.abi, command).ok_or(Error::CommandLine)?;
    super::legacy::initialize(space, h.abi).ok_or(Error::Layout)?;
    let thread_callbacks = loaded.initialize(space)?;

    let stack_rva = SIZE - 32 - h.abi.width();
    let stack = space.at(stack_rva);
    if usage != Use::Inspect {
        if usage == Use::Process {
            space.pack(loaded.total).ok_or(Error::Layout)?;
        } else if !space.map(HEAP, HEAP_SIZE, Access::Data) {
            return Err(Error::Layout);
        }
        let start = space.stack_start();
        if !space.map(start, SIZE - start, Access::Data) {
            return Err(Error::Layout);
        }
        h.abi
            .put_pointer(space, THREAD + 2 * h.abi.width(), space.at(start))
            .ok_or(Error::Layout)?;
        h.abi
            .put_pointer(space, stack_rva, space.at(GATES))
            .ok_or(Error::Layout)?;
    }
    Ok(Image {
        abi: h.abi,
        graphical: h.graphical,
        entry: space.at(h.entry),
        stack,
        imports,
        bytes: loaded.total,
        relocated: delta != 0,
        thread_callbacks,
    })
}
