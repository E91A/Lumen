use super::{BootServices, Guid, Handle, Status};
use core::{ffi::c_void, mem::MaybeUninit, ptr::null_mut};
use lumen::storage::{Record, SECTOR};

const SIMPLE_FS: Guid = Guid(
    0x964e5b22,
    0x6459,
    0x11d2,
    [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);

#[repr(C)]
struct FileSystem {
    revision: u64,
    open_volume: unsafe extern "efiapi" fn(*mut Self, *mut *mut File) -> Status,
}

#[repr(C)]
struct File {
    revision: u64,
    open: unsafe extern "efiapi" fn(*mut Self, *mut *mut Self, *const u16, u64, u64) -> Status,
    close: unsafe extern "efiapi" fn(*mut Self) -> Status,
    delete: usize,
    read: unsafe extern "efiapi" fn(*mut Self, *mut usize, *mut c_void) -> Status,
}

struct Open(*mut File);
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            ((*self.0).close)(self.0);
        }
    }
}

impl Open {
    fn open(&self, path: &str) -> Option<Self> {
        let mut name = [0u16; 64];
        if !path.is_ascii() || path.len() >= name.len() {
            return None;
        }
        for (c, b) in name.iter_mut().zip(path.bytes()) {
            *c = u16::from(b);
        }
        let mut file = null_mut();

        unsafe {
            if ((*self.0).open)(self.0, &mut file, name.as_ptr(), 1, 0) != 0 || file.is_null() {
                return None;
            }
            Some(Self(file))
        }
    }

    fn read_exact<'a>(&self, data: &'a mut [MaybeUninit<u8>]) -> Option<&'a [u8]> {
        let file = self.0;
        unsafe {
            let mut cursor = 0;
            while cursor < data.len() {
                let mut n = data.len() - cursor;
                if ((*file).read)(file, &mut n, data[cursor..].as_mut_ptr().cast()) != 0
                    || n == 0
                    || n > data.len() - cursor
                {
                    return None;
                }
                cursor += n;
            }
            Some(core::slice::from_raw_parts(
                data.as_ptr().cast(),
                data.len(),
            ))
        }
    }

    fn eof(&self) -> bool {
        let mut extra = 0u8;
        let mut count = 1;
        unsafe {
            ((*self.0).read)(self.0, &mut count, core::ptr::addr_of_mut!(extra).cast()) == 0
                && count == 0
        }
    }
}

pub(super) unsafe fn read(
    bs: &BootServices,
    device: Handle,
    banks: &[super::Region],
) -> Option<(Record, usize, usize)> {
    let mut raw = core::ptr::null_mut();
    if (bs.handle_protocol)(device, &SIMPLE_FS, &mut raw) != 0 || raw.is_null() {
        return None;
    }
    let fs = raw.cast::<FileSystem>();
    let mut root = null_mut();
    if ((*fs).open_volume)(fs, &mut root) != 0 || root.is_null() {
        return None;
    }
    let dir = Open(root);
    let mut cfg = [MaybeUninit::uninit(); SECTOR];
    let config = dir.open(r"\LUMEN.CFG")?;
    let cfg = config.read_exact(&mut cfg)?;
    if !config.eof() {
        return None;
    }
    let record = Record::decode(cfg.try_into().ok()?)?;
    let size = record.bytes.next_multiple_of(super::PAGE);
    let whole = banks
        .iter()
        .enumerate()
        .filter(|(_, r)| r.bytes >= size)
        .min_by_key(|(_, r)| r.bytes);
    let boot = dir.open(r"\EFI\BOOT\BOOTX64.EFI")?;
    let Some((index, region)) = whole else {
        let (index, region) = banks
            .iter()
            .enumerate()
            .find(|(_, r)| r.bytes >= lumen::storage::CHUNK)?;
        let scratch = core::slice::from_raw_parts_mut(
            region.base as *mut MaybeUninit<u8>,
            lumen::storage::CHUNK,
        );
        let mut check = record.check_image();
        let mut remaining = record.bytes;
        while remaining > 0 {
            let count = remaining.min(scratch.len());
            if !check.accept(boot.read_exact(&mut scratch[..count])?) {
                return None;
            }
            remaining -= count;
        }
        if !boot.eof() || !check.complete() {
            return None;
        }
        crate::log!("UEFI image verified in blocks");
        return Some((record, index, 0));
    };

    let can_unlock = banks
        .iter()
        .any(|b| b.bytes >= lumen::profile::vault::MEMORY_KIB * 1024);
    let pinned = record.kind == super::BootKind::Setup && can_unlock;
    let offset = if pinned { region.bytes - size } else { 0 };
    let address = (region.base + offset) as *mut MaybeUninit<u8>;
    let scratch = core::slice::from_raw_parts_mut(address, record.bytes);
    let file = boot.read_exact(scratch)?;
    (boot.eof() && record.matches(file)).then_some((
        record,
        index,
        if pinned { record.bytes } else { 0 },
    ))
}
