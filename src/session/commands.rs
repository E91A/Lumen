use super::System;
use crate::{arch::timer, hal::io, log};
use lumen::{
    desktop::{Command, Desktop},
    text,
};

impl System {
    pub(super) fn handle(&mut self, desktop: &mut Desktop, cmd: Command) {
        match cmd {
            Command::Prepare(source, arguments) => {
                use lumen::desktop::{LibraryAction, ProgramSource};
                let open = match source {
                    ProgramSource::Drive(id) => {
                        Command::Media(lumen::storage::explorer::Request::Open(id))
                    }
                    ProgramSource::Saved(slot) => Command::Library(LibraryAction::Open(slot)),
                };
                self.handle(desktop, open);
                self.volumes.arguments(source, arguments);
            }
            Command::Library(action) => self.library(desktop, action),
            Command::Media(request) => {
                use super::volumes::ResultView;
                let process = if self.volumes.needs_process(&request) {
                    self.tasks.scratch(&mut self.memory)
                } else {
                    None
                };
                match self.volumes.request(
                    request,
                    &mut self.maps.storage,
                    process,
                    &mut self.memory,
                ) {
                    Ok(ResultView::Folder) => desktop.media_folder(),
                    Ok(ResultView::Html(id)) => {
                        let view = self.volumes.view();
                        if let Some((_, source)) = view.text.filter(|(index, _)| *index == id) {
                            self.web.open_local(
                                desktop,
                                &mut self.network,
                                &mut self.memory,
                                source,
                            );
                        }
                    }
                    Ok(ResultView::Preview(id, kind)) => desktop.media_ready(id, kind, false),
                    Ok(ResultView::Ask(id)) => {
                        desktop.media_ready(id, lumen::storage::files::Kind::Executable, true)
                    }
                    Err(message) => desktop.notify(message, timer::ticks()),
                }
            }
            Command::RunFile(id) => {
                let Some(process) = self
                    .tasks
                    .reserve(self.volumes.graphical(), &mut self.memory)
                else {
                    desktop.notify(super::tasks::FULL, timer::ticks());
                    return;
                };
                if let Err(reason) = self.volumes.run(id, process, &self.maps) {
                    desktop.load_error(text!(180, "Cannot open program. {}", reason).as_str());
                }
            }
            Command::Run(id, line) => {
                let Some(&app) = self.apps.as_slice().get(id) else {
                    return;
                };
                let graphical = matches!(self.apps.details().get(id),Some(Ok(d)) if d.graphical);
                let Some(process) = self.tasks.reserve(graphical, &mut self.memory) else {
                    desktop.notify(super::tasks::FULL, timer::ticks());
                    return;
                };
                if let Err(e) = process.start(&self.maps, app, line.as_str()) {
                    let msg = text!(180, "Cannot open {}. {}", app.name, e);
                    log!("APP rejected={} reason={}", app.name, e);
                    desktop.load_error(msg.as_str());
                }
            }
            Command::Program(slot, event) => {
                if let Some(p) = self.tasks.get(slot) {
                    p.event(event);
                }
            }
            Command::Answer(line) => self.tasks.answer(line.as_str()),
            Command::Stop(slot) => {
                if let Some(p) = self.tasks.get(slot).filter(|p| p.active()) {
                    p.stop();
                    desktop.process_changed(&self.snapshot(), slot);
                }
            }
            Command::Resolution(mode) => {
                if self.display.change_mode(mode, &mut self.memory) {
                    let bounds = self.display.bounds();
                    self.stats.devices.width = bounds.w as usize;
                    self.stats.devices.height = bounds.h as usize;
                    desktop.resize(bounds);
                    log!("DISPLAY mode={}x{}", bounds.w, bounds.h);
                } else {
                    desktop.notify("Display mode unavailable", timer::ticks());
                }
            }
            Command::AppAudio => {
                if self.audio.is_some() {
                    self.stats.devices.app_audio ^= true;
                    let enabled = self.stats.devices.app_audio;
                    log!("AUDIO apps={}", enabled);
                    desktop.notify(
                        if enabled {
                            "App sounds allowed until reboot"
                        } else {
                            "App sounds muted"
                        },
                        timer::ticks(),
                    );
                }
            }
            Command::Sound => {
                let started = self
                    .audio
                    .as_mut()
                    .is_some_and(|out| out.play(lumen::devices::sound::Clip::Chime));
                log!("AUDIO playback={}", started);
                if !started {
                    desktop.notify("Audio output unavailable", timer::ticks());
                }
            }
            Command::Verify => {
                self.verify_catalog(&desktop.profile);
                log!(
                    "GUARD verified={} failed={}",
                    self.stats.checks.checked,
                    self.stats.checks.failed
                );
                let message = if self.stats.checks.failed == 0 {
                    "Program checksums match"
                } else {
                    "Program integrity check failed"
                };
                desktop.notify(message, timer::ticks());
            }
            Command::Games(client) => {
                if self.tasks.active() || !self.stats.game_clients.has(client) {
                    return;
                }
                if desktop.save_pending() && !self.commit(desktop) {
                    return;
                }

                log!("POWER game client={:?}", client);
                io::write(0x505, client.exit_code());
                desktop.notify("Windows handoff is unavailable", timer::ticks());
            }
            Command::Lock => {
                if !self.stats.encrypted {
                    return;
                }
                if let Some(link) = &mut self.network {
                    link.cancel();
                }
                self.web.close(&mut self.memory);
                desktop.reset_browser();

                self.web
                    .network(desktop, &mut self.network, &mut self.memory, &self.maps);
                self.volumes.release(&mut self.memory);
                if desktop.save_pending() {
                    self.commit(desktop);
                }
                if let Some(disk) = self.disk.as_mut() {
                    self.memory
                        .unlock_with(|scratch| {
                            super::setup::lock(&mut self.display, &mut self.input, disk, scratch);
                        })
                        .expect("protected password workspace");
                    desktop.notify("Profile unlocked", timer::ticks());
                }
            }
            Command::Shutdown => {
                if desktop.save_pending() && !self.commit(desktop) {
                    return;
                }
                log!("POWER shutdown");
                io::power_off();
            }
            Command::Open(_) | Command::CloseTerminal => unreachable!("desktop-only action"),
        }
    }
}
