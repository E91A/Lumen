use super::{Frame, Process, State};
use crate::log;
use lumen::compat::broker::callbacks::{Callbacks, Next};

struct Saved {
    frame: Frame,
    pending: Callbacks,
}

#[derive(Default)]
pub(super) struct Stack {
    entries: [Option<Saved>; 4],
    count: usize,
}

impl Stack {
    pub fn push(&mut self, frame: Frame, pending: Callbacks) -> bool {
        let Some(slot) = self.entries.get_mut(self.count) else {
            return false;
        };
        *slot = Some(Saved { frame, pending });
        self.count += 1;
        true
    }

    fn last(&mut self) -> Option<&mut Saved> {
        self.entries.get_mut(self.count.checked_sub(1)?)?.as_mut()
    }

    fn pop(&mut self) {
        self.count -= 1;
        self.entries[self.count] = None;
    }

    fn clear(&mut self) {
        while self.count != 0 {
            self.pop();
        }
    }
}

impl Process {
    pub(super) fn call_module(
        &mut self,
        targets: super::pe::ThreadCallbacks,
        exit: Option<u32>,
    ) -> bool {
        let Some(pending) = Callbacks::module(&self.mem, &targets, exit) else {
            return false;
        };
        self.resources.running().callbacks.push(self.frame, pending) && self.resume_callbacks(0)
    }

    pub(super) fn exit_process(&mut self, code: u32) {
        let module = core::mem::take(&mut self.thread_callbacks);
        self.resources.running().callbacks.clear();
        if module.entries().is_empty() {
            self.state = self.exited(code);
        } else if !self.call_module(module, Some(code)) {
            self.fail(13);
        }
    }

    fn exited(&self, code: u32) -> State {
        log!(
            "APP exit={} code={} calls={} ticks={} output={}",
            self.name,
            code,
            self.calls,
            self.ticks,
            self.output().len()
        );
        State::Exited(code)
    }

    pub(super) fn resume_callbacks(&mut self, result: u64) -> bool {
        let callbacks = &mut self.resources.running().callbacks;
        let Some(current) = callbacks.last() else {
            self.fail(13);
            return false;
        };
        let next = current
            .pending
            .resume(&mut self.mem, self.abi, current.frame.rsp, result);
        self.frame = current.frame;
        match next {
            None => {
                self.fail(13);
                false
            }
            Some(Next::AttachFailed) => {
                callbacks.clear();
                self.state = self.exited(0xc0000142);
                false
            }
            Some(Next::Exit(code)) => {
                callbacks.pop();
                self.exit_process(code);
                false
            }
            Some(Next::Enter {
                instruction,
                stack,
                args,
            }) => {
                if self.abi == super::Abi::X64 {
                    [self.frame.rcx, self.frame.rdx, self.frame.r8, self.frame.r9] = args;
                }
                self.frame.rip = instruction;
                self.frame.rsp = stack;
                true
            }
            Some(Next::Return(value)) => {
                callbacks.pop();
                self.frame.rax = value;
                true
            }
        }
    }
}
