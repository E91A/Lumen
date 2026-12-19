use crate::uefi::{
    BootServices, File, FileSystem, Handle, DEVICE_PATH_GUID, SECURITY_VIOLATION, SIMPLE_FS_GUID,
};
use core::{mem::MaybeUninit, ptr::null_mut, slice};
use lumen_boot_common::{config::BootConfig, Record, SECTOR};

pub const KERNEL_PATH: &str = r"\EFI\LUMEN\LUMEN.EFI";
pub const FALLBACK_PATH: &str = r"\EFI\BOOT\BOOTX64.EFI";

pub struct OpenFile(*mut File);

impl Drop for OpenFile {
    fn drop(&mut self) {
        unsafe {
            ((*self.0).close)(self.0);
        }
    }
}

impl OpenFile {
    pub unsafe fn open_root(bs: &BootServices, device: Handle) -> Option<Self> {
        let mut raw = null_mut();
        if (bs.handle_protocol)(device, &SIMPLE_FS_GUID, &mut raw) != 0 || raw.is_null() {
            return None;
        }
        let fs = raw.cast::<FileSystem>();
        let mut root = null_mut();
        if ((*fs).open_volume)(fs, &mut root) != 0 || root.is_null() {
            return None;
        }
        Some(Self(root))
    }

    pub fn open(&self, path: &str) -> Option<Self> {
        let mut name = [0u16; 96];
        if path.len() >= name.len() || !path.is_ascii() || path.as_bytes().contains(&0) {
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

    fn read_up_to<'a>(&self, data: &'a mut [MaybeUninit<u8>]) -> Option<&'a [u8]> {
        let mut cursor = 0;
        while cursor < data.len() {
            let rest = &mut data[cursor..];
            let mut n = rest.len();
            unsafe {
                if ((*self.0).read)(self.0, &mut n, rest.as_mut_ptr().cast()) != 0 || n > rest.len()
                {
                    return None;
                }
            }
            if n == 0 {
                break;
            }
            cursor += n;
        }
        Some(unsafe { slice::from_raw_parts(data.as_ptr().cast(), cursor) })
    }

    pub fn read_exact<'a>(&self, data: &'a mut [MaybeUninit<u8>]) -> Option<&'a [u8]> {
        let size = data.len();
        self.read_up_to(data).filter(|bytes| bytes.len() == size)
    }

    pub fn finish_image<'a>(
        &self,
        data: &'a mut [MaybeUninit<u8>],
        header: &[u8],
    ) -> Option<&'a [u8]> {
        let (prefix, rest) = data.split_at_mut_checked(header.len())?;
        prefix.write_copy_of_slice(header);
        self.read_exact(rest)?;
        self.eof()
            .then(|| unsafe { slice::from_raw_parts(data.as_ptr().cast(), data.len()) })
    }

    fn eof(&self) -> bool {
        self.read_up_to(&mut [MaybeUninit::uninit()])
            .is_some_and(|tail| tail.is_empty())
    }

    pub fn record(&self) -> Option<Record> {
        let file = self
            .open(r"\EFI\LUMEN\LUMEN.CFG")
            .or_else(|| self.open(r"\LUMEN.CFG"))?;
        let mut raw = [MaybeUninit::uninit(); SECTOR];
        let bytes = file.read_exact(&mut raw)?;
        if !file.eof() {
            return None;
        }
        Record::decode(bytes.try_into().ok()?)
    }

    pub fn config(&self) -> Option<BootConfig> {
        let file = self
            .open(r"\EFI\LUMEN\BOOT.CFG")
            .or_else(|| self.open(r"\BOOT.CFG"))?;
        let mut raw = [MaybeUninit::uninit(); 4096];
        let bytes = file.read_up_to(&mut raw)?;
        Some(BootConfig::parse(core::str::from_utf8(bytes).ok()?))
    }
}

pub unsafe fn chainload_efi(
    bs: &BootServices,
    self_image: Handle,
    vol_handle: Handle,
    path: &str,
) -> bool {
    let mut raw = null_mut();
    if (bs.handle_protocol)(vol_handle, &DEVICE_PATH_GUID, &mut raw) != 0 || raw.is_null() {
        return false;
    }
    let mut buf = [0u8; 768];
    let mut pos = 0usize;
    let src = raw.cast::<u8>();
    loop {
        if pos + 4 > buf.len() {
            return false;
        }
        let kind = *src.add(pos);
        let sub = *src.add(pos + 1);
        let len = u16::from_le_bytes([*src.add(pos + 2), *src.add(pos + 3)]) as usize;
        if len < 4 || pos + len > buf.len() - 256 {
            return false;
        }
        if kind == 0x7f && sub == 0xff {
            break;
        }
        core::ptr::copy_nonoverlapping(src.add(pos), buf.as_mut_ptr().add(pos), len);
        pos += len;
    }

    let path_bytes = path.as_bytes();
    let node_len = 4 + (path_bytes.len() + 1) * 2;
    if pos + node_len + 4 > buf.len() {
        return false;
    }
    buf[pos] = 4;
    buf[pos + 1] = 4;
    buf[pos + 2..pos + 4].copy_from_slice(&(node_len as u16).to_le_bytes());
    pos += 4;
    for &b in path_bytes {
        buf[pos] = b;
        buf[pos + 1] = 0;
        pos += 2;
    }
    buf[pos] = 0;
    buf[pos + 1] = 0;
    pos += 2;

    buf[pos] = 0x7f;
    buf[pos + 1] = 0xff;
    buf[pos + 2] = 4;
    buf[pos + 3] = 0;

    let mut child: Handle = 0;
    let status = (bs.load_image)(
        0,
        self_image,
        buf.as_ptr(),
        core::ptr::null(),
        0,
        &mut child,
    );
    if status != 0 || child == 0 {
        if status == SECURITY_VIOLATION && child != 0 {
            (bs.unload_image)(child);
        }
        return false;
    }
    (bs.start_image)(child, null_mut(), null_mut()) == 0
}
