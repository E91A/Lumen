use crate::compat::{broker::Dialog, App, State};

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub memory_mib: usize,
    pub committed_kib: usize,
    pub peak_kib: usize,
    pub web_kib: usize,
    pub kernel_size: usize,
    pub frames: u64,
    pub pixels: u64,
    pub cursor_moves: u64,
    pub idle: u64,
    pub task_capacity: usize,
    pub generation: u64,
    pub writable: bool,
    pub encrypted: bool,
    pub live: bool,
    pub checks: crate::compat::Report,
    pub devices: crate::devices::Devices,
    pub game_clients: super::games::Clients,
}

#[derive(Clone, Copy, Default)]
pub struct MediaView<'a> {
    pub icons: Option<&'a super::ProgramIcons<'a>>,
    pub directory: Option<&'a crate::storage::files::Directory>,
    pub inspected: Option<(usize, crate::compat::pe::Inspection)>,
    pub saved: Option<(usize, crate::compat::pe::Inspection)>,
    pub text: Option<(usize, &'a str)>,
    pub scan: Option<(usize, crate::compat::guard::Scan)>,
    pub arguments: &'a str,
    pub dependencies: &'a str,
}
impl MediaView<'_> {
    pub fn entries(&self) -> &[crate::storage::files::Entry] {
        self.directory.map(|d| d.entries()).unwrap_or_default()
    }

    pub fn installed(&self, id: usize) -> Option<crate::compat::pe::Inspection> {
        self.saved
            .filter(|(index, _)| *index == id)
            .map(|(_, inspection)| inspection)
    }

    pub fn program(&self, id: usize) -> Option<crate::compat::pe::Inspection> {
        self.inspected
            .filter(|(index, _)| *index == id)
            .map(|(_, inspection)| inspection)
    }
}

pub struct Context<'a> {
    pub web_frame: Option<lumen_page_wire::Frame<'a>>,
    pub apps: &'a [App],
    pub media: MediaView<'a>,
    pub details: &'a [crate::compat::pe::Inspection],
    pub clock: &'a super::Clock,
    pub ticks: u64,
    pub stats: Stats,
    pub tasks: [Task<'a>; TASK_LIMIT],
    pub terminal: Option<Slot>,
}

pub const TASK_LIMIT: usize = 3;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(u8);
impl Slot {
    pub const ALL: [Self; TASK_LIMIT] = [Self(0), Self(1), Self(2)];

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Default)]
pub struct Task<'a> {
    pub pid: u32,
    pub backing_kib: usize,
    pub abi: crate::compat::abi::Abi,
    pub name: &'a str,
    pub state: State,
    pub output: &'a str,
    pub icon: &'a [u32],
    pub calls: u64,
    pub slices: u64,
    pub surface: Option<&'a crate::compat::broker::window::Surface>,
    pub dialog: Option<&'a Dialog>,
}

impl<'a> Task<'a> {
    pub fn title(self) -> &'a str {
        self.surface
            .map(|s| s.title.as_str())
            .filter(|title| !title.is_empty())
            .unwrap_or(self.name)
    }
}

impl<'a> Context<'a> {
    pub fn memory_groups(&self) -> [usize; 3] {
        let apps: usize = self
            .tasks
            .iter()
            .filter(|t| t.state.active())
            .map(|t| t.backing_kib)
            .sum();
        [
            self.stats
                .committed_kib
                .saturating_sub(apps + self.stats.web_kib),
            self.stats.web_kib,
            apps,
        ]
    }

    pub fn task(&self, slot: Slot) -> Task<'a> {
        self.tasks[slot.index()]
    }

    pub fn label(&self, slot: Slot) -> crate::fixed::Text<64> {
        let current = self.task(slot);
        let matching = |p: &&Task| p.surface.is_some() && p.title() == current.title();
        let same = self.tasks.iter().filter(matching);
        if same.clone().count() < 2 {
            return crate::fixed::Text::from_str_lossy(current.title());
        }
        if same.filter(|p| p.abi == current.abi).count() == 1 {
            crate::text!(64, "{} · {}-bit", current.title(), current.abi.width() * 8)
        } else {
            crate::text!(64, "{} · {}", current.title(), current.pid)
        }
    }

    pub fn console(&self) -> Task<'a> {
        self.terminal
            .map(|slot| self.task(slot))
            .unwrap_or_default()
    }

    pub fn modal(&self) -> Option<(Slot, &'a Dialog)> {
        Slot::ALL
            .into_iter()
            .find_map(|slot| self.task(slot).dialog.map(|d| (slot, d)))
    }

    pub fn busy(&self) -> bool {
        self.tasks.iter().any(|t| t.state.active())
    }

    pub fn can_start(&self, graphical: bool) -> bool {
        (graphical || !self.console().state.active())
            && self.tasks.iter().filter(|t| t.state.active()).count()
                < self.stats.task_capacity.max(1)
    }
}
