use super::{terminated, Api, Arguments, Effect, Result, Space, WinError};
use crate::{
    compat::{
        abi::Abi,
        memory::{Access, PAGE, RUNTIME, SIZE},
        pe::link,
    },
    fixed::Text,
};

const MODULES: [&str; 7] = [
    "kernel32.dll",
    "user32.dll",
    "gdi32.dll",
    "msvcrt.dll",
    "vcruntime140.dll",
    "ucrtbase.dll",
    "winmm.dll",
];
const FIRST: u64 = 0x7100;

fn module_id(name: &str) -> Option<u64> {
    MODULES
        .iter()
        .position(|lib| {
            name.eq_ignore_ascii_case(lib)
                || name.eq_ignore_ascii_case(lib.trim_end_matches(".dll"))
        })
        .map(|id| FIRST + id as u64)
}

fn library(handle: u64) -> Result<&'static str> {
    handle
        .checked_sub(FIRST)
        .and_then(|i| MODULES.get(i as usize))
        .copied()
        .ok_or(WinError::Handle)
}

fn module_path(mem: &Space<'_>, abi: Abi, handle: u64) -> Result<Text<260>> {
    if let Some(module) = mem.modules.at(mem, handle) {
        return Ok(crate::text!(260, "C:\\{}", module.name));
    }
    if handle != 0 && handle != mem.base() {
        return Ok(crate::text!(260, "C:\\System\\{}", library(handle)?));
    }
    let pointer = abi
        .pointer(mem, mem.at(RUNTIME + 512))
        .ok_or(WinError::BadPointer)?;
    let name = terminated::<200>(mem, pointer, false)?;
    Ok(crate::text!(260, "C:\\{}", name.as_str()))
}

fn write_path(
    mem: &mut Space<'_>,
    text: &str,
    buffer: u64,
    cap: u32,
    wide: bool,
    directory: bool,
) -> Result<u64> {
    let mut raw = [0; 522];
    let (len, width) = if wide {
        let mut n = 0;
        for ch in text.encode_utf16() {
            raw[2 * n..2 * n + 2].copy_from_slice(&ch.to_le_bytes());
            n += 1;
        }
        (n, 2)
    } else {
        raw[..text.len()].copy_from_slice(text.as_bytes());
        (text.len(), 1)
    };
    if cap as usize <= len && directory {
        return Ok(len as u64 + 1);
    }
    if cap == 0 {
        return Err(WinError::Parameter);
    }
    let n = (len + 1).min(cap as usize);
    raw[(n - 1) * width..n * width].fill(0);
    mem.write(buffer, &raw[..n * width])
        .ok_or(WinError::BadPointer)?;
    Ok(len.min(cap as usize) as u64)
}

fn query(mem: &mut Space<'_>, abi: Abi, address: u64, dest: u64, capacity: u64) -> Result<u64> {
    let w = abi.width();
    let size = if abi == Abi::X64 { 48 } else { 28 };
    if capacity < size {
        return Err(WinError::Parameter);
    }
    let pos = address
        .checked_sub(mem.base())
        .filter(|&n| n < SIZE as u64)
        .ok_or(WinError::Parameter)? as usize;
    let start = pos / PAGE * PAGE;
    let access = mem.access(start);
    let mut end = start + PAGE;
    while end < SIZE && mem.access(end) == access {
        end += PAGE;
    }
    let protect = match access {
        Access::None => 0x01u32,
        Access::Read => 0x02,
        Access::Data => 0x04,
        Access::Code => 0x20,
    };
    let (status, kind) = if access == Access::None {
        (0x10000u32, 0u32)
    } else {
        (
            0x1000,
            if start < crate::compat::memory::IMAGE_LIMIT {
                0x1000000
            } else {
                0x20000
            },
        )
    };
    let mut info = [0u8; 48];
    info[..w].copy_from_slice(&mem.at(start).to_le_bytes()[..w]);
    if access != Access::None {
        info[w..2 * w].copy_from_slice(&mem.base().to_le_bytes()[..w]);
        info[2 * w..2 * w + 4].copy_from_slice(&protect.to_le_bytes());
    }
    info[3 * w..4 * w].copy_from_slice(&((end - start) as u64).to_le_bytes()[..w]);
    info[4 * w..4 * w + 4].copy_from_slice(&status.to_le_bytes());
    info[4 * w + 4..4 * w + 8].copy_from_slice(&protect.to_le_bytes());
    info[4 * w + 8..4 * w + 12].copy_from_slice(&kind.to_le_bytes());
    mem.write(dest, &info[..size as usize])
        .ok_or(WinError::BadPointer)?;
    Ok(size)
}

fn critical(mem: &mut Space<'_>, api: Api, abi: Abi, addr: u64, pid: u32) -> Result<()> {
    let w = abi.width();
    let size = if abi == Abi::X64 { 40 } else { 24 };
    if !mem.writable(addr, size) {
        return Err(WinError::BadPointer);
    }
    let write =
        |m: &mut Space<'_>, at, value: &[u8]| m.write(at, value).ok_or(WinError::BadPointer);
    let count = addr + w as u64 + 4;
    let depth = mem.read_u32(count).ok_or(WinError::BadPointer)?;
    let next = match api {
        Api::InitializeCriticalSection => {
            mem.zero(addr, size).ok_or(WinError::BadPointer)?;
            0
        }
        Api::DeleteCriticalSection => return mem.zero(addr, size).ok_or(WinError::BadPointer),
        Api::EnterCriticalSection => depth.checked_add(1).ok_or(WinError::Parameter)?,
        Api::LeaveCriticalSection => depth.checked_sub(1).ok_or(WinError::Parameter)?,
        _ => return Err(WinError::Parameter),
    };
    let owner = if next == 0 { 0 } else { u64::from(pid) };
    write(mem, count - 4, &next.wrapping_sub(1).to_le_bytes())?;
    write(mem, count, &next.to_le_bytes())?;
    write(mem, count + 4, &owner.to_le_bytes()[..w])
}

