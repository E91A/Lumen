use super::{log, timer, Arena, Process, State, System};
use lumen::{
    compat::memory::MIB,
    desktop::{Desktop, Slot, Task, TASK_LIMIT},
};

pub(super) const FULL: &str = "No free app slot. Close a Windows app in Activity.";

pub(super) struct Tasks {
    entries: [Option<Process>; TASK_LIMIT],
    pub terminal: Option<Slot>,
    next: usize,
}

impl Tasks {
    pub fn new(first: Process, memory: &mut Arena) -> Self {
        let mut entries = [Some(first), None, None];
        for slot in &mut entries[1..] {
            if memory.remaining() < MIB {
                break;
            }
            *slot = Some(Process::dormant(memory));
        }
        Self {
            entries,
            terminal: None,
            next: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.entries.iter().flatten().count()
    }

    pub fn active(&self) -> bool {
        self.entries.iter().flatten().any(Process::active)
    }

    pub fn ready(&self) -> bool {
        self.entries
            .iter()
            .flatten()
            .any(|p| p.state == State::Running)
    }

    pub fn get(&mut self, slot: Slot) -> Option<&mut Process> {
        self.entries[slot.index()].as_mut()
    }

    fn idle(&self) -> Option<Slot> {
        Slot::ALL.into_iter().find(|slot| {
            self.entries[slot.index()]
                .as_ref()
                .is_some_and(|p| !p.active())
        })
    }

    pub fn reclaim(&mut self, memory: &mut Arena) {
        for p in self.entries.iter_mut().flatten() {
            p.reclaim(memory);
        }
    }

    pub fn scratch(&mut self, memory: &mut Arena) -> Option<&mut Process> {
        let p = self.get(self.idle()?)?;
        p.attach(memory).then_some(p)
    }

    pub fn reserve(&mut self, graphical: bool, memory: &mut Arena) -> Option<&mut Process> {
        if !graphical
            && self.terminal.is_some_and(|id| {
                self.entries[id.index()]
                    .as_ref()
                    .is_some_and(Process::active)
            })
        {
            return None;
        }
        let slot = self.idle()?;
        if !self.get(slot)?.attach(memory) {
            return None;
        }
        if !graphical {
            self.terminal = Some(slot);
        } else if self.terminal == Some(slot) {
            self.terminal = None;
        }
        self.get(slot)
    }

    pub fn views(&self) -> [Task<'_>; TASK_LIMIT] {
        core::array::from_fn(|i| {
            let Some(p) = &self.entries[i] else {
                return Task::default();
            };
            Task {
                pid: p.id,
                backing_kib: p.backing_kib(),
                abi: p.abi,
                name: p.name.as_str(),
                icon: p.icon,
                state: p.state,
                calls: p.calls,
                slices: p.ticks,
                output: p.services.output.as_str(),
                surface: if p.active() {
                    p.services.window.surface()
                } else {
                    None
                },
                dialog: if p.state == State::Dialog {
                    p.services.dialog.as_ref()
                } else {
                    None
                },
            }
        })
    }

    pub fn answer(&mut self, line: &str) {
        if let Some(owner) = self
            .entries
            .iter_mut()
            .flatten()
            .find(|p| p.state == State::Dialog)
        {
            owner.answer("");
        } else if let Some(p) = self.terminal.and_then(|id| self.get(id)) {
            p.answer(line);
        }
    }

    fn rotate(&mut self) -> Slot {
        let slot = Slot::ALL[self.next];
        self.next = (self.next + 1) % TASK_LIMIT;
        slot
    }
}

impl System {
    pub(super) fn schedule(&mut self, desktop: &mut Desktop) {
        let start = timer::ticks();
        for _ in 0..TASK_LIMIT {
            let slot = self.tasks.rotate();
            let Some(p) = self.tasks.get(slot).filter(|p| p.active()) else {
                continue;
            };
            let before = p.state;
            p.slice(&self.maps, &mut self.memory, |clip| {
                let now = timer::ticks();

                if !self.stats.devices.app_audio || now < self.next_audio {
                    return false;
                }
                let ok = self.audio.as_mut().is_some_and(|out| out.play(clip));
                if ok {
                    self.next_audio = now + timer::HZ * 2 / 5;
                    log!("AUDIO app playback");
                }
                ok
            });
            if before != p.state {
                match p.state {
                    State::Input(_) => log!("APP state=Input id={}", p.id),
                    state => log!("APP state={:?} id={}", state, p.id),
                }
                desktop.process_changed(&self.snapshot(), slot);
            }

            if timer::ticks() != start {
                break;
            }
        }
    }
}
