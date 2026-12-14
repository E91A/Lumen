use super::{format, strings::terminated, Arguments, Broker, Result, WinError, MAX_TRANSFER};
use crate::compat::{
    abi::Abi,
    api::Api,
    legacy,
    memory::{Space, RUNTIME},
};

const READ: u32 = 0x8000_0000;
const WRITE: u32 = 0x4000_0000;
const CAPACITY: usize = 12;
const FAILED: u64 = u32::MAX as u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Input,
    Output,
    File { handle: u64, append: bool },
}

impl Target {
    fn file(self) -> Result<u64> {
        if let Self::File { handle, .. } = self {
            Ok(handle)
        } else {
            Err(WinError::Handle)
        }
    }
}

pub(super) struct Descriptors([Option<Target>; CAPACITY]);

impl Default for Descriptors {
    fn default() -> Self {
        let mut entries = [None; CAPACITY];
        entries[0] = Some(Target::Input);
        entries[1] = Some(Target::Output);
        entries[2] = Some(Target::Output);
        Self(entries)
    }
}

impl Descriptors {
    fn get(&self, fd: u64) -> Result<Target> {
        self.0
            .get(fd as u32 as usize)
            .copied()
            .flatten()
            .ok_or(WinError::Handle)
    }

    fn next(&self) -> Result<usize> {
        self.0
            .iter()
            .position(|v| v.is_none())
            .ok_or(WinError::TooMany)
    }

    fn stream(&self, mem: &Space<'_>, abi: Abi, at: u64) -> Result<u64> {
        let width = legacy::file_size(abi) as u64;
        let fd = match at.checked_sub(mem.at(legacy::IOB)) {
            Some(n) if n.is_multiple_of(width) && n / width < CAPACITY as u64 => n / width,
            _ => match at.checked_sub(mem.at(RUNTIME + 64)) {
                Some(n) if n.is_multiple_of(64) && n <= 128 => n / 64,
                _ => return Err(WinError::Handle),
            },
        };
        self.get(fd)?;
        Ok(fd)
    }
}

fn extent(size: u64, count: u64) -> Result<usize> {
    size.checked_mul(count)
        .filter(|n| *n <= MAX_TRANSFER as u64)
        .map(|n| n as usize)
        .ok_or(WinError::Parameter)
}

fn mode_flags(mode: &str) -> Result<u32> {
    let mut chars = mode.chars();
    let mut value = match chars.next() {
        Some('r') => 0,
        Some('w') => 0x301,
        Some('a') => 0x109,
        _ => return Err(WinError::Parameter),
    };
    for ch in chars {
        match ch {
            '+' => value = value & !3 | 2,
            'b' | 't' => (),
            'x' if value & 0x200 != 0 => value |= 0x400,
            _ => return Err(WinError::Parameter),
        }
    }
    Ok(value)
}

impl Broker {
    fn open_fd(&mut self, mem: &Space<'_>, name: u64, flags: u32) -> Result<u64> {
        let name = terminated::<80>(mem, name, false)?;
        if flags & !0xc78b != 0 {
            return Err(WinError::Parameter);
        }
        let rights = match flags & 3 {
            0 => READ,
            1 => WRITE,
            2 => READ | WRITE,
            _ => return Err(WinError::Parameter),
        };
        let disposition = match (flags & 0x100 != 0, flags & 0x200 != 0, flags & 0x400 != 0) {
            (true, _, true) => 1,
            (true, true, false) => 2,
            (false, false, false) => 3,
            (true, false, false) => 4,
            (false, true, false) => 5,
            _ => return Err(WinError::Parameter),
        };
        let fd = self.descriptors.next()?;
        let handle = self.files.open(name.as_str(), rights, disposition)?;
        let append = flags & 8 != 0;
        if append {
            self.files.seek(handle, 0, 2)?;
        }
        self.descriptors.0[fd] = Some(Target::File { handle, append });
        Ok(fd as u64)
    }

    fn stream_ptr(&self, mem: &mut Space<'_>, abi: Abi, fd: u64, flags: u32) -> Result<u64> {
        self.descriptors.get(fd)?;
        let index = fd as u32 as usize;
        let width = legacy::file_size(abi);
        let at = mem.at(legacy::IOB + width * index);
        let mode = match flags & 3 {
            0 => 1u32,
            1 => 2,
            _ => 128,
        };
        let off = at + (3 * abi.width()) as u64;
        mem.zero(at, width).ok_or(WinError::BadPointer)?;
        mem.write(off, &mode.to_le_bytes())
            .ok_or(WinError::BadPointer)?;
        mem.write(off + 4, &(index as u32).to_le_bytes())
            .ok_or(WinError::BadPointer)?;
        Ok(at)
    }

