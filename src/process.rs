mod callbacks;
mod memory;
mod runtime;
use crate::{
    arch::{
        paging::{KernelMap, ProcessMap},
        timer, Frame,
    },
    hal::arena::Arena,
    log,
};
use lumen::compat::{
    abi::Abi,
    api::Imports,
    broker::{Arguments, Effect},
    memory::{Space, WORKING},
    pe::{self, Image},
    App,
};
use lumen::fixed::Text;
pub(crate) use memory::Commit;

pub static APPS: &[App] = include!("../out/bundle.rs");

pub use lumen::compat::State;

pub struct Process {
    pub state: State,
    pub calls: u64,
    pub ticks: u64,
    pub name: Text<64>,
    pub icon: &'static mut [u32],
    pub(crate) id: u32,
    map: Option<ProcessMap>,
    mem: Space<'static>,
    frame: Frame,
    imports: Imports,
    pub(crate) abi: Abi,
    resources: runtime::Resources,
    trim_pending: bool,
    thread_callbacks: pe::ThreadCallbacks,
}

impl Process {
    #[cfg(feature = "diagnostics")]
    pub fn check_permissions(&mut self, kernel: &KernelMap, memory: &mut Arena) {
        use lumen::compat::memory::{PAGE, SIZE, STACK};
        let sample = APPS
            .iter()
            .find(|app| !app.external())
            .expect("no bundled programs");
        for (name, offset, absolute, expected) in [
            ("nx_stack", Some(SIZE - PAGE), 0, 0x15),
            ("stack_guard", Some(STACK - 1), 0, 0x14),
            (
                "supervisor",
                None,
                crate::arch::paging::ENTRY_ADDRESS as u64,
                0x15,
            ),
            (
                "kernel_hidden",
                None,
                Self::check_permissions as *const () as u64,
                0x14,
            ),
        ] {
            self.start(kernel, *sample, sample.name).unwrap();
            let ip = offset.map_or(absolute, |at| self.mem.at(at));
            self.frame.rip = ip;
            while self.state == State::Running {
                self.slice(kernel, memory, |_| false);
            }
            assert_eq!(self.state, State::Fault(14));
            assert_eq!(self.frame.error & 0x17, expected);
            assert_eq!(crate::arch::fault_address(), ip);
            log!("TEST {}=pass", name);
        }
    }

    pub fn attach(&mut self, memory: &mut Arena) -> bool {
        if self.mem.backed() {
            return true;
        }
        let Some(pages) = memory.scratch(WORKING) else {
            return false;
        };
        self.mem = Space::new(pages);
        true
    }

    pub fn prepare(&mut self, memory: &mut Arena) -> bool {
        if self.active() || !self.attach(memory) {
            return false;
        }
        if self.map.is_none() {
            self.map = ProcessMap::try_new(memory);
        }
        if self.map.is_none() || !self.resources.reserve(memory) {
            self.reclaim(memory);
            return false;
        }
        true
    }

    pub fn reclaim(&mut self, memory: &mut Arena) {
        if self.active() {
            if self.trim_pending {
                memory.release(self.mem.trim());
                self.trim_pending = false;
            }
        } else {
            self.resources.release(memory);
            if let Some(map) = self.map.take() {
                map.release(memory);
            }
            if self.mem.backed() {
                memory.release(self.mem.release());
            }
        }
    }

    pub fn dormant(arena: &mut Arena) -> Self {
        Self {
            state: State::Idle,
            calls: 0,
            ticks: 0,
            name: Text::new(),
            icon: arena.pixels(pe::ICON_PIXELS),
            id: 0,
            map: None,
            mem: Space::dormant(),
            frame: Frame::new(0, 0, Abi::X64),
            imports: Imports::default(),
            abi: Abi::X64,
            resources: runtime::Resources::default(),
            trim_pending: false,
            thread_callbacks: pe::ThreadCallbacks::default(),
        }
    }

    pub fn inspect(
        &mut self,
        apps: &mut lumen::compat::catalog::Catalog,
        verified: impl FnMut(usize, &[u8]),
    ) -> lumen::compat::Report {
        assert!(!self.active());
        apps.inspect_with(&mut self.mem, verified)
    }

    pub fn start(
        &mut self,
        kernel: &KernelMap,
        app: App,
        command: &str,
    ) -> Result<Image, pe::Error> {
        app.verify()?;
        self.enter(
            kernel,
            app.name,
            pe::Collection::standalone(app.binary),
            command,
        )
    }

