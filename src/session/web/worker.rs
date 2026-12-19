use super::{heap::Heap, Failure, Viewport};
use crate::{
    arch::{
        self,
        paging::{KernelMap, ProcessMap, WEB_HEAP},
        timer, Frame,
    },
    hal::{arena::Arena, entropy, rtc},
    process::Commit,
};
use lumen::compat::{
    abi::Abi,
    memory::{Space, THREAD, WORKING},
    pe::{self, Collection},
};
use lumen_page_wire::{MAX_FRAME, MAX_HEAP, MAX_INPUT};

#[repr(C, align(4096))]
struct Payload<const N: usize>([u8; N]);
static RENDERER: Payload<{ include_bytes!("../../../out/renderer.bin").len() }> =
    Payload(*include_bytes!("../../../out/renderer.bin"));
const TIMEOUT: u64 = timer::HZ * 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Inactive,
    Running,
    Waiting(u64, usize),
}

pub(super) struct Worker {
    map: Option<ProcessMap>,
    heap: Heap,
    mem: Space<'static>,
    frame: Frame,
    state: Status,
    deadline: u64,
    #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
    long_turn: bool,
    pending_size: usize,
}

pub(super) enum Trap {
    Yield,
    Receive,
    Present(u64, usize),
    Clock,
    Wake(u64),
    Request(u64, usize, u32),
}

impl Worker {
    pub fn new() -> Self {
        Self {
            map: None,
            heap: Heap::default(),
            mem: Space::dormant(),
            frame: Frame::new(0, 0, Abi::X64),
            state: Status::Inactive,
            deadline: 0,
            #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
            long_turn: false,
            pending_size: 0,
        }
    }

    pub fn backing_bytes(&self) -> usize {
        self.mem.backing_bytes()
            + self.heap.committed()
            + self.map.as_ref().map_or(0, ProcessMap::backing_bytes)
    }

    pub fn ready(&self) -> bool {
        self.state == Status::Running
    }

    pub fn waiting(&self) -> bool {
        matches!(self.state, Status::Waiting(..))
    }

    pub fn load(
        &mut self,
        arena: &mut Arena,
        kernel: &KernelMap,
        view: Viewport,
        source_size: usize,
    ) -> Result<(), Failure> {
        let seed = entropy::random::<8>()
            .map(u64::from_le_bytes)
            .ok_or(Failure::Random)?;
        self.mem = Space::new(arena.scratch(WORKING).ok_or(Failure::Memory)?);
        let image = pe::load_process(
            &mut self.mem,
            Collection::standalone(&RENDERER.0),
            "renderer",
            ((seed >> 32) as u16).max(1),
        )
        .map_err(Failure::Image)?;
        if image.abi != Abi::X64 || !image.thread_callbacks.entries().is_empty() {
            return Err(Failure::Protocol);
        }
        self.mem.reserve_browser_stack();
        let shared = self.mem.share_code(&RENDERER.0);
        if cfg!(any(feature = "trace-apps", feature = "diagnostics")) {
            crate::log!("WEB shared_code_kib={}", shared / 1024);
        }

        arena.release(self.mem.trim());
        let base = self.mem.base() as usize;
        let (region, perms) = self.mem.mapping();
        let map = self
            .map
            .insert(ProcessMap::try_browser(arena).ok_or(Failure::Memory)?);
        if !map.rebuild(kernel, base, region, perms) {
            return Err(Failure::Protocol);
        }
        self.heap.init(arena, map, view, source_size)?;
        let mut frame = Frame::new(image.entry, image.stack, Abi::X64);
        frame.thread = self.mem.at(THREAD);
        frame.rcx = WEB_HEAP as u64;
        frame.rdx = self.heap.committed() as u64;
        frame.r8 = seed;
        frame.r9 = rtc::utc().unwrap_or_default().saturating_mul(1000);
        self.frame = frame;
        self.state = Status::Running;
        self.deadline = timer::ticks() + TIMEOUT;
        Ok(())
    }

    #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
    fn report_turn(&mut self, busy: bool) {
        if self.long_turn != busy {
            self.long_turn = busy;
            crate::log!("WEB worker={}", if busy { "busy" } else { "idle" });
        }
    }

    pub fn stop(&mut self, arena: &mut Arena) {
        #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
        self.report_turn(false);
        self.state = Status::Inactive;
        self.pending_size = 0;
        if let Some(map) = self.map.take() {
            map.release(arena);
        }
        self.heap.clear(arena);
        if self.mem.backed() {
            arena.release(self.mem.release());
        }
        self.frame = Frame::new(0, 0, Abi::X64);
    }

    pub fn read_into(&self, address: u64, target: &mut [u8]) -> Result<(), Failure> {
        if target.is_empty() {
            return Err(Failure::Protocol);
        }
        if let Some(at) = self.heap.offset(address, target.len()) {
            self.heap.read(at, target)
        } else {
            let data = self
                .mem
                .read(address, target.len())
                .ok_or(Failure::Protocol)?;
            target.copy_from_slice(data);
            Ok(())
        }
    }

    pub fn with_frame(
        &self,
        address: u64,
        length: usize,
        arena: &mut Arena,
        present: impl FnOnce(&[u8], &mut Arena) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        if length == 0 || length > MAX_FRAME {
            return Err(Failure::Protocol);
        }
        let Some(at) = self.heap.offset(address, length) else {
            let data = self.mem.read(address, length).ok_or(Failure::Protocol)?;
            return present(data, arena);
        };
        if let Some(data) = self.heap.view(at, length) {
            return present(data, arena);
        }
        let size = length.next_multiple_of(crate::hal::arena::PAGE);
        let stage = arena.scratch(size).ok_or(Failure::Memory)?;
        let result = self
            .heap
            .read(at, &mut stage[..length])
            .and_then(|_| present(&stage[..length], arena));
        arena.release(stage);
        result
    }

