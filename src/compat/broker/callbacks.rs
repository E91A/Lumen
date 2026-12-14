use super::{Result, WinError};
use crate::compat::{
    abi::Abi,
    memory::{Space, CALLBACK_RETURN, STACK},
};

const LIMIT: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Finish {
    #[default]
    Return,
    CheckResult,
    Exit(u32),
    Window,
    Fixed(u64),
    Create(u64),
}

#[derive(Default)]
pub struct Callbacks {
    queue: Queue,
    position: usize,
    finish: Finish,
    args: [u64; 4],
    owners: [u64; 32],
    require_true: u32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Exits {
    callbacks: Queue,
    table: u64,
    per_table: Queue,
}

#[derive(Clone, Copy)]
struct Queue {
    entries: [u64; LIMIT],
    length: usize,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            entries: [0; LIMIT],
            length: 0,
        }
    }
}

impl Queue {
    fn push(&mut self, mem: &Space<'_>, address: u64) -> Result<()> {
        if !mem.user_code(address) {
            return Err(WinError::BadPointer);
        }
        *self
            .entries
            .get_mut(self.length)
            .ok_or(WinError::NoMemory)? = address;
        self.length += 1;
        Ok(())
    }
}

impl Exits {
    pub fn init(&mut self, mem: &mut Space<'_>, abi: Abi, table: u64) -> Result<()> {
        if self.table != 0 && self.table != table {
            return Err(WinError::Busy);
        }
        mem.zero(table, 3 * abi.width())
            .ok_or(WinError::BadPointer)?;
        self.table = table;
        Ok(())
    }

    pub fn add(&mut self, mem: &Space<'_>, table: u64, target: u64) -> Result<()> {
        if table == 0 {
            self.callbacks.push(mem, target)
        } else if table == self.table {
            self.per_table.push(mem, target)
        } else {
            Err(WinError::Parameter)
        }
    }

