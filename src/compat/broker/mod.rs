mod audio;
pub mod callbacks;
pub mod floating;
mod format;
mod platform;
mod resources;
mod runtime;
mod thread;
pub mod window;
pub use audio::Sound;
mod calendar;
mod console;
mod files;
mod heap;
mod legacy_io;
mod numbers;
mod scan;
mod strings;
mod transfer;

use super::{
    api::Api,
    memory::{Space, COMMAND},
};
use crate::fixed::Text;
pub use console::{ReadRequest, Transcript};
use console::{STDERR, STDIN, STDOUT};
use strings::terminated;

const PROCESS_HEAP: u64 = 0x40;
const INVALID: u64 = u64::MAX;
const MAX_TRANSFER: usize = 16384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum WinError {
    Missing = 2,
    TooMany = 4,
    Denied = 5,
    Handle = 6,
    NoMemory = 8,
    Busy = 32,
    Exists = 80,
    Parameter = 87,
    Full = 112,
    BadPointer = 998,
    Resource = 1814,
    NoModule = 126,
    NoMethod = 127,
}
type Result<T> = core::result::Result<T, WinError>;

#[derive(Clone, Copy, Debug, Default)]
pub struct Arguments {
    pub registers: [u64; 4],
    pub sp: u64,
    pub abi: super::abi::Abi,
}

impl Arguments {
    pub fn decode(
        abi: super::abi::Abi,
        api: Api,
        mem: &Space<'_>,
        sp: u64,
        mut registers: [u64; 4],
    ) -> Option<Self> {
        if abi == super::abi::Abi::X86 {
            registers.fill(0);
            for (i, reg) in registers.iter_mut().enumerate().take(api.slots()) {
                *reg = mem.read_u32(sp.checked_add((i as u64 + 1) * 4)?)? as u64;
            }
        }
        Some(Self { registers, sp, abi })
    }

    fn argument(&self, mem: &Space<'_>, index: usize) -> Result<u64> {
        if let Some(value) = self.registers.get(index) {
            return Ok(*value);
        }
        if index >= 12 {
            return Err(WinError::Parameter);
        }
        let offset = ((index + 1) * self.abi.width()) as u64;
        self.sp
            .checked_add(offset)
            .and_then(|p| self.abi.pointer(mem, p))
            .ok_or(WinError::BadPointer)
    }

