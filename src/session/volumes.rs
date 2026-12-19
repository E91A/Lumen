use crate::{
    arch::paging::KernelMap,
    hal::{
        arena::Arena,
        pci::Bus,
        storage::{self, Controllers, Drives},
    },
    log,
    process::Process,
};
use lumen::{
    compat::{
        guard::{Fingerprint, Scan},
        pe::{self, Inspection},
    },
    desktop::{MediaView, ProgramIcons},
    storage::{
        explorer::{Explorer, Request},
        files::{Kind, MAX_FILE},
    },
};
use zeroize::Zeroize;

const READ: &str = "Could not read that file or folder.";
const SPACE: &str = "Insufficient memory to open a file.";
const BUSY: &str = super::tasks::FULL;
const NO_TEXT: &str = "Only UTF-8 text up to 64 KB can be previewed.";

pub(super) enum ResultView {
    Folder,
    Html(usize),
    Preview(usize, Kind),
    Ask(usize),
}

mod library;
mod program;
pub(super) use library::describe;

use lumen::{desktop::ProgramSource as Origin, fixed::Text};

pub(super) struct Volumes {
    bus: Bus,
    drives: Option<Drives>,
    usb: Option<&'static crate::hal::usb::Shared>,
    explorer: Explorer,
    icons: ProgramIcons<'static>,
    content: Option<&'static mut [u8]>,
    length: usize,
    text: Option<usize>,
    scan: Option<(usize, Scan)>,
    inspection: Option<(Origin, Inspection)>,
    approval: Option<(Origin, Fingerprint)>,
    arguments: Text<256>,
    dependencies: Text<256>,
}

impl Volumes {
    pub fn new(
        bus: Bus,
        drives: Option<Drives>,
        usb: Option<&'static crate::hal::usb::Shared>,
        icons: ProgramIcons<'static>,
    ) -> Self {
        Self {
            bus,
            drives,
            usb,
            icons,
            explorer: Explorer::default(),
            content: None,
            length: 0,
            text: None,
            scan: None,
            inspection: None,
            approval: None,
            arguments: Text::new(),
            dependencies: Text::new(),
        }
    }

    pub fn needs_process(&self, req: &Request) -> bool {
        match *req {
            Request::Open(id) | Request::Preview(id) => self
                .explorer
                .view()
                .entries()
                .get(id)
                .is_some_and(|e| e.kind == Kind::Executable && e.size <= MAX_FILE),
            _ => false,
        }
    }

    pub fn release(&mut self, arena: &mut Arena) {
        if self.content.is_none()
            && self.scan.is_none()
            && self.inspection.is_none()
            && self.arguments.is_empty()
            && self.dependencies.is_empty()
        {
            return;
        }
        self.clear();
        if let Some(content) = self.content.take() {
            arena.release(content);
        }
    }