    pub fn inspect_file(&mut self, files: pe::Collection<'_>) -> pe::Inspection {
        assert!(!self.active());
        pe::inspect_collection(&mut self.mem, files)
    }

    pub fn open_file(
        &mut self,
        kernel: &KernelMap,
        name: &str,
        file: &[u8],
        id: lumen::compat::guard::Fingerprint,
        arguments: &str,
    ) -> Result<Image, pe::Error> {
        id.verify(file)?;
        use core::fmt::Write as _;
        if name.contains('"') || arguments.chars().any(|c| c.is_control()) {
            return Err(pe::Error::CommandLine);
        }
        let mut line = Text::<336>::new();
        if name.contains(' ') {
            write!(line, "\"{name}\"")
        } else {
            line.write_str(name)
        }
        .map_err(|_| pe::Error::CommandLine)?;
        if !arguments.is_empty() {
            write!(line, " {arguments}").map_err(|_| pe::Error::CommandLine)?;
        }
        self.enter(kernel, name, pe::Collection::decode(file)?, line.as_str())
    }

    fn enter(
        &mut self,
        kernel: &KernelMap,
        name: &str,
        files: pe::Collection<'_>,
        command: &str,
    ) -> Result<Image, pe::Error> {
        self.state = State::Idle;
        let runtime = self.resources.begin().ok_or(pe::Error::Address)?;
        runtime
            .services
            .time_origin(crate::hal::rtc::utc(), timer::ticks() * 1000 / timer::HZ);
        self.calls = 0;
        self.ticks = 0;
        use core::sync::atomic::{AtomicU32, Ordering};
        static NEXT_PID: AtomicU32 = AtomicU32::new(1);
        self.id = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        if self.id == 0 {
            self.id = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        }
        self.name = Text::from_str_lossy(name);
        let image = pe::load_process(
            &mut self.mem,
            files,
            command,
            1 + (timer::ticks() % 4096) as u16,
        )?;
        pe::read_icon(files.executable, self.icon);
        let base = self.mem.base() as usize;
        let (region, perms) = self.mem.mapping();
        let map = self.map.as_mut().ok_or(pe::Error::Address)?;
        if !map.rebuild(kernel, base, region, perms) {
            return Err(pe::Error::Address);
        }
        self.abi = image.abi;
        self.frame = Frame::new(image.entry, image.stack, image.abi);
        self.frame.thread = self.mem.at(lumen::compat::memory::THREAD);
        self.imports = image.imports;
        self.trim_pending = true;
        self.state = State::Running;
        self.thread_callbacks = image.thread_callbacks;
        if !self.thread_callbacks.entries().is_empty()
            && !self.call_module(image.thread_callbacks, None)
        {
            self.state = State::Idle;
            return Err(pe::Error::ThreadLocal);
        }
        log!(
            "APP start={} id={} imports={} abi={:?} relocated={}",
            self.name,
            self.id,
            self.imports.count(),
            image.abi,
            image.relocated
        );
        Ok(image)
    }

    pub fn event(&mut self, event: lumen::compat::broker::window::Input) {
        if !self.active() {
            return;
        }
        self.resources.running().services.window.input(event);
        self.deliver_message();
    }

    fn deliver_message(&mut self) {
        if self.state == State::Message {
            match self
                .resources
                .running()
                .services
                .window
                .wake(&mut self.mem, timer::ticks() * 1000 / timer::HZ)
            {
                Ok(Some(result)) => {
                    self.frame.rax = result;
                    self.state = State::Running;
                }
                Ok(None) => (),
                Err(_) => self.fail(13),
            }
        }
    }

    pub fn answer(&mut self, text: &str) {
        match self.state {
            State::Input(req) => {
                self.frame.rax =
                    self.resources
                        .running()
                        .services
                        .finish_input(&mut self.mem, req, text)
            }
            State::Dialog => {
                self.resources.running().services.dialog = None;
                self.frame.rax = 1;
            }
            _ => return,
        }
        self.state = State::Running;
    }

    pub fn stop(&mut self) {
        if self.active() {
            self.state = State::Stopped;
            self.resources.running().services.dialog = None;
            log!("APP stopped={}", self.name);
        }
    }

    pub fn active(&self) -> bool {
        self.state.active()
    }

