use super::{callbacks, Arena, Process, State};
use crate::hal::arena::OwnedPin;
use lumen::compat::broker::{window::Surface, Broker, Dialog, Transcript};

#[derive(Default)]
pub(super) struct Runtime {
    pub services: Broker,
    pub callbacks: callbacks::Stack,
    started: bool,
}

#[derive(Default)]
pub(super) struct Resources {
    live: Option<OwnedPin<Runtime>>,
    finished: Transcript,
}

impl Resources {
    pub fn backing_bytes(&self) -> usize {
        if self.live.is_some() {
            core::mem::size_of::<Runtime>().next_multiple_of(crate::hal::arena::PAGE)
        } else {
            0
        }
    }

    pub fn reserve(&mut self, arena: &mut Arena) -> bool {
        if self.live.is_none() {
            self.live = arena.try_pin_owned(Runtime::default());
        }
        self.live.is_some()
    }

    pub fn begin(&mut self) -> Option<&mut Runtime> {
        let runtime = self.live.as_deref_mut()?;
        if runtime.started {
            *runtime = Runtime::default();
        }
        runtime.started = true;
        Some(runtime)
    }

    pub fn running(&mut self) -> &mut Runtime {
        self.live.as_deref_mut().expect("active process resources")
    }

    pub fn release(&mut self, memory: &mut Arena) {
        if let Some(mut runtime) = self.live.take() {
            if runtime.started {
                self.finished = core::mem::take(&mut runtime.services.output);
            }
            memory.release_pin(runtime);
        }
    }
}

impl Process {
    pub fn output(&self) -> &str {
        match self.resources.live.as_deref() {
            Some(runtime) if runtime.started => runtime.services.output.as_str(),
            _ => self.resources.finished.as_str(),
        }
    }

    pub fn surface(&self) -> Option<&Surface> {
        if !self.active() {
            return None;
        }
        self.resources.live.as_deref()?.services.window.surface()
    }

    pub fn dialog(&self) -> Option<&Dialog> {
        if self.state != State::Dialog {
            return None;
        }
        self.resources.live.as_deref()?.services.dialog.as_ref()
    }
}
