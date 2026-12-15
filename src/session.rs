mod commands;
mod library;
mod setup;
mod tasks;
mod volumes;
mod web;
use tasks::Tasks;

use crate::{
    arch::{self, paging::KernelMap, timer},
    hal::{
        arena::Arena,
        audio::Output,
        disk::Disk,
        display::Display,
        graphics::Driver,
        input::{Event, Input},
        network::Network,
        pci::Bus,
        rtc,
        uefi::Boot,
    },
    log,
    process::{Process, State, APPS},
};
use lumen::desktop::{Clock, Context, Desktop, Regions, Stats};

struct System {
    apps: lumen::compat::catalog::Catalog,
    display: Display,
    audio: Option<Output>,
    next_audio: u64,
    network: Option<Network>,
    input: Input,
    disk: Option<Disk>,
    volumes: volumes::Volumes,
    memory: Arena,
    fixed_bytes: usize,
    tasks: Tasks,
    web: web::BrowserService,
    maps: KernelMap,
    clock: Clock,
    stats: Stats,
    last_second: u64,
}

impl System {
    fn snapshot(&self) -> Context<'_> {
        let counters = self.display.counters;
        Context {
            web_frame: self.web.display(),
            apps: self.apps.as_slice(),
            media: self.volumes.view(),
            details: self.apps.details(),
            clock: &self.clock,
            ticks: timer::ticks(),
            stats: Stats {
                frames: counters.frames,
                pixels: counters.pixels,
                cursor_moves: counters.cursor_moves,
                task_capacity: self.tasks.capacity(),
                committed_kib: (self.fixed_bytes + self.memory.allocated()).div_ceil(1024),
                peak_kib: (self.fixed_bytes + self.memory.peak()).div_ceil(1024),
                web_kib: self.web.backing_kib()
                    + self.network.as_ref().map_or(0, Network::heap_kib),
                ..self.stats
            },
            tasks: self.tasks.views(),
            terminal: self.tasks.terminal,
        }
    }

    fn clock(&mut self, desktop: &mut Desktop) {
        let now = timer::ticks();
        let second = now / timer::HZ;
        if self.last_second == second {
            return;
        }
        self.last_second = second;
        #[cfg(any(feature = "diagnostics", feature = "trace-apps"))]
        log!(
            "MEMORY kernel_stack_kib={}",
            self.maps.stack_high_water() / 1024
        );
        desktop.tick(now);
        if let Some(sample) = rtc::sample().filter(|s| *s != self.clock) {
            self.clock = sample;
            desktop.minute_changed();
        }
        #[cfg(feature = "diagnostics")]
        {
            let stats = self.snapshot().stats;
            log!(
                "MEMORY live_kib={} peak_kib={}",
                stats.committed_kib,
                stats.peak_kib
            );
            log!(
                "PERF seconds={} frames={} pixels={} cursor={} idle={}",
                second,
                stats.frames,
                stats.pixels,
                stats.cursor_moves,
                stats.idle
            );
        }
    }

    fn commit(&mut self, desktop: &mut Desktop) -> bool {
        if self.stats.live {
            desktop.saved(true, timer::ticks());
            desktop.notify("Live desktop. Changes last until shutdown.", timer::ticks());
            return true;
        }
        let saved = self.disk.as_mut().and_then(|d| d.commit(&desktop.profile));
        if let Some(generation) = saved {
            self.stats.generation = generation;
            log!("PROFILE saved={}", generation);
        } else {
            self.stats.writable = false;
            log!("PROFILE save failed");
        }
        desktop.saved(saved.is_some(), timer::ticks());
        saved.is_some()
    }

    fn step(&mut self, desktop: &mut Desktop, regions: &mut Regions) {
        self.clock(desktop);
        if let Some(output) = self.audio.as_mut() {
            output.poll();
        }
        for _ in 0..96 {
            let Some(event) = self.input.poll(desktop.profile.preferences.french) else {
                break;
            };
            match event {
                Event::Key(key) => desktop.keystroke(key, &self.snapshot()),
                Event::Pointer(motion) => desktop.pointer_event(motion, regions, &self.snapshot()),
            }
            if let Some(cmd) = desktop.command() {
                self.handle(desktop, cmd);
                break;
            }
        }
        if !desktop.presenting_media() {
            self.volumes.release(&mut self.memory);
        }
        self.web
            .network(desktop, &mut self.network, &mut self.memory, &self.maps);
        if desktop.save_due(timer::ticks()) {
            self.commit(desktop);
        }
        self.schedule(desktop);
        self.tasks.reclaim(&mut self.memory);
        self.web
            .step(desktop, &mut self.memory, &self.maps, &mut self.network);
        desktop.sync_program(&self.snapshot());
        let damage = desktop.damage();
        let area = if !damage.empty() {
            let current = self.snapshot();

            let ctx = Context {
                web_frame: self.web.display(),
                clock: &self.clock,
                ticks: current.ticks,
                stats: current.stats,
                apps: self.apps.as_slice(),
                media: self.volumes.view(),
                details: self.apps.details(),
                tasks: self.tasks.views(),
                terminal: self.tasks.terminal,
            };
            let wall = desktop.profile.preferences.wallpaper as usize;
            let mut painted = lumen::ui::Damage::default();
            for &rect in damage.rectangles() {
                let area = self
                    .display
                    .compose(rect, wall, desktop.wallpaper_cover(rect), |c| {
                        desktop.draw(c, regions, &ctx)
                    });
                painted.add(area);
                if area == self.display.bounds() {
                    break;
                }
            }
            painted
        } else {
            damage
        };
        self.display.present(area, desktop.pointer);
    }
}