pub(super) fn call(mem: &mut Space<'_>, api: Api, args: Arguments, pid: u32) -> Result<Effect> {
    use Api::*;
    let [a, b, c, _] = args.registers;
    let value = match api {
        GetCurrentProcess => u64::MAX,
        GetCurrentThread => u64::MAX - 1,
        TerminateProcess if a == u64::MAX || (args.abi == Abi::X86 && a == u32::MAX as u64) => {
            return Ok(Effect::Exit(b as u32));
        }
        TerminateProcess | VirtualProtect => return Err(WinError::Denied),
        EnterCriticalSection
        | LeaveCriticalSection
        | InitializeCriticalSection
        | DeleteCriticalSection => {
            critical(mem, api, args.abi, a, pid)?;
            0
        }
        VirtualQuery => query(mem, args.abi, a, b, c)?,
        GetModuleHandleA | GetModuleHandleW if a == 0 => mem.base(),
        GetModuleHandleA | GetModuleHandleW | LoadLibraryA | LoadLibraryW => {
            let name = terminated::<260>(mem, a, matches!(api, GetModuleHandleW | LoadLibraryW))?;
            if let Some(id) = module_id(name.as_str()) {
                id
            } else if let Some((_, module)) = mem.modules.by_name(name.as_str().as_bytes()) {
                mem.at(module.start)
            } else if matches!(api, GetModuleHandleA | GetModuleHandleW)
                && module_path(mem, args.abi, 0)?
                    .as_str()
                    .rsplit('\\')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case(name.as_str()))
            {
                mem.base()
            } else {
                return Err(WinError::NoModule);
            }
        }
        FreeLibrary => {
            if mem.modules.at(mem, a).is_none() {
                library(a)?;
            }
            1
        }
        GetProcAddress => {
            if let Some(module) = mem.modules.at(mem, a) {
                use crate::compat::pe::Symbol;
                let symbol = if b <= u16::MAX as u64 {
                    Symbol::Ordinal(b as u16)
                } else {
                    Symbol::Name(mem.c_str(b, 128).ok_or(WinError::BadPointer)?)
                };
                let address = module.lookup(mem, symbol).ok_or(WinError::NoMethod)?;
                return Ok(Effect::Return(address));
            }
            let dll = library(a)?.as_bytes();
            let symbol = mem.c_str(b, 128).ok_or(WinError::BadPointer)?;
            let method = Api::lookup(dll, symbol).ok_or(WinError::NoMethod)?;
            if mem.imports.resolve(method as u64) != Some(method) {
                return Err(WinError::NoMethod);
            }
            mem.at(link::gate(method))
        }
        GetModuleFileNameA | GetModuleFileNameW => {
            let path = module_path(mem, args.abi, a)?;
            write_path(
                mem,
                path.as_str(),
                b,
                c as u32,
                api == GetModuleFileNameW,
                false,
            )?
        }
        GetSystemDirectoryA | GetSystemDirectoryW => write_path(
            mem,
            "C:\\System",
            a,
            b as u32,
            api == GetSystemDirectoryW,
            true,
        )?,
        SearchPathA | SearchPathW => return Err(WinError::Missing),

        RtlAddFunctionTable
        | RtlDeleteFunctionTable
        | RtlLookupFunctionEntry
        | UnhandledExceptionFilter => 0,
        _ => return Ok(Effect::Unsupported),
    };
    Ok(Effect::Return(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{HEAP, PAGE, SIZE};
    use std::vec;

    #[test]
    fn protected_memory_and_undeclared_services_stay_unavailable() {
        let mut bytes = vec![0; SIZE];
        let mut mem = Space::new(&mut bytes);
        mem.reset(0x400000);
        assert!(mem.map(HEAP, PAGE, Access::Data));
        let p = mem.at(HEAP);
        mem.write(p, b"GetTickCount\0").unwrap();
        let args = Arguments {
            registers: [FIRST, p, 0, 0],
            ..Default::default()
        };
        assert_eq!(
            call(&mut mem, Api::GetProcAddress, args, 1),
            Err(WinError::NoMethod)
        );
        mem.imports.allow(Api::GetTickCount);
        assert_eq!(
            call(&mut mem, Api::GetProcAddress, args, 1),
            Ok(Effect::Return(mem.at(link::gate(Api::GetTickCount))))
        );
        assert_eq!(
            call(&mut mem, Api::VirtualProtect, args, 1),
            Err(WinError::Denied)
        );
        assert_eq!(mem.access(HEAP), Access::Data);
        assert_eq!(query(&mut mem, Abi::X64, p, p, 48), Ok(48));
        assert_eq!(mem.read_u32(p + 36), Some(4));
        assert!(query(&mut mem, Abi::X64, u64::MAX, p, 48).is_err());
    }
}
