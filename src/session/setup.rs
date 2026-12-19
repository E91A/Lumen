use crate::{
    arch,
    hal::{
        arena::Arena,
        disk::Disk,
        display::Display,
        entropy,
        input::{Event, Input},
        io,
        pci::Bus,
        storage::{self, Drive, Drives},
        uefi::{
            Boot, EMBEDDED_MBR, EMBEDDED_STAGE2, EMBEDDED_UEFI_BOOT, FLAG_FORCE_LIVE,
            FLAG_FRENCH_KBD,
        },
    },
    log,
};
use lumen::{
    input::Key,
    profile::{vault, Profile},
    setup::{Choice, DriveMode, Page, Request, Setup},
    storage::{
        self as layout, BootKind, BootPayloads, Device, Error, InstallMode, Progress, Record,
    },
    ui::{Point, Rect},
};

struct Screen<'a> {
    form: Setup,
    display: &'a mut Display,
    input: &'a mut Input,
    pointer: Point,
    left: bool,
    dirty: Rect,
}

impl<'a> Screen<'a> {
    fn new(display: &'a mut Display, input: &'a mut Input, page: Page) -> Self {
        let bounds = display.bounds();
        Self {
            form: Setup::new(page),
            display,
            input,
            pointer: Point::new(bounds.w - 124, bounds.h - 132),
            left: false,
            dirty: bounds,
        }
    }

    fn draw(&mut self) {
        let bounds = self.display.bounds();
        let box_to_paint = self.dirty;
        let area = if !box_to_paint.empty() {
            self.display.compose(box_to_paint, 0, Rect::default(), |c| {
                self.form.draw(c, bounds, self.pointer)
            })
        } else {
            box_to_paint
        };
        self.display.present(area, self.pointer);
        self.dirty = Rect::new(0, 0, 0, 0);
    }

    fn refresh(&mut self) {
        self.dirty = self.form.panel(self.display.bounds());
        self.draw();
    }

    fn wait(&mut self) -> Request {
        let bounds = self.display.bounds();
        let panel = self.form.panel(bounds);
        let mut previous = None;
        self.dirty = self.dirty.union(panel);
        loop {
            self.draw();
            if previous != Some(self.form.page()) {
                previous = Some(self.form.page());
                log!("SETUP page={:?}", self.form.page());
            }
            arch::idle();
            for _ in 0..96 {
                let Some(event) = self.input.poll(self.form.french()) else {
                    break;
                };
                let request = match event {
                    Event::Key(stroke) => {
                        self.dirty = panel;
                        self.form.key(stroke)
                    }
                    Event::Pointer(motion) => {
                        let old = self.pointer;
                        self.pointer.x = (old.x + motion.dx).clamp(0, bounds.w - 1);
                        self.pointer.y = (old.y + motion.dy).clamp(0, bounds.h - 1);
                        let pressed = motion.left && !self.left;
                        self.left = motion.left;
                        if self.form.redraw_hover(bounds, old, self.pointer)
                            || pressed
                            || motion.wheel != 0
                        {
                            self.dirty = panel;
                        }
                        self.form.wheel(motion.wheel);
                        if pressed {
                            self.form.click(bounds, self.pointer)
                        } else {
                            None
                        }
                    }
                };
                if let Some(request) = request {
                    if request == Request::Shutdown {
                        shutdown();
                    }
                    self.refresh();
                    return request;
                }
            }
        }
    }

