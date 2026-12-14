use super::{headers::Directory, Error, Result};
use crate::compat::abi::Abi;
use crate::compat::memory::Space;

pub(super) fn apply(
    space: &mut Space<'_>,
    dir: Directory,
    start: usize,
    size: usize,
    delta: i64,
    abi: Abi,
) -> Result<()> {
    let mut pos = start + dir.offset;
    if delta != 0 && dir.len == 0 {
        return Err(Error::Relocation);
    }
    let end = pos + dir.len;
    if dir.len > 256 * 1024 {
        return Err(Error::Relocation);
    }
    while pos < end {
        let page = space.read_u32(space.at(pos)).ok_or(Error::Relocation)? as usize;
        let bytes = space.read_u32(space.at(pos + 4)).ok_or(Error::Relocation)? as usize;
        if page & 4095 != 0 || bytes < 8 || !bytes.is_multiple_of(2) || pos + bytes > end {
            return Err(Error::Relocation);
        }
        for item in (pos + 8..pos + bytes).step_by(2) {
            let pair = space.read(space.at(item), 2).ok_or(Error::Relocation)?;
            let code = u16::from_le_bytes([pair[0], pair[1]]);
            if code >> 12 == 0 {
                continue;
            }
            let target = page + (code & 4095) as usize;
            let kind = if abi == Abi::X64 { 10 } else { 3 };
            if code >> 12 != kind || target + abi.width() > size {
                return Err(Error::Relocation);
            }
            let value = abi
                .pointer(space, space.at(start + target))
                .ok_or(Error::Relocation)?;
            let patched = value.checked_add_signed(delta).ok_or(Error::Relocation)?;
            abi.put_pointer(space, start + target, patched)
                .ok_or(Error::Relocation)?;
        }
        pos += bytes;
    }
    Ok(())
}