    fn write(&mut self, address: u64, data: &[u8]) -> Option<()> {
        if let Some(at) = self.heap.offset(address, data.len()) {
            self.heap.write(at, data)
        } else {
            self.mem.write(address, data)
        }
    }

    pub fn reply(&mut self, value: u64) {
        self.frame.rax = value;
    }

    pub fn deliver(&mut self, bytes: &[u8]) -> Result<bool, Failure> {
        self.deliver_parts(bytes, &[])
    }

    pub fn deliver_parts(&mut self, header: &[u8], body: &[u8]) -> Result<bool, Failure> {
        let Status::Waiting(addr, length) = self.state else {
            return Err(Failure::Protocol);
        };
        let needed = header
            .len()
            .checked_add(body.len())
            .ok_or(Failure::Protocol)?;
        if header.is_empty()
            || needed > MAX_INPUT
            || self.pending_size != 0 && needed != self.pending_size
        {
            return Err(Failure::Protocol);
        }
        let fits = needed <= length;
        if fits {
            self.write(addr, header).ok_or(Failure::Protocol)?;
            if !body.is_empty() {
                let at = addr
                    .checked_add(header.len() as u64)
                    .ok_or(Failure::Protocol)?;
                self.write(at, body).ok_or(Failure::Protocol)?;
            }
            self.pending_size = 0;
        } else {
            self.pending_size = needed;
        }
        self.reply(needed as u64);
        self.deadline = timer::ticks() + TIMEOUT;
        self.state = Status::Running;
        Ok(fits)
    }

    pub fn run(&mut self, kernel: &KernelMap, arena: &mut Arena) -> Result<Trap, Failure> {
        if !self.ready() || self.frame.rip >= 1 << 47 || self.frame.rsp >= 1 << 47 {
            return Err(Failure::Protocol);
        }
        let now = timer::ticks();
        if now >= self.deadline {
            return Err(Failure::Expired);
        }
        #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
        if self.deadline - now <= TIMEOUT - timer::HZ / 4 {
            self.report_turn(true);
        }
        let map = self.map.as_mut().ok_or(Failure::Protocol)?;
        arch::disable_timer();
        unsafe {
            self.frame.resume(map);
        }
        arch::enable_timer();
        let f = &self.frame;
        match f.vector {
            32 => return Ok(Trap::Yield),
            14 if matches!(f.error, 4 | 6) => {
                let address = arch::fault_address();
                let mut commit = Commit::new(&mut self.mem, map, kernel, arena);
                if commit.stack(Abi::X64, address) && self.heap.remap(map) {
                    return Ok(Trap::Yield);
                }
                return Err(Failure::Fault(14));
            }
            128 => (),
            _ => {
                #[cfg(any(feature = "diagnostics", feature = "trace-apps"))]
                crate::log!(
                    "WEB exception vector={} code={} at={:#x} cr2={:#x}",
                    f.vector,
                    f.error,
                    f.rip.wrapping_sub(self.mem.base()),
                    arch::fault_address()
                );
                return Err(Failure::Fault(f.vector));
            }
        }
        match f.rax {
            0 if (64..=95).contains(&f.rcx) => {
                #[cfg(any(feature = "diagnostics", feature = "trace-apps"))]
                crate::log!("WEB time limit stage={}", f.rcx - 64);
                Err(Failure::Expired)
            }
            0 => Err(if f.rcx == 3 {
                Failure::Expired
            } else {
                Failure::Engine(f.rcx)
            }),
            1 if (512..=MAX_INPUT).contains(&(f.rdx as usize))
                && f.rdx as usize >= self.pending_size
                && (self.heap.offset(f.rcx, f.rdx as usize).is_some()
                    || self.mem.writable(f.rcx, f.rdx as usize)) =>
            {
                self.state = Status::Waiting(f.rcx, f.rdx as usize);
                #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
                self.report_turn(false);
                Ok(Trap::Receive)
            }
            2 => Ok(Trap::Present(f.rcx, f.rdx as usize)),
            3 => Ok(Trap::Clock),
            4 => Ok(Trap::Wake(f.rcx)),
            5 => Ok(Trap::Request(f.rcx, f.rdx as usize, f.r8 as u32)),
            6 if f.rcx <= MAX_HEAP as u64 => {
                let previous = self.heap.committed();
                let result = if f.rcx == 0 {
                    self.heap.limit
                } else {
                    self.heap.grow(f.rcx as usize, arena, map)?
                };
                if cfg!(any(feature = "trace-apps", feature = "diagnostics"))
                    && result >= 5 * 1024 * 1024
                    && f.rcx != 0
                    && (result / (1024 * 1024) != previous / (1024 * 1024) || result == previous)
                {
                    crate::log!(
                        "WEB heap_kib={} ceiling_kib={}",
                        result / 1024,
                        self.heap.limit / 1024
                    );
                }
                self.reply(result as u64);
                Ok(Trap::Yield)
            }
            7 if f.rcx <= MAX_HEAP as u64 => {
                self.heap.trim(f.rcx as usize, arena, map)?;
                self.reply(f.rcx);
                Ok(Trap::Yield)
            }
            _ => Err(Failure::Protocol),
        }
    }
}