    fn list(&mut self, drives: &mut Drives, kernel_bytes: usize) {
        let mut choices = [Choice::default(); storage::MAX_DRIVES];
        let mut count = 0;
        for (slot, d) in drives.iter_mut().enumerate() {
            let Some(disk) = d else {
                continue;
            };
            let check = layout::inspect(disk, kernel_bytes);
            log!("SETUP drive={} check={:?}", disk.name, check);
            let (mode, free_mib) = match check {
                Ok(plan) => {
                    let m = match plan {
                        InstallMode::BlankStandalone => DriveMode::Blank,
                        InstallMode::DualBootGpt {
                            existing_partitions,
                            ..
                        } => DriveMode::DualGpt(existing_partitions),
                        InstallMode::DualBootMbr {
                            existing_partitions,
                            ..
                        } => DriveMode::DualMbr(existing_partitions),
                    };
                    (m, plan.free_mib(disk.sectors()))
                }
                Err(_) => (DriveMode::Blank, 0),
            };
            choices[count] = Choice {
                port: disk.name,
                model: disk.model,
                mib: disk.sectors() / 2048,
                free_mib,
                mode,
                eligible: check.is_ok(),
                slot,
            };
            count += 1;
        }
        let eligible = choices[..count].iter().filter(|c| c.eligible).count();
        log!("SETUP candidates={} total={}", eligible, count);
        self.form.drives(&choices[..count]);
    }

    fn install(&mut self, disk: &mut Drive, source: &[u8]) -> Result<Record, Error> {
        let id = entropy::id().ok_or(Error::Unsupported)?;
        let mode = layout::inspect(disk, source.len())?;
        let payloads = BootPayloads {
            mbr: EMBEDDED_MBR,
            stage2: EMBEDDED_STAGE2,
            uefi_boot: EMBEDDED_UEFI_BOOT,
            kernel: source,
        };
        log!("SETUP checking {} mode={:?}", disk.name, mode);
        let record = layout::install_with_plan(disk, mode, id, &payloads, |progress| {
            if matches!(progress, Progress::Checking(_)) {
                for _ in 0..32 {
                    match self.input.poll(self.form.french()) {
                        None => break,
                        Some(Event::Key(stroke)) if stroke.key == Key::Escape => return false,
                        _ => (),
                    }
                }
            }
            let update = match progress {
                Progress::Checking(n) | Progress::Copying(n) => n % 4 == 0,
                Progress::Verifying => true,
            };
            if matches!(
                progress,
                Progress::Checking(25 | 50 | 75 | 100)
                    | Progress::Copying(50 | 100)
                    | Progress::Verifying
            ) {
                log!("SETUP progress={:?}", progress);
            }
            if update {
                self.form.progress(progress);
                self.refresh();
            }
            true
        })?;
        log!(
            "SETUP installed={} verified=true layout={:?}",
            disk.name,
            record.layout
        );
        Ok(record)
    }

    fn unlock(&mut self, disk: &mut Disk, initial: bool, memory: &mut [vault::Block]) -> Profile {
        self.form.profile(initial);
        loop {
            let command = self.wait();
            if !matches!(command, Request::Create | Request::Unlock) {
                continue;
            }
            let init = initial && command == Request::Create;
            let result = disk.open(self.form.secret(), init, self.form.french(), memory);
            self.form.wipe();
            match result {
                Ok(profile) => {
                    log!("PROFILE unlocked generation={}", disk.generation());
                    return profile;
                }
                Err(error) => {
                    log!("PROFILE unlock failed");
                    let message = match error {
                        vault::Error::Locked | vault::Error::Password => {
                            "Cannot unlock. Check your passphrase and keyboard."
                        }
                        vault::Error::Random => "This PC has no supported random source.",
                        _ => "Could not access encrypted storage. No reset was made.",
                    };
                    self.form.again(message);
                }
            }
        }
    }
}

fn shutdown() -> ! {
    log!("POWER shutdown");
    io::power_off()
}

fn find(drives: &mut Drives, record: &Record) -> Option<Drive> {
    let mut matched = None;
    for (index, d) in drives.iter_mut().enumerate() {
        let Some(drive) = d else {
            continue;
        };
        if layout::recognize(drive, record).is_ok() && matched.replace(index).is_some() {
            return None;
        }
    }
    drives[matched?].take().filter(|disk| !disk.read_only())
}

pub(super) fn lock(
    display: &mut Display,
    input: &mut Input,
    disk: &mut Disk,
    memory: &mut [vault::Block],
) {
    disk.lock();
    let mut screen = Screen::new(display, input, Page::Unlock);
    screen.unlock(disk, false, memory);
}

