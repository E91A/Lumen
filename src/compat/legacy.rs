use super::{
    abi::Abi,
    memory::{Space, COMMAND, LEGACY, RUNTIME},
};

pub(super) const ERROR_NUMBER: usize = LEGACY + 32;
pub(super) const IOB: usize = LEGACY + 256;
pub(super) const LOCALTIME: usize = LEGACY + 1024;
pub(super) const ERROR_TEXT: usize = LEGACY + 1152;
pub(super) const LCONV: usize = LEGACY + 1280;

pub(super) fn locale(mem: &mut Space<'_>, abi: Abi) -> Option<()> {
    let string = LCONV + 256;
    let width = abi.width();
    mem.initialize(string, b".\0.\0\0\0")?;
    for field in 0..10 {
        let at = string + usize::from(field != 0);
        abi.put_pointer(mem, LCONV + field * width, mem.at(at))?;
    }
    mem.initialize(LCONV + width * 10, &[0xff; 8])?;
    for field in 0..8 {
        let at = string + 2 + usize::from(field != 0) * 2;
        abi.put_pointer(mem, LCONV + width * (10 + field) + 8, mem.at(at))?;
    }
    Some(())
}

pub(super) fn data(dll: &[u8], name: &[u8]) -> Option<usize> {
    if !dll.eq_ignore_ascii_case(b"msvcrt.dll") {
        return None;
    }
    Some(match name {
        b"__initenv" => LEGACY,
        b"_acmdln" => LEGACY + 8,
        b"_fmode" => LEGACY + 16,
        b"_winmajor" => LEGACY + 24,
        b"_iob" => IOB,
        _ => return None,
    })
}

pub(super) fn file_size(abi: Abi) -> usize {
    if abi == Abi::X64 {
        48
    } else {
        32
    }
}

pub(super) fn initialize(mem: &mut Space<'_>, abi: Abi) -> Option<()> {
    abi.put_pointer(mem, LEGACY, mem.at(RUNTIME + 256))?;
    abi.put_pointer(mem, LEGACY + 8, mem.at(COMMAND))?;
    mem.initialize(LEGACY + 16, &0x4000u32.to_le_bytes())?;
    for fd in 0..3u32 {
        let at = IOB + (fd as usize) * file_size(abi);
        let flags = if fd == 0 { 1u32 } else { 2 };
        let off = at + 3 * abi.width();
        mem.initialize(off, &flags.to_le_bytes())?;
        mem.initialize(off + 4, &fd.to_le_bytes())?;
    }
    mem.initialize(ERROR_TEXT, b"File operation failed\0")?;
    locale(mem, abi)
}

#[cfg(test)]
mod tests {
    #[test]
    fn locale_initializer_is_a_function() {
        use crate::compat::api::Api;
        assert_eq!(super::data(b"msvcrt.dll", b"__lconv_init"), None);
        assert_eq!(
            Api::lookup(b"MSVCRT.DLL", b"__lconv_init"),
            Some(Api::LconvInit)
        );
    }
}