    pub fn drain(&mut self, table: u64, code: Option<u32>) -> Result<Callbacks> {
        let mut queue = if table == 0 {
            core::mem::take(&mut self.callbacks)
        } else if table == self.table {
            self.table = 0;
            core::mem::take(&mut self.per_table)
        } else {
            return Err(WinError::Parameter);
        };
        queue.entries[..queue.length].reverse();
        Ok(Callbacks {
            queue,
            position: 0,
            finish: code.map(Finish::Exit).unwrap_or_default(),
            ..Default::default()
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Enter {
        instruction: u64,
        stack: u64,
        args: [u64; 4],
    },
    Return(u64),
    Exit(u32),
    AttachFailed,
}

impl Callbacks {
    pub fn module(
        mem: &Space<'_>,
        targets: &crate::compat::pe::ThreadCallbacks,
        exit: Option<u32>,
    ) -> Option<Self> {
        let (reason, reserved, finish) = match exit {
            None => (1, 0, Finish::Return),
            Some(code) => (0, 1, Finish::Exit(code)),
        };
        let mut calls = Self {
            finish,
            args: [0, reason, reserved, 0],
            ..Default::default()
        };
        targets.sequence(exit.is_some(), |base, address, main| {
            let index = calls.queue.length;
            calls.owners[index] = base;
            if main && exit.is_none() {
                calls.require_true |= 1 << index;
            }
            calls.queue.push(mem, address).ok()
        })?;
        Some(calls)
    }

    pub(super) fn window(
        mem: &Space<'_>,
        target: u64,
        args: [u64; 4],
        fixed: Option<u64>,
    ) -> Result<Self> {
        let mut queue = Queue::default();
        queue.push(mem, target)?;
        Ok(Self {
            queue,
            position: 0,
            finish: fixed.map(Finish::Fixed).unwrap_or(Finish::Window),
            args,
            ..Default::default()
        })
    }

    pub(super) fn create(mem: &Space<'_>, target: u64, handle: u64, data: u64) -> Result<Self> {
        let mut calls = Self::window(mem, target, [handle, 0x81, 0, data], None)?;
        calls.queue.push(mem, target)?;
        calls.finish = Finish::Create(handle);
        Ok(calls)
    }

    pub(super) fn initializers(
        mem: &Space<'_>,
        abi: Abi,
        first: u64,
        end: u64,
        check: bool,
    ) -> Result<Self> {
        let width = abi.width() as u64;
        let bytes = end.checked_sub(first).ok_or(WinError::Parameter)?;
        if !first.is_multiple_of(width)
            || !bytes.is_multiple_of(width)
            || bytes / width > LIMIT as u64
        {
            return Err(WinError::Parameter);
        }
        let mut queue = Queue::default();
        for n in 0..bytes / width {
            let address = abi
                .pointer(mem, first + n * width)
                .ok_or(WinError::BadPointer)?;
            if address != 0 {
                queue.push(mem, address)?;
            }
        }
        Ok(Self {
            queue,
            position: 0,
            finish: if check {
                Finish::CheckResult
            } else {
                Finish::Return
            },
            ..Default::default()
        })
    }

    pub fn resume(&mut self, mem: &mut Space<'_>, abi: Abi, sp: u64, result: u64) -> Option<Next> {
        if self.require_true != 0
            && self.position > 0
            && self.require_true & (1 << (self.position - 1)) != 0
            && result as u32 == 0
        {
            return Some(Next::AttachFailed);
        }
        if self.finish == Finish::CheckResult && self.position > 0 && result as u32 != 0 {
            return Some(Next::Return(u64::from(result as u32)));
        }
        if let Finish::Create(handle) = self.finish {
            if self.position == 1 {
                if result == 0 {
                    return Some(Next::Return(0));
                }
                self.args[1] = 1;
            } else if self.position == 2 {
                return Some(Next::Return(if result as u32 == u32::MAX {
                    0
                } else {
                    handle
                }));
            }
        }
        if self.position == self.queue.length {
            return Some(match self.finish {
                Finish::Exit(code) => Next::Exit(code),
                Finish::Window => Next::Return(result),
                Finish::Fixed(n) => Next::Return(n),
                _ => Next::Return(0),
            });
        }
        if let Some(&base) = self.owners.get(self.position).filter(|m| **m != 0) {
            self.args[0] = base;
        }
        let instruction = self.queue.entries[self.position];
        let stack = (sp.checked_sub(64)? & !15).checked_sub(abi.width() as u64)?;
        if !mem.user_code(instruction)
            || stack < mem.at(STACK)
            || !mem.writable(stack, 64 + abi.width())
        {
            return None;
        }
        let ret = mem.at(CALLBACK_RETURN);
        mem.write(stack, &ret.to_le_bytes()[..abi.width()])?;
        if abi == Abi::X86 {
            for (i, value) in self.args.iter().enumerate() {
                mem.write(stack + 4 * (i as u64 + 1), &(*value as u32).to_le_bytes())?;
            }
        }
        self.position += 1;
        Some(Next::Enter {
            instruction,
            stack,
            args: self.args,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{Access, PAGE, SIZE};
    use std::vec;

    #[test]
    fn constructor_table_checks_targets_and_stops_on_error() {
        let mut buffer = vec![0; SIZE];
        let mut mem = Space::new(&mut buffer);
        mem.reset(0x140000000);
        assert!(mem.map(0, PAGE, Access::Read));
        assert!(mem.map(PAGE, PAGE, Access::Code));
        assert!(mem.map(STACK, SIZE - STACK, Access::Data));
        let base = mem.base();
        let pointer = mem.at(PAGE);
        let sp = mem.at(SIZE - 40);
        mem.initialize(8, &pointer.to_le_bytes()).unwrap();
        mem.initialize(16, &pointer.to_le_bytes()).unwrap();
        let mut calls = Callbacks::initializers(&mem, Abi::X64, base, base + 24, true).unwrap();
        let Some(Next::Enter {
            instruction, stack, ..
        }) = calls.resume(&mut mem, Abi::X64, sp, 0)
        else {
            panic!()
        };
        assert_eq!(instruction, pointer);
        assert_eq!(stack % 16, 8);
        assert_eq!(mem.read_u64(stack), Some(mem.at(CALLBACK_RETURN)));
        assert_eq!(
            calls.resume(&mut mem, Abi::X64, sp, 8),
            Some(Next::Return(8))
        );
        mem.initialize(0, &sp.to_le_bytes()).unwrap();
        assert!(Callbacks::initializers(&mem, Abi::X64, base, base + 24, true).is_err());
        assert!(Callbacks::initializers(&mem, Abi::X64, base, base + 0x1000, true).is_err());
        assert!(Callbacks::initializers(&mem, Abi::X64, base + 8, base, false).is_err());
    }
}
