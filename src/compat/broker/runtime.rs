use super::{
    callbacks::{Callbacks, Exits},
    Arguments, Broker, Effect, Result, WinError, MAX_TRANSFER,
};
use crate::compat::{
    abi::Abi,
    api::Api,
    memory::{Space, COMMAND, RUNTIME},
};

#[derive(Default)]
pub(super) struct Runtime {
    pub time_origin: Option<(u64, u64)>,
    filter: u64,
    app_type: u32,
    mode: u32,
    heap_mode: u32,
    math_handler: u64,
    locale: u32,
    exits: Exits,
    signals: [u64; 32],
}

fn span(n: u64) -> Result<usize> {
    if n > MAX_TRANSFER as u64 * 64 {
        return Err(WinError::Parameter);
    }
    Ok(n as usize)
}

fn comparison(left: &[u8], right: &[u8]) -> u64 {
    match left.cmp(right) {
        core::cmp::Ordering::Less => u64::from(u32::MAX),
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

impl Broker {
    pub(super) fn runtime_call(
        &mut self,
        mem: &mut Space<'_>,
        api: Api,
        args: Arguments,
        ms: u64,
    ) -> Result<Effect> {
        use Api::*;
        let [a, b, c, _] = args.registers;
        let width = args.abi.width();
        let value = match api {
            GetStartupInfoA | GetStartupInfoW => {
                let len = if args.abi == Abi::X64 { 104 } else { 68 };
                mem.zero(a, len).ok_or(WinError::BadPointer)?;
                mem.write(a, &(len as u32).to_le_bytes())
                    .ok_or(WinError::BadPointer)?;
                0
            }
            GetSystemTimeAsFileTime => {
                let Some((epoch, start)) = self.runtime.time_origin else {
                    return Err(WinError::Parameter);
                };
                let ticks = (epoch + 11_644_473_600)
                    .saturating_mul(10_000_000)
                    .saturating_add(ms.saturating_sub(start).saturating_mul(10_000));
                mem.write(a, &ticks.to_le_bytes())
                    .ok_or(WinError::BadPointer)?;
                0
            }
            InitializeSListHead => {
                if !a.is_multiple_of((2 * width) as u64) {
                    return Err(WinError::Parameter);
                }
                mem.zero(a, 2 * width).ok_or(WinError::BadPointer)?;
                0
            }
            SetUnhandledExceptionFilter => {
                if a != 0 && !mem.user_code(a) {
                    return Err(WinError::BadPointer);
                }
                core::mem::replace(&mut self.runtime.filter, a)
            }

            IsProcessorFeaturePresent => u64::from(matches!(a, 2 | 3 | 6 | 8 | 10 | 12)),
            SpecificHandler | ExceptHandler => return Ok(Effect::Unsupported),
            SehFilter => 0,
            CurrentException => mem.at(RUNTIME + 32),
            ExceptionContext => mem.at(RUNTIME + 40),
            Memcpy | Memmove => {
                if c != 0 {
                    mem.copy(a, b, span(c)?).ok_or(WinError::BadPointer)?;
                }
                a
            }
            Memset => {
                if c != 0 {
                    mem.fill(a, span(c)?, b as u8).ok_or(WinError::BadPointer)?;
                }
                a
            }
            Memcmp => {
                if c == 0 {
                    return Ok(Effect::Return(0));
                }
                let n = span(c)?;
                comparison(
                    mem.read(a, n).ok_or(WinError::BadPointer)?,
                    mem.read(b, n).ok_or(WinError::BadPointer)?,
                )
            }
            Strlen => mem
                .c_str(a, MAX_TRANSFER * 64)
                .ok_or(WinError::BadPointer)?
                .len() as u64,
            Strcmp | Strncmp => {
                let limit = if api == Strncmp {
                    span(c)?
                } else {
                    MAX_TRANSFER * 64
                };
                if limit == 0 {
                    return Ok(Effect::Return(0));
                }
                let read = |address| {
                    mem.c_str(address, limit)
                        .or_else(|| {
                            if api == Strncmp {
                                mem.read(address, limit)
                            } else {
                                None
                            }
                        })
                        .ok_or(WinError::BadPointer)
                };
                comparison(read(a)?, read(b)?)
            }
            Calloc => {
                let bytes = a.checked_mul(b).ok_or(WinError::NoMemory)?;
                self.heap.allocate(mem, bytes, true)?
            }
            Realloc => self.heap.reallocate(mem, a, b)?,
            Malloc => self.heap.allocate(mem, a, false)?,
            Free => {
                if a != 0 {
                    self.heap.free(mem, a)?;
                }
                0
            }
            NewMode => {
                if a > 1 {
                    return Ok(Effect::Return(u64::from(u32::MAX)));
                }
                u64::from(core::mem::replace(&mut self.runtime.heap_mode, a as u32))
            }
            MainArgs => {
                let argc = mem.read_u32(mem.at(RUNTIME)).ok_or(WinError::BadPointer)?;
                if !mem.writable(a, 4) || !mem.writable(b, width) || !mem.writable(c, width) {
                    return Err(WinError::BadPointer);
                }
                mem.write(a, &argc.to_le_bytes())
                    .ok_or(WinError::BadPointer)?;
                mem.write(b, &mem.at(RUNTIME + 512).to_le_bytes()[..width])
                    .ok_or(WinError::BadPointer)?;
                mem.write(c, &mem.at(RUNTIME + 256).to_le_bytes()[..width])
                    .ok_or(WinError::BadPointer)?;
                0
            }
            LconvInit => {
                crate::compat::legacy::locale(mem, args.abi).ok_or(WinError::BadPointer)?;
                0
            }
            LocaleConv => mem.at(crate::compat::legacy::LCONV),
            LegacyIob => mem.at(crate::compat::legacy::IOB),
            Errno => mem.at(crate::compat::legacy::ERROR_NUMBER),
            Strerror => mem.at(crate::compat::legacy::ERROR_TEXT),
            Getenv => 0,
            AmsgExit => return Ok(Effect::Exit(255)),
            OnExit | DllOnExit => {
                self.runtime.exits.add(mem, 0, a)?;
                a
            }
            Lock | Unlock => 0,
            Signal => {
                if b > 1 && !mem.user_code(b) {
                    return Err(WinError::Parameter);
                }
                let handler = self
                    .runtime
                    .signals
                    .get_mut(a as u32 as usize)
                    .ok_or(WinError::Parameter)?;
                core::mem::replace(handler, b)
            }
            SpawnVp | CWait => {
                mem.write(
                    mem.at(crate::compat::legacy::ERROR_NUMBER),
                    &13u32.to_le_bytes(),
                )
                .ok_or(WinError::BadPointer)?;
                u64::MAX
            }
            Argc => mem.at(RUNTIME),
            Argv => mem.at(RUNTIME + 8),
            Environment | WideEnvironment => mem.at(RUNTIME + 256),
            Commode => mem.at(RUNTIME + 24),
            ConfigureArgv | ConfigureWideArgv => {
                if a as u32 <= 1 {
                    0
                } else {
                    22
                }
            }
            InitializeEnv | InitializeWideEnv => 0,
            WinMainArgs | WideWinMainArgs => {
                let cmd = mem
                    .c_str(mem.at(COMMAND), 1024)
                    .ok_or(WinError::Parameter)?;
                let mut quoted = false;
                let mut cursor = 0;
                for &ch in cmd {
                    if ch == b'"' {
                        quoted = !quoted;
                    }
                    if ch <= 32 && !quoted {
                        break;
                    }
                    cursor += 1;
                }
                while cmd.get(cursor).is_some_and(|b| *b <= 32) {
                    cursor += 1;
                }
                if api == WideWinMainArgs {
                    let bytes =
                        core::str::from_utf8(&cmd[..cursor]).map_err(|_| WinError::Parameter)?;
                    mem.at(COMMAND + 1024 + bytes.encode_utf16().count() * 2)
                } else {
                    mem.at(COMMAND + cursor)
                }
            }
            LegacyAppType | SetAppType => {
                self.runtime.app_type = a as u32;
                0
            }
            FileMode => {
                if !matches!(a as u32, 0x4000 | 0x8000 | 0x10000 | 0x20000 | 0x40000) {
                    return Ok(Effect::Return(22));
                }
                self.runtime.mode = a as u32;
                0
            }
            ThreadLocale => {
                let prior = self.runtime.locale;
                if matches!(a as u32, 1 | 2) {
                    self.runtime.locale = a as u32;
                }
                u64::from(if prior == 0 { 2 } else { prior })
            }
            SetMathError => {
                self.runtime.math_handler = a;
                0
            }
            ControlFp => {
                if a != 0 && !mem.writable(a, 4) {
                    return Err(WinError::BadPointer);
                }
                return Ok(Effect::Control(super::floating::Request::new(
                    args.abi, a, b as u32, c as u32,
                )));
            }
            Iob if a < 3 => mem.at(RUNTIME + 64 + (a as usize) * 64),
            Iob => return Err(WinError::Handle),
            Vfprintf => self.vfprintf(mem, args)?,
            Puts => {
                let s = mem.c_str(a, MAX_TRANSFER).ok_or(WinError::BadPointer)?;
                let text = core::str::from_utf8(s).map_err(|_| WinError::Parameter)?;
                self.output.append(text);
                self.output.append("\n");
                0
            }
            Putchar => {
                if !matches!(a, 0..=127) {
                    return Err(WinError::Parameter);
                }
                let bytes = [a as u8];
                self.output
                    .append(core::str::from_utf8(&bytes).map_err(|_| WinError::Parameter)?);
                a
            }
            InitTerm | InitTermE => {
                self.callbacks = Callbacks::initializers(mem, args.abi, a, b, api == InitTermE)?;
                return Ok(Effect::Callbacks);
            }
            InitializeOnexit => {
                self.runtime.exits.init(mem, args.abi, a)?;
                0
            }
            RegisterOnexit => {
                if a == 0 {
                    return Err(WinError::Parameter);
                }
                self.runtime.exits.add(mem, a, b)?;
                0
            }
            AtExit => {
                self.runtime.exits.add(mem, 0, a)?;
                0
            }
            RegisterTlsExit if a == 0 => 0,
            RegisterTlsExit => return Ok(Effect::Unsupported),
            ExecuteOnexit | CExit | Exit => {
                let table = if api == ExecuteOnexit { a } else { 0 };
                self.callbacks = self
                    .runtime
                    .exits
                    .drain(table, (api == Exit).then_some(a as u32))?;
                return Ok(Effect::Callbacks);
            }
            ImmediateExit => return Ok(Effect::Exit(a as u32)),
            ImmediateCExit => 0,
            Terminate | Abort => return Ok(Effect::Exit(3)),
            _ => return Ok(Effect::Unsupported),
        };
        Ok(Effect::Return(if args.abi == Abi::X86 {
            u64::from(value as u32)
        } else {
            value
        }))
    }
}