    fn fifth(&self, mem: &Space<'_>) -> Result<u64> {
        let offset = if self.abi == super::abi::Abi::X64 {
            40
        } else {
            20
        };
        self.sp
            .checked_add(offset)
            .and_then(|p| self.abi.pointer(mem, p))
            .ok_or(WinError::BadPointer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dialog {
    pub title: Text<80>,
    pub message: Text<384>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Return(u64),
    Exit(u32),
    Sleep(u32),
    Input(ReadRequest),
    Dialog,
    Audio(Sound),
    Callbacks,
    WaitMessage,
    Control(floating::Request),
    Unsupported,
}

#[derive(Default)]
pub struct Broker {
    pub output: Transcript,
    pub dialog: Option<Dialog>,
    pub window: window::Window,
    files: files::Files,
    descriptors: legacy_io::Descriptors,
    heap: heap::Heap,
    thread: thread::ThreadValues,
    last_error: u32,
    runtime: runtime::Runtime,
    callbacks: callbacks::Callbacks,
}

fn store_count(mem: &mut Space<'_>, dest: u64, value: usize) -> Result<()> {
    if dest != 0 {
        mem.write(dest, &(value as u32).to_le_bytes())
            .ok_or(WinError::BadPointer)?;
    }
    Ok(())
}

impl Broker {
    pub fn time_origin(&mut self, utc: Option<u64>, milliseconds: u64) {
        self.runtime.time_origin = utc.map(|seconds| (seconds, milliseconds));
    }

    pub fn take_callbacks(&mut self) -> callbacks::Callbacks {
        core::mem::take(&mut self.callbacks)
    }

    pub fn finish_input(&mut self, mem: &mut Space<'_>, read: ReadRequest, line: &str) -> u64 {
        match read.complete(mem, line) {
            Ok(value) => {
                self.output.append(line);
                self.output.append("\n");
                value
            }
            Err(code) => {
                self.last_error = code as u32;
                0
            }
        }
    }

    pub fn dispatch(
        &mut self,
        mem: &mut Space<'_>,
        api: Api,
        args: Arguments,
        time_ms: u64,
        pid: u32,
    ) -> Effect {
        match self.invoke(mem, api, args, time_ms, pid) {
            Ok(effect) => effect,
            Err(error) => {
                self.last_error = error as u32;
                Effect::Return(match api {
                    Api::CreateFileA | Api::CreateFileW | Api::GetStdHandle | Api::Time64 => {
                        INVALID
                    }
                    Api::GetMessageA
                    | Api::GetMessageW
                    | Api::GetFileSize
                    | Api::Vfprintf
                    | Api::Sscanf
                    | Api::Puts
                    | Api::Putchar
                    | Api::Time32
                    | Api::RegisterOnexit
                    | Api::AtExit => u32::MAX as u64,
                    Api::InitTermE
                    | Api::InitializeOnexit
                    | Api::ExecuteOnexit
                    | Api::ControlFp => 1,
                    _ => 0,
                })
            }
        }
    }

    fn invoke(
        &mut self,
        mem: &mut Space<'_>,
        api: Api,
        args: Arguments,
        time_ms: u64,
        pid: u32,
    ) -> Result<Effect> {
        use Api::*;
        let [a, b, c, d] = args.registers;
        let result = match api {
            ExitProcess => return Ok(Effect::Exit(a as u32)),
            Sleep => return Ok(Effect::Sleep(a as u32)),
            GetStdHandle => match a as i32 {
                -10 => STDIN,
                -11 => STDOUT,
                -12 => STDERR,
                _ => return Err(WinError::Parameter),
            },
            GetConsoleMode => {
                let mode: u32 = match a {
                    STDIN => 7,
                    STDOUT | STDERR => 3,
                    _ => return Err(WinError::Handle),
                };
                mem.write(b, &mode.to_le_bytes())
                    .ok_or(WinError::BadPointer)?;
                1
            }
            ReadFile | ReadConsoleA | ReadConsoleW | WriteFile | WriteConsoleA | WriteConsoleW => {
                return self.transfer(mem, api, args);
            }
            GetLastError => self.last_error as u64,
            SetLastError => {
                self.last_error = a as u32;
                0
            }
            GetCommandLineA => mem.at(COMMAND),
            GetCommandLineW => mem.at(COMMAND + 1024),
            GetTickCount => time_ms as u32 as u64,
            GetTickCount64 => time_ms,
            QueryPerformanceCounter | QueryPerformanceFrequency => {
                let value = if api == QueryPerformanceFrequency {
                    1000
                } else {
                    time_ms
                };
                mem.write(a, &value.to_le_bytes())
                    .ok_or(WinError::BadPointer)?;
                1
            }
            GetCurrentProcessId | GetCurrentThreadId => pid as u64,
            TlsAlloc => self.thread.allocate(),
            TlsGetValue => {
                let value = self.thread.get(a)?;
                self.last_error = 0;
                value
            }
            TlsSetValue => self.thread.set(a, b)?,
            TlsFree => self.thread.free(a)?,
            GetModuleHandleA | GetModuleHandleW => return platform::call(mem, api, args, pid),
            _ if (DeleteCriticalSection as u16..=UnhandledExceptionFilter as u16)
                .contains(&(api as u16)) =>
            {
                return platform::call(mem, api, args, pid)
            }
            FindResourceA | FindResourceW | LoadResource | LockResource | SizeofResource
            | FreeResource | LoadStringA | LoadStringW | LoadIconA | LoadIconW | LoadCursorA
            | LoadCursorW => resources::invoke(mem, api, args)?,
            GetProcessHeap => PROCESS_HEAP,
            HeapAlloc | HeapFree => {
                if a != PROCESS_HEAP {
                    return Err(WinError::Handle);
                }
                if api == HeapFree {
                    self.heap.free(mem, c)?
                } else {
                    self.heap.allocate(mem, c, b & 8 != 0)?
                }
            }
            CreateFileA | CreateFileW => {
                let path = terminated::<80>(mem, a, api == CreateFileW)?;
                self.files
                    .open(path.as_str(), b as u32, args.fifth(mem)? as u32)?
            }
            CloseHandle => self.files.close(a)?,
            FlushFileBuffers => {
                self.files.size(a)?;
                1
            }
            GetFileSize => {
                let len = self.files.size(a)?;
                store_count(mem, b, 0)?;
                len
            }
            Beep => return Ok(Effect::Audio(Sound::Tone(a as u32, b as u32))),
            MessageBeep => return Ok(Effect::Audio(Sound::Chime)),
            PlaySoundA | PlaySoundW => {
                if b != 0 || c as u32 & !3 != 4 {
                    return Err(WinError::Parameter);
                }
                return Ok(Effect::Audio(Sound::Wave(a, c & 1 != 0)));
            }
            MessageBoxA | MessageBoxW => {
                if d & 15 != 0 {
                    return Err(WinError::Parameter);
                }
                let wide = api == MessageBoxW;
                let title = if c == 0 {
                    Text::from_str_lossy("Message")
                } else {
                    terminated(mem, c, wide)?
                };
                let message = if b == 0 {
                    Text::new()
                } else {
                    terminated(mem, b, wide)?
                };
                self.dialog = Some(Dialog { title, message });
                return Ok(Effect::Dialog);
            }
            _ if (Api::RegisterClassA as u16..=Api::TextOutA as u16).contains(&(api as u16)) => {
                return self
                    .window
                    .call(mem, api, args, time_ms, &mut self.callbacks);
            }
            Stricmp | Strnicmp | Strlwr | Strcat | Strncat | Strcpy | Strncpy | Strchr
            | Strrchr | Islower | Isupper | Isspace => strings::c_call(mem, api, args)?,
            Sscanf => scan::call(mem, args)?,
            Strtol | Strtoul | Atoi => numbers::convert(mem, api, args)?,
            Localtime | Localtime64 | Time32 | Time64 => {
                calendar::call(mem, api, args, self.runtime.time_origin, time_ms)?
            }
            GetCwd | OpenFd | CloseFd | ReadFd | WriteFd | Dup | Lseek | Unlink | Fdopen
            | CPrintf | CFprintf | CSprintf | Snprintf | CVfprintf | Vsnprintf | Fopen | Fclose
            | Fseek | Ftell | Fwrite | Fread | Fputc | Fputs | Fgets | Fflush | Remove => {
                self.legacy_io(mem, api, args)
            }
            _ => return self.runtime_call(mem, api, args, time_ms),
        };
        Ok(Effect::Return(result))
    }
}