    fn close_fd(&mut self, fd: u64) -> Result<()> {
        let target = self.descriptors.get(fd)?;
        self.descriptors.0[fd as u32 as usize] = None;
        if let Target::File { handle, .. } = target {
            if !self.descriptors.0.contains(&Some(target)) {
                self.files.close(handle)?;
            }
        }
        Ok(())
    }

    fn write_fd(&mut self, fd: u64, bytes: &[u8]) -> Result<u64> {
        match self.descriptors.get(fd)? {
            Target::Input => return Err(WinError::Denied),
            Target::Output => {
                let text = core::str::from_utf8(bytes).map_err(|_| WinError::Parameter)?;
                self.output.append(text);
            }
            Target::File { handle, append } => {
                if append {
                    self.files.seek(handle, 0, 2)?;
                }
                self.files.write(handle, bytes)?;
            }
        }
        Ok(bytes.len() as u64)
    }

    fn read_fd(&mut self, mem: &mut Space<'_>, fd: u64, addr: u64, count: usize) -> Result<u64> {
        if !mem.writable(addr, count) {
            return Err(WinError::BadPointer);
        }
        let handle = self.descriptors.get(fd)?.file()?;
        let bytes = self.files.read(handle, count)?;
        mem.write(addr, bytes).ok_or(WinError::BadPointer)?;
        Ok(bytes.len() as u64)
    }

    pub(super) fn legacy_io(&mut self, mem: &mut Space<'_>, api: Api, args: Arguments) -> u64 {
        match self.stream_call(mem, api, args) {
            Ok(n) => n,
            Err(error) => {
                self.last_error = error as u32;
                let errno = match error {
                    WinError::Missing => 2u32,
                    WinError::Denied | WinError::Busy => 13,
                    WinError::NoMemory => 12,
                    WinError::Handle => 9,
                    WinError::Exists => 17,
                    WinError::Full => 28,
                    WinError::TooMany => 24,
                    _ => 22,
                };
                let _ = mem.write(mem.at(legacy::ERROR_NUMBER), &errno.to_le_bytes());
                match api {
                    Api::Fopen
                    | Api::Fdopen
                    | Api::Fgets
                    | Api::Fread
                    | Api::Fwrite
                    | Api::GetCwd => 0,
                    _ => FAILED,
                }
            }
        }
    }