pub(super) fn start(
    boot: &Boot,
    arena: &mut Arena,
    bus: &Bus,
    controllers: &mut storage::Controllers,
    display: &mut Display,
    input: &mut Input,
) -> (Option<Disk>, Profile, Option<Drives>) {
    if boot.record.kind == BootKind::Lab {
        let empty = Some(core::array::from_fn(|_| None));
        return match Disk::lab() {
            Some((d, p)) => (Some(d), p, empty),
            None => (None, Profile::default(), empty),
        };
    }
    let mut screen = Screen::new(display, input, Page::Welcome);
    if boot.has_flag(FLAG_FRENCH_KBD) {
        screen.form.set_french(true);
    }
    if boot.record.kind == BootKind::Setup && boot.has_flag(FLAG_FORCE_LIVE) {
        log!("SETUP live");
        let mut profile = Profile::default();
        profile.preferences.french = screen.form.french();
        return (None, profile, None);
    }
    let mut drives: Option<Drives> = None;
    let mut system = None;
    if boot.record.kind == BootKind::Installed {
        let available = drives.insert(storage::discover(bus, controllers, arena));
        if let Some(drive) = find(available, &boot.record) {
            system = Some((drive, boot.record));
        } else {
            screen
                .form
                .failure("Cannot identify a unique Lumen system drive.");
        }
    }
    loop {
        if let Some((mut drive, record)) = system.take() {
            if !arena.can_install() {
                screen.display.drop_cache(arena);
            }
            if !arena.can_install() {
                screen
                    .form
                    .failure("Insufficient memory for encrypted storage.");
                continue;
            }
            let Some(region) = record.data_region(drive.sectors()) else {
                screen
                    .form
                    .failure("Could not locate the Lumen data partition.");
                continue;
            };
            match vault::fresh_at(&mut drive, region) {
                Ok(initial) => {
                    let mut disk = Disk::sealed(drive, record);
                    if let Some(profile) =
                        arena.unlock_with(|memory| screen.unlock(&mut disk, initial, memory))
                    {
                        return (Some(disk), profile, drives);
                    }
                    screen
                        .form
                        .failure("Insufficient memory for encrypted storage.");
                }
                Err(_) => screen
                    .form
                    .failure("Could not read the Lumen data partition."),
            }
        }
        match screen.wait() {
            Request::Live => {
                log!("SETUP live");
                let mut profile = Profile::default();
                profile.preferences.french = screen.form.french();
                return (None, profile, drives);
            }
            Request::Probe if boot.record.kind == BootKind::Setup => {
                if arena.installer().is_empty() {
                    screen.form.failure(
                        "Try without installing. This PC needs more RAM for encrypted storage.",
                    );
                    continue;
                }
                let kernel_len = arena.installer().len();
                screen.list(
                    drives.get_or_insert_with(|| storage::discover(bus, controllers, arena)),
                    kernel_len,
                );
            }
            Request::Install(slot) if boot.record.kind == BootKind::Setup => {
                if !arena.can_install() {
                    screen.display.drop_cache(arena);
                }
                if arena.installer().is_empty() || !arena.can_install() {
                    screen.form.failure(
                        "Insufficient memory for encrypted storage. No changes were made.",
                    );
                    continue;
                }
                let Some(available) = drives.as_mut() else {
                    continue;
                };
                let Some(drive) = available.get_mut(slot).and_then(Option::as_mut) else {
                    continue;
                };
                match screen.install(drive, arena.installer()) {
                    Ok(record) => {
                        arena.finish_setup();
                        screen.form.complete();
                        if screen.wait() == Request::Begin {
                            system = available[slot].take().map(|d| (d, record));
                        }
                    }
                    Err(Error::Interrupted) => {
                        let kernel_len = arena.installer().len();
                        screen.list(available, kernel_len);
                    }
                    Err(error) => {
                        log!("SETUP refused={:?}", error);
                        screen.form.failure(match error {
                            Error::Occupied => {
                                "The selected drive contains data. Nothing was written."
                            }
                            Error::Unsupported => "Hardware randomness is unavailable.",
                            _ => "Installation failed. Check the selected drive.",
                        });
                    }
                }
            }
            _ => (),
        }
    }
}