    fn fail(&mut self, vector: u64) {
        #[cfg(not(any(feature = "diagnostics", feature = "trace-apps")))]
        log!("APP fault={} vector={}", self.name, vector);
        #[cfg(any(feature = "diagnostics", feature = "trace-apps"))]
        log!(
            "APP fault={} vector={} error={:#x} rip={:#x} addr={:#x}",
            self.name,
            vector,
            self.frame.error,
            self.frame.rip,
            crate::arch::fault_address()
        );
        self.state = State::Fault(vector);
    }

    pub fn slice(
        &mut self,
        kernel: &KernelMap,
        memory: &mut Arena,
        mut output: impl FnMut(lumen::devices::sound::Clip<'_>) -> bool,
    ) {
        self.deliver_message();
        if let State::Sleep(until) = self.state {
            if timer::ticks() >= until {
                self.state = State::Running;
            }
        }
        if self.state != State::Running {
            return;
        }
        for _ in 0..32 {
            if self.frame.rsp >= 1 << 47 || self.frame.rip >= 1 << 47 {
                self.fail(13);
                return;
            }

            let map = self.map.as_ref().expect("active process map");
            crate::arch::disable_timer();
            unsafe {
                self.frame.resume(map);
            }
            crate::arch::enable_timer();
            let vector = self.frame.vector;
            match vector {
                32 => {
                    self.ticks += 1;
                    return;
                }
                128 => (),

                14 if matches!(self.frame.error, 4 | 6)
                    && self.commit_stack(kernel, memory, crate::arch::fault_address()) =>
                {
                    continue
                }
                other => {
                    self.fail(other);
                    return;
                }
            }

            let low = self.frame.rsp.saturating_sub(128);
            if low < self.mem.at(self.mem.stack_start())
                && low >= self.mem.at(lumen::compat::memory::STACK)
                && !self.commit_stack(kernel, memory, low)
            {
                self.fail(14);
                return;
            }
            if self.frame.rip == self.mem.at(lumen::compat::memory::CALLBACK_RETURN + 2) {
                if !self.resume_callbacks(self.frame.rax) {
                    return;
                }
                continue;
            }
            let Some(api) = self.imports.resolve(self.frame.rax) else {
                self.fail(128);
                return;
            };
            self.calls += 1;
            #[cfg(feature = "trace-apps")]
            if self.calls < 256 {
                log!("SERVICE {} {}", self.id, api.name());
            }
            let f = &self.frame;
            let Some(args) =
                Arguments::decode(self.abi, api, &self.mem, f.rsp, [f.rcx, f.rdx, f.r8, f.r9])
            else {
                self.fail(13);
                return;
            };
            if let Some(size) = self
                .resources
                .running()
                .services
                .required_heap(&self.mem, api, args)
            {
                if size > self.mem.heap_capacity() && !self.commit_heap(kernel, memory, size) {
                    self.fail(13);
                    return;
                }
            }
            let now = timer::ticks();
            let runtime = self.resources.running();
            let effect = runtime.services.dispatch(
                &mut self.mem,
                api,
                args,
                now * 1000 / timer::HZ,
                self.id,
            );
            self.state = match effect {
                Effect::Callbacks => {
                    if !runtime
                        .callbacks
                        .push(self.frame, runtime.services.take_callbacks())
                    {
                        self.fail(13);
                        return;
                    }
                    if !self.resume_callbacks(0) {
                        return;
                    }
                    continue;
                }
                Effect::Unsupported => {
                    log!("APP unsupported={}", api.name());
                    self.state = State::Unsupported(api);
                    return;
                }
                Effect::Return(value) => {
                    self.frame.rax = value;
                    if self.abi == Abi::X86 {
                        self.frame.rdx = value >> 32;
                    }
                    continue;
                }
                Effect::Audio(sound) => {
                    let (result, delay) = runtime.services.play(&self.mem, sound, &mut output);
                    self.frame.rax = result;
                    if delay == 0 {
                        continue;
                    }
                    State::Sleep(now + (u64::from(delay) * timer::HZ).div_ceil(1000))
                }
                Effect::Sleep(ms) => {
                    self.frame.rax = 0;
                    State::Sleep(now + (ms as u64 * timer::HZ).div_ceil(1000))
                }
                Effect::Input(r) => State::Input(r),
                Effect::Dialog => State::Dialog,
                Effect::WaitMessage => State::Message,
                Effect::Control(request) => {
                    self.frame.rax = request.apply(&mut self.mem, &mut self.frame.fx);
                    continue;
                }
                Effect::Exit(code) => {
                    self.exit_process(code);
                    return;
                }
            };
            return;
        }
    }
}