pub fn run(
    boot: &Boot,
    mut memory: Arena,
    mut maps: KernelMap,
    mut process: Process,
    bus: Bus,
    mut driver: Driver,
) -> ! {
    let arena = &mut memory;
    let crate::hal::firmware::Startup {
        mut apps,
        bridge,
        game_clients,
    } = crate::hal::firmware::catalog(arena, APPS);
    let network = Network::connect(bridge, bus.network, maps.lan.take(), arena);
    let audio = Output::init(bus.audio, maps.hda.take(), arena);
    let (video, frame) = driver.activate(bus.display, maps.gpu.take(), maps.fifo.take(), arena);
    let devices = lumen::devices::Devices {
        graphics: driver.name,
        bits: boot.video.format.bytes() * 8,
        display_id: bus
            .display
            .map(|f| (f.vendor, f.product))
            .unwrap_or_default(),
        width: boot.video.width,
        height: boot.video.height,
        modes: driver.switchable,
        full_hd: driver.full_hd,
        sound: audio.as_ref().map(Output::name),
        app_audio: false,
        count: bus.functions,
        network_adapter: bus.network.is_some(),
        transport: network.as_ref().map(Network::name),
    };
    log!(
        "DEVICES display={} switchable={} audio={} nic={}",
        driver.name,
        devices.modes,
        devices.sound.is_some(),
        devices.network_adapter
    );
    log!(
        "DEVICES full_hd={} output={}",
        devices.full_hd,
        devices.sound.unwrap_or("none")
    );
    let mut display = Display::new(video, driver, frame, arena);
    let usb = crate::hal::usb::start(bus.xhci, maps.usb.take(), arena);
    let mut input = Input::init(usb);
    let (disk, profile, drives) = setup::start(
        boot,
        arena,
        &bus,
        &mut maps.storage,
        &mut display,
        &mut input,
    );
    arena.finish_setup();
    let encrypted = disk.as_ref().is_some_and(Disk::encrypted);
    if encrypted {
        arena.protect_unlock();
    }
    let live = disk.is_none() && boot.record.kind != lumen::storage::BootKind::Lab;
    let icon_count = lumen::desktop::ProgramIcons::PIXELS;
    let storage = if arena.remaining() > icon_count * 4 + 4 * 1024 * 1024 {
        arena.pixels(icon_count)
    } else {
        &mut [][..]
    };
    let mut icons = lumen::desktop::ProgramIcons::new(storage);
    if !process.attach(arena) {
        log!("KERNEL insufficient app memory");
    }
    let checks = process.inspect(&mut apps);
    process.reclaim(arena);
    let tasks = Tasks::new(process, arena);
    let web = web::BrowserService::new(arena);
    log!("KERNEL process slots={}", tasks.capacity());
    let fixed_bytes =
        boot.image_bytes.next_multiple_of(4096) + crate::hal::uefi::FIXED_PAGES * 4096;
    let used = arena.allocated() + fixed_bytes;
    log!("ICONS embedded={}", icons.catalogue(apps.as_slice()));
    let supported = apps.details().iter().filter(|info| info.is_ok()).count();
    log!(
        "CATALOG linked={} unavailable={}",
        supported,
        checks.checked - supported
    );
    log!(
        "GUARD programs={} imported={} failed={}",
        checks.checked,
        checks.imported,
        checks.failed
    );
    let stats = Stats {
        checks,
        devices,
        game_clients,
        encrypted,
        live,
        memory_mib: boot.memory_mib,
        committed_kib: used.div_ceil(1024),
        kernel_size: boot.image_bytes,
        generation: disk.as_ref().map(Disk::generation).unwrap_or(0),
        writable: disk.is_some(),
        ..Stats::default()
    };
    log!("PROFILE encrypted={}", stats.encrypted);
    log!(
        "PROFILE writable={} generation={} notes={} wall={} dark={}",
        stats.writable,
        stats.generation,
        profile.notes().len(),
        profile.preferences.wallpaper,
        profile.preferences.dark
    );
    let mut desktop = Desktop::new(display.bounds(), profile);
    if live {
        desktop.notify("Live desktop. Changes last until shutdown.", timer::ticks());
    }
    let mut regions = Regions::default();
    let mut system = System {
        apps,
        display,
        audio,
        next_audio: 0,
        network,
        input,
        disk,
        volumes: volumes::Volumes::new(bus, drives, usb, icons),
        memory,
        fixed_bytes,
        tasks,
        web,
        maps,
        clock: rtc::sample().unwrap_or_default(),
        stats,
        last_second: 0,
    };
    if desktop.profile.programs.count() > 0 {
        system.verify_catalog(&desktop.profile);
    }
    system.step(&mut desktop, &mut regions);
    log!(
        "DESKTOP ready ticks={} used={}KiB",
        timer::ticks(),
        (system.memory.allocated() + system.fixed_bytes).div_ceil(1024)
    );
    #[cfg(any(feature = "diagnostics", feature = "trace-apps"))]
    log!(
        "MEMORY kernel_stack_kib={}",
        system.maps.stack_high_water() / 1024
    );
    let mut active = (desktop.active(), desktop.workspace());
    loop {
        if !system.tasks.ready() && !system.web.ready() {
            system.stats.idle += 1;
            arch::idle();
        }
        system.step(&mut desktop, &mut regions);
        let current = (desktop.active(), desktop.workspace());
        if active != current {
            active = current;
            log!("DESKTOP focus={:?} workspace={}", current.0, current.1 + 1);
        }
    }
}
