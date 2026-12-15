use super::{Result, INVALID, TOO_LARGE};

pub(crate) const SCRIPT_WIRE_LIMIT: usize = 1280 * 1024;
pub(crate) const SCRIPT_LIMIT: usize = 5 * 1024 * 1024;

pub struct Member<'a> {
    pub deflated: &'a [u8],
    pub crc: u32,
    pub size: usize,
}

pub fn member(bytes: &[u8], limit: usize) -> Result<Member<'_>> {
    if bytes.len() < 18 || bytes[..3] != [0x1f, 0x8b, 8] || bytes[3] & 0xe0 != 0 {
        return Err(INVALID);
    }
    let (header, trailer) = bytes.split_at(bytes.len() - 8);
    let read =
        |s: &[u8]| -> Result<u32> { Ok(u32::from_le_bytes(s.try_into().map_err(|_| INVALID)?)) };
    let crc: u32 = read(&trailer[..4])?;
    let size: u32 = read(&trailer[4..])?;
    if size as usize > limit {
        return Err(TOO_LARGE);
    }
    let flg = bytes[3];
    let mut pos = 10;
    let u16_at = |index: usize| -> Result<u16> {
        let pair = header.get(index..index + 2).ok_or(INVALID)?;
        Ok(u16::from_le_bytes([pair[0], pair[1]]))
    };
    if flg & 4 != 0 {
        pos += 2 + usize::from(u16_at(pos)?);
    }
    for mask in [8, 16] {
        if flg & mask != 0 {
            pos += 1 + header
                .get(pos..)
                .ok_or(INVALID)?
                .iter()
                .position(|&b| b == 0)
                .ok_or(INVALID)?;
        }
    }
    if flg & 2 != 0 {
        let expected = u16_at(pos)?;
        if crc32fast::hash(&header[..pos]) as u16 != expected {
            return Err(INVALID);
        }
        pos += 2;
    }
    Ok(Member {
        deflated: header.get(pos..).ok_or(INVALID)?,
        crc,
        size: size as usize,
    })
}
