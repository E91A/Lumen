use super::System;
use crate::{arch::timer, log};
use lumen::{
    compat::Report,
    desktop::{Desktop, LibraryAction},
    profile::Profile,
    text,
};

impl System {
    pub(super) fn verify_catalog(&mut self, profile: &Profile) {
        let mut report = Report::verify(self.apps.as_slice());
        if let Some(disk) = self.disk.as_mut() {
            self.volumes
                .verify_saved(&mut report, disk, profile, &mut self.memory);
        }
        self.stats.checks = report;
    }

    pub(super) fn library(&mut self, desktop: &mut Desktop, action: LibraryAction) {
        let now = timer::ticks();
        let Some(disk) = self.disk.as_mut().filter(|d| d.encrypted()) else {
            desktop.notify("Install Lumen to save programs.", now);
            return;
        };
        let result = match action {
            LibraryAction::Store(id) => {
                self.volumes
                    .store(disk, &mut desktop.profile, self.apps.as_slice(), id)
            }
            LibraryAction::Remove(id) => disk
                .remove_program(&mut desktop.profile, id)
                .map_err(super::volumes::describe),
            LibraryAction::Open(slot) | LibraryAction::Preview(slot) => {
                let Some(process) = self.tasks.scratch(&mut self.memory) else {
                    desktop.notify(super::tasks::FULL, now);
                    return;
                };
                match self.volumes.prepare_saved(
                    disk,
                    &desktop.profile,
                    slot,
                    process,
                    &mut self.memory,
                ) {
                    Ok(compatible) => {
                        log!("LIBRARY inspected={} compatible={}", slot, compatible);
                        desktop.saved_program_ready(
                            slot,
                            compatible && matches!(action, LibraryAction::Open(_)),
                        );
                    }
                    Err(reason) => {
                        log!("LIBRARY read failed");
                        desktop.notify(reason, now);
                    }
                }

                return;
            }
            LibraryAction::Run(slot) => {
                let Some(process) = self
                    .tasks
                    .reserve(self.volumes.graphical(), &mut self.memory)
                else {
                    desktop.notify(super::tasks::FULL, now);
                    return;
                };
                if let Err(error) =
                    self.volumes
                        .run_saved(&desktop.profile, slot, process, &self.maps)
                {
                    desktop.load_error(text!(180, "Cannot open program. {}", error).as_str());
                }
                return;
            }
        };
        match result {
            Ok(generation) => {
                self.stats.generation = generation;
                self.stats.writable = true;
                let stored = matches!(action, LibraryAction::Store(_));
                log!(
                    "LIBRARY updated saved={} generation={}",
                    desktop.profile.programs.count(),
                    generation
                );
                desktop.library_updated(stored, now);
                self.verify_catalog(&desktop.profile);
            }
            Err(reason) => desktop.notify(reason, now),
        }
    }
}