    pub fn view(&self) -> MediaView<'_> {
        let text = self.text.and_then(|id| {
            let bytes = self.content.as_deref()?.get(..self.length)?;
            let s = core::str::from_utf8(bytes).ok()?;
            Some((id, s.trim_start_matches('\u{feff}')))
        });
        let (inspected, saved) = match self.inspection {
            Some((Origin::Drive(id), result)) => (Some((id, result)), None),
            Some((Origin::Saved(slot), result)) => (None, Some((slot, result))),
            None => (None, None),
        };
        MediaView {
            icons: Some(&self.icons),
            directory: Some(self.explorer.view()),
            inspected,
            saved,
            text,
            scan: self.scan,
            arguments: self.arguments.as_str(),
            dependencies: self.dependencies.as_str(),
        }
    }

    pub fn arguments(&mut self, source: Origin, args: Text<256>) {
        if matches!(self.approval,Some((origin,_)) if origin==source) {
            self.arguments = args;
        }
    }

    pub fn graphical(&self) -> bool {
        matches!(self.inspection,Some((_,Ok(info))) if info.graphical)
    }

    pub fn clear(&mut self) {
        if let Some(content) = &mut self.content {
            content[..self.length].zeroize();
        }
        self.text = None;
        self.scan = None;
        self.arguments = Text::new();
        self.dependencies = Text::new();
        self.inspection = None;
        self.approval = None;
        self.length = 0;
    }

    fn reserve(&mut self, arena: &mut Arena, length: usize) -> Result<(), &'static str> {
        let capacity = length.max(1).next_multiple_of(crate::hal::arena::PAGE);
        if self.content.as_ref().is_some_and(|b| b.len() < capacity) {
            self.release(arena);
        }
        if self.content.is_none() {
            self.content = Some(arena.scratch(capacity).ok_or(SPACE)?);
        }
        Ok(())
    }

    fn scan_file(
        &mut self,
        arena: &mut Arena,
        id: usize,
        len: usize,
    ) -> Result<Scan, &'static str> {
        self.reserve(arena, len)?;
        self.length = len;
        let result = self
            .content
            .as_deref_mut()
            .zip(self.drives.as_mut())
            .ok_or(READ)
            .and_then(|(bytes, drives)| {
                let file = &mut bytes[..len];
                self.explorer.read(drives, id, file).map_err(|_| READ)?;
                Ok(Scan::file(file))
            });
        self.release(arena);
        result
    }

    fn scan_result(&mut self, id: usize, kind: Kind, scan: Scan) -> ResultView {
        log!("GUARD file blocked={}", scan.blocked());
        self.scan = Some((id, scan));
        ResultView::Preview(id, kind)
    }

    pub fn request(
        &mut self,
        req: Request,
        controllers: &mut Controllers,
        process: Option<&mut Process>,
        arena: &mut Arena,
    ) -> Result<ResultView, &'static str> {
        self.clear();
        let drives = self
            .drives
            .get_or_insert_with(|| storage::discover(&self.bus, controllers, arena));
        if let Some(host) = self.usb.take() {
            storage::add_removable(drives, host);
        }
        let id = match req {
            Request::Scan => {
                self.explorer.scan(drives);
                self.icons
                    .clear_drive(|pixels| arena.release_pixels(pixels));
                log!("FILES volumes={}", self.explorer.view().entries().len());
                return Ok(ResultView::Folder);
            }
            Request::Up => {
                self.explorer.up(drives).map_err(|_| READ)?;
                self.icons
                    .clear_drive(|pixels| arena.release_pixels(pixels));
                log!("FILES up entries={}", self.explorer.view().entries().len());
                return Ok(ResultView::Folder);
            }
            Request::Open(id) | Request::Preview(id) | Request::Check(id) => id,
        };
        let entry = *self.explorer.view().entries().get(id).ok_or(READ)?;
        if matches!(req, Request::Check(_)) || entry.kind == Kind::Other {
            if entry.kind.container() {
                return Err("Select a single file to scan.");
            }
            if entry.size > MAX_FILE {
                return Err("Select a file up to 4 MiB to scan.");
            }
            let scan = self.scan_file(arena, id, entry.size)?;
            return Ok(self.scan_result(id, entry.kind, scan));
        }
        match entry.kind {
            Kind::Volume | Kind::Folder => {
                self.explorer.enter(drives, id).map_err(|_| READ)?;
                self.icons
                    .clear_drive(|pixels| arena.release_pixels(pixels));
                log!(
                    "FILES directory entries={}",
                    self.explorer.view().entries().len()
                );
                return Ok(ResultView::Folder);
            }
            Kind::Executable if entry.size > MAX_FILE => {
                return Err("This executable exceeds the 4 MB limit.")
            }
            Kind::Executable if process.is_none() => return Err(BUSY),
            Kind::Text if entry.size > 64 * 1024 => return Err(NO_TEXT),
            Kind::Html if entry.size == 0 || entry.size > 160 * 1024 => {
                return Err("Use an HTML document up to 160 KB.")
            }
            _ => (),
        }
        self.reserve(
            arena,
            if entry.kind == Kind::Executable {
                MAX_FILE
            } else {
                entry.size
            },
        )?;
        let drives = self.drives.as_mut().ok_or(READ)?;
        let file = &mut self.content.as_deref_mut().ok_or(SPACE)?[..entry.size];
        self.length = entry.size;
        self.explorer.read(drives, id, file).map_err(|_| READ)?;
        if matches!(entry.kind, Kind::Text | Kind::Html) {
            let scan = Scan::file(file);
            if scan.blocked() {
                self.release(arena);
                return Ok(self.scan_result(id, entry.kind, scan));
            }
            let s = core::str::from_utf8(file).map_err(|_| NO_TEXT)?;
            if s.chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            {
                return Err(NO_TEXT);
            }
            self.text = Some(id);
            if entry.kind == Kind::Html && matches!(req, Request::Open(_)) {
                log!("FILES local page ready");
                return Ok(ResultView::Html(id));
            }
            log!("FILES text ready");
            return Ok(ResultView::Preview(id, entry.kind));
        }
        let compatible = self.inspect(Origin::Drive(id), process.ok_or(BUSY)?, arena);
        log!(
            "FILES disk program compatible={} bytes={} selection={}",
            compatible,
            entry.size,
            self.length
        );
        if matches!(req, Request::Open(_)) && compatible {
            Ok(ResultView::Ask(id))
        } else {
            Ok(ResultView::Preview(id, entry.kind))
        }
    }
}
