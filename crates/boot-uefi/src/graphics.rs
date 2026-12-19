use crate::uefi::{BootServices, Graphics, Mode, ModeInfo, GOP_GUID};
use core::{mem::size_of, ptr::null_mut};
use lumen_boot_common::{PixelFormat, Video, CANDIDATE_MODES};

unsafe fn current_mode(m: &Mode) -> Option<Video> {
    if m.info_len < size_of::<ModeInfo>() {
        return None;
    }
    let v = *m.info.as_ref()?;
    let format = PixelFormat::from_gop(v.format, v.masks)?;
    let size = (v.stride as usize)
        .checked_mul(v.height as usize)?
        .checked_mul(format.bytes())?;
    if size > m.capacity
        || m.framebuffer.checked_add(size)? > 1 << 40
        || v.stride < v.width
        || v.stride > 8192
        || m.framebuffer == 0
        || !m.framebuffer.is_multiple_of(4)
        || !CANDIDATE_MODES.contains(&(v.width, v.height))
    {
        return None;
    }
    Some(Video {
        address: m.framebuffer,
        width: v.width as usize,
        height: v.height as usize,
        stride: v.stride as usize,
        format,
    })
}

unsafe fn query(bs: &BootServices, g: *mut Graphics, index: u32) -> Option<ModeInfo> {
    let mut info = null_mut();
    let mut len = 0;
    if ((*g).query)(g, index, &mut len, &mut info) != 0 || info.is_null() {
        return None;
    }
    let snapshot = (len >= size_of::<ModeInfo>()).then(|| *info);
    (bs.free_pool)(info.cast());
    snapshot
}

pub unsafe fn setup(bs: &BootServices) -> Option<Video> {
    let mut g = null_mut();
    if (bs.locate_protocol)(&GOP_GUID, 0, &mut g) != 0 || g.is_null() {
        return None;
    }
    let mode = (*g).mode.as_ref()?;
    let active = current_mode(mode);
    let mut modes = [None; CANDIDATE_MODES.len()];
    let mut best = active
        .and_then(|v| {
            CANDIDATE_MODES
                .iter()
                .position(|&s| s == (v.width as u32, v.height as u32))
        })
        .unwrap_or(modes.len());
    for index in 0..mode.count.min(1024) {
        if best == 0 {
            break;
        }
        if index == mode.number && active.is_some() {
            continue;
        }
        let Some(info) = query(bs, g, index) else {
            continue;
        };
        let Some(rank) = CANDIDATE_MODES[..best]
            .iter()
            .position(|&s| s == (info.width, info.height))
        else {
            continue;
        };
        if info.stride >= info.width
            && info.stride <= 8192
            && PixelFormat::from_gop(info.format, info.masks).is_some()
        {
            modes[rank] = Some(index);
            best = rank;
        }
    }
    for index in modes.into_iter().flatten() {
        if ((*g).set)(g, index) == 0 {
            return current_mode((*g).mode.as_ref()?);
        }
    }
    current_mode((*g).mode.as_ref()?)
}