    fn stream_call(&mut self, mem: &mut Space<'_>, api: Api, args: Arguments) -> Result<u64> {
        use Api::*;
        let [a, b, c, d] = args.registers;
        let abi = args.abi;
        let width = abi.width();
        let value = match api {
            GetCwd => {
                let bytes = b"C:\\\0";
                let dst = if a == 0 {
                    let n = (b as i32).max(4) as u64;
                    self.heap.allocate(mem, n, false)?
                } else if (b as i32) >= 4 {
                    a
                } else {
                    return Err(WinError::Full);
                };
                mem.write(dst, bytes).ok_or(WinError::BadPointer)?;
                dst
            }
            Fopen | Fdopen => {
                let flags = mode_flags(terminated::<12>(mem, b, false)?.as_str())?;
                let fd = if api == Fopen {
                    self.open_fd(mem, a, flags)?
                } else {
                    a
                };
                self.stream_ptr(mem, abi, fd, flags)?
            }
            OpenFd => self.open_fd(mem, a, b as u32)?,
            Fclose | CloseFd => {
                let fd = if api == Fclose {
                    self.descriptors.stream(mem, abi, a)?
                } else {
                    a
                };
                self.close_fd(fd)?;
                0
            }
            Fflush => {
                if a != 0 {
                    self.descriptors.stream(mem, abi, a)?;
                }
                0
            }
            Dup => {
                let target = self.descriptors.get(a)?;
                let slot = self.descriptors.next()?;
                self.descriptors.0[slot] = Some(target);
                slot as u64
            }
            Lseek | Fseek | Ftell => {
                let fd = if api == Lseek {
                    a
                } else {
                    self.descriptors.stream(mem, abi, a)?
                };
                let token = self.descriptors.get(fd)?.file()?;
                if api == Ftell {
                    self.files.seek(token, 0, 1)?
                } else {
                    let next = self.files.seek(token, b as i32, c as u32)?;
                    if api == Lseek {
                        next
                    } else {
                        0
                    }
                }
            }
            Unlink | Remove => {
                let name = terminated::<80>(mem, a, false)?;
                self.files.remove(name.as_str())?;
                0
            }
            Fputc | Fputs => {
                let fd = self.descriptors.stream(mem, abi, b)?;
                if api == Fputc {
                    self.write_fd(fd, &[a as u8])?;
                    u64::from(a as u8)
                } else {
                    let bytes = mem.c_str(a, MAX_TRANSFER).ok_or(WinError::BadPointer)?;
                    self.write_fd(fd, bytes)?;
                    0
                }
            }
            ReadFd => self.read_fd(mem, a, b, extent(1, c as u32 as u64)?)?,
            WriteFd => {
                let n = extent(1, c as u32 as u64)?;
                self.write_fd(a, mem.read(b, n).ok_or(WinError::BadPointer)?)?
            }
            Fwrite | Fread => {
                let count = extent(b, c)?;
                if count == 0 {
                    return Ok(0);
                }
                let fd = self.descriptors.stream(mem, abi, d)?;
                if api == Fwrite {
                    self.write_fd(fd, mem.read(a, count).ok_or(WinError::BadPointer)?)? / b
                } else {
                    self.read_fd(mem, fd, a, count)? / b
                }
            }
            Fgets => {
                let n = extent(1, b as u32 as u64)?;
                if n == 0 || !mem.writable(a, n) {
                    return Err(WinError::BadPointer);
                }
                let fd = self.descriptors.stream(mem, abi, c)?;
                let handle = self.descriptors.get(fd)?.file()?;
                let mut len = 0;
                while len + 1 < n {
                    let Some(&next) = self.files.read(handle, 1)?.first() else {
                        if len == 0 {
                            return Ok(0);
                        }
                        break;
                    };
                    mem.write(a + len as u64, &[next])
                        .ok_or(WinError::BadPointer)?;
                    len += 1;
                    if next == b'\n' {
                        break;
                    }
                }
                mem.write(a + len as u64, &[0])
                    .ok_or(WinError::BadPointer)?;
                a
            }
            CFprintf | CPrintf | CVfprintf => {
                let fd = if api == CPrintf {
                    1
                } else {
                    self.descriptors.stream(mem, abi, a)?
                };
                let text = match api {
                    CPrintf => format::direct(mem, a, args, 1)?,
                    CFprintf => format::direct(mem, b, args, 2)?,
                    _ => format::render(mem, b, c, width)?,
                };
                self.write_fd(fd, text.as_str().as_bytes())?
            }
            CSprintf | Snprintf | Vsnprintf => {
                let text = match api {
                    CSprintf => format::direct(mem, b, args, 2)?,
                    Snprintf => format::direct(mem, c, args, 3)?,
                    _ => format::render(mem, c, d, width)?,
                };
                let limit = if api == CSprintf {
                    text.len() + 1
                } else {
                    b as usize
                };
                let len = limit.min(text.len());
                let terminate = text.len() < limit;
                if !mem.writable(a, len + usize::from(terminate)) {
                    return Err(WinError::BadPointer);
                }
                mem.write(a, &text.as_str().as_bytes()[..len])
                    .ok_or(WinError::BadPointer)?;
                if terminate {
                    mem.write(a + len as u64, &[0])
                        .ok_or(WinError::BadPointer)?;
                }
                if len < text.len() {
                    FAILED
                } else {
                    len as u64
                }
            }
            _ => return Err(WinError::Parameter),
        };
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{Access, LEGACY, PAGE, SIZE};
    use std::vec;

    #[test]
    fn stream_handles_are_private_and_not_derived_from_mutable_file_fields() {
        let mut storage = vec![0; SIZE];
        let mut mem = Space::new(&mut storage);
        mem.reset(0x400000);
        assert!(mem.map(LEGACY, PAGE, Access::Data));
        let p = mem.at(LEGACY + 1536);
        mem.write(p, b"copy.txt\0w+b\0hello\nworld\0").unwrap();
        let mut broker = Broker::default();
        for abi in [Abi::X64, Abi::X86] {
            let mut call = |api, registers| {
                broker.legacy_io(
                    &mut mem,
                    api,
                    Arguments {
                        abi,
                        registers,
                        sp: 0,
                    },
                )
            };
            let ptr = call(Api::Fopen, [p, p + 9, 0, 0]);
            assert_ne!(ptr, 0);
            assert_eq!(call(Api::Fputs, [p + 13, ptr, 0, 0]), 0);
            assert_eq!(call(Api::Ftell, [ptr, 0, 0, 0]), 11);
            assert_eq!(call(Api::Fseek, [ptr, 0, 0, 0]), 0);
            assert_eq!(call(Api::Fgets, [p + 100, 16, ptr, 0]), p + 100);
            assert_eq!(call(Api::Fclose, [ptr + 1, 0, 0, 0]), FAILED);
            assert_eq!(call(Api::Fclose, [ptr, 0, 0, 0]), 0);
            assert_eq!(call(Api::Fclose, [ptr, 0, 0, 0]), FAILED);
            assert_eq!(call(Api::Remove, [p, 0, 0, 0]), 0);
            assert_eq!(mem.c_str(p + 100, 16), Some(b"hello\n".as_slice()));
        }
    }
}
