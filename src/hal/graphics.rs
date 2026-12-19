mod queue;
mod svga;
mod virtio;

pub use super::virtio::Registers;
use super::{arena::Arena, io, pci::Function, uefi::Video};
pub type Fifo = super::mmio::Registers<65536>;
use svga::{Adapter, Svga};
use virtio::Virtio;

pub enum ModeError {
    Unchanged,
    BackingInUse,
}

enum Backend {
    Firmware,
    Bochs,
    Virtio(Virtio),
    Svga(Svga),
}
use lumen::devices::Resolution;

const INDEX: u16 = 0x1ce;
const VALUE: u16 = 0x1cf;
const ENABLE: u16 = 4;
const LINEAR: u16 = 0x41;

fn reg(index: u16) -> u16 {
    io::write16(INDEX, index);
    io::read16(VALUE)
}

fn set(index: u16, value: u16) {
    io::write16(INDEX, index);
    io::write16(VALUE, value);
}

pub struct Driver {
    native: Video,
    vmware: Option<Adapter>,
    backend: Backend,
    safe_video: bool,
    pub switchable: bool,
    pub full_hd: bool,
    pub name: &'static str,
}

impl Driver {
    pub fn bind(video: Video, card: Option<Function>, safe_video: bool) -> Self {
        let id = card.map(|f| (f.vendor, f.product));
        let switchable = !safe_video
            && id == Some((0x1234, 0x1111))
            && video.format == lumen::devices::pixel::Format::Bgrx
            && (video.width, video.height, video.stride) == (1280, 800, 1280)
            && card.is_some_and(|f| f.bar(0) as usize & !0xf == video.address)
            && (0xb0c0..=0xb0c5).contains(&reg(0))
            && reg(1) == 1280
            && reg(2) == 800
            && reg(3) == 32
            && reg(ENABLE) & 1 != 0;
        let name = if safe_video {
            "Safe linear framebuffer"
        } else if switchable {
            "QEMU VGA / Bochs VBE"
        } else {
            match id {
                Some((0x1af4, 0x1050)) => "Virtio display / Firmware",
                Some((0x15ad, 0x0405)) => "VMware SVGA / Firmware",
                Some((0x1b36, 0x0100)) => "QXL / Firmware",
                Some((0x1013, _)) => "Cirrus / Firmware",
                _ => "Firmware linear framebuffer",
            }
        };

        let full_hd = switchable
            && (128..=4096).contains(&reg(10))
            && video.address >= 0x4000_0000
            && video.address + 8 * 1024 * 1024 <= 0xfec0_0000;
        let vmware = (!safe_video)
            .then(|| card.and_then(|card| Adapter::probe(card, video)))
            .flatten();
        let backend = if switchable {
            Backend::Bochs
        } else {
            Backend::Firmware
        };
        Self {
            native: video,
            switchable,
            full_hd,
            name,
            vmware,
            backend,
            safe_video,
        }
    }

    pub fn fifo_address(&self) -> Option<usize> {
        self.vmware.map(|card| card.fifo)
    }

    pub fn activate(
        &mut self,
        card: Option<Function>,
        registers: Option<Registers>,
        fifo: Option<Fifo>,
        arena: &mut Arena,
    ) -> (Video, &'static mut [u32]) {
        let video = self.native;
        let count = video.width * video.height;
        let frame = arena.frame(count).expect("display buffer");
        if self.safe_video {
            return (video, frame);
        }
        if let (Some(adapter), Some(fifo)) = (self.vmware, fifo) {
            if let Some(output) = Svga::start(adapter, fifo, video) {
                self.backend = Backend::Svga(output);
                self.switchable = true;
                self.full_hd = true;
                self.name = "VMware SVGA II";
                return (
                    Video {
                        stride: video.width,
                        ..video
                    },
                    frame,
                );
            }
        }
        if let (Some(card), Some(regs)) = (card, registers) {
            if video.format == lumen::devices::pixel::Format::Bgrx
                && arena.remaining() >= count * 4 + 8 * 1024 * 1024
            {
                if let Some(gpu) = Virtio::bind(card, regs, arena, video.width, video.height, frame)
                {
                    let address = frame.as_ptr() as usize;
                    self.backend = Backend::Virtio(gpu);
                    self.switchable = true;
                    self.full_hd = true;
                    self.name = "Virtio GPU 2D";
                    return (
                        Video {
                            address,
                            stride: video.width,
                            ..video
                        },
                        frame,
                    );
                }
                return (video, arena.frame(count).expect("fallback display buffer"));
            }
        }
        (video, frame)
    }

    pub fn direct(&self) -> bool {
        matches!(self.backend, Backend::Virtio(_))
    }

    pub fn present(&mut self, area: lumen::ui::Rect) {
        match &mut self.backend {
            Backend::Virtio(gpu) => gpu.present(area),
            Backend::Svga(gpu) => gpu.present(area),
            _ => (),
        }
    }

    pub fn capacity(&self) -> usize {
        if self.full_hd {
            1920 * 1080
        } else {
            self.native.width * self.native.height
        }
    }

    pub fn mapped_bytes(&self) -> usize {
        let pixels = if self.vmware.is_some() {
            1920 * 1080
        } else {
            self.capacity()
        };
        pixels.max(self.native.stride * self.native.height) * self.native.format.bytes()
    }

    fn configure(width: u16, height: u16) -> bool {
        set(ENABLE, 0);
        set(1, width);
        set(2, height);
        set(3, 32);
        set(ENABLE, LINEAR);
        set(6, width);
        set(8, 0);
        set(9, 0);
        reg(1) == width
            && reg(2) == height
            && reg(3) == 32
            && reg(6) == width
            && reg(ENABLE) & 1 != 0
    }

    pub fn apply(
        &mut self,
        mode: Resolution,
        previous: Video,
        frame: &[u32],
    ) -> Result<Video, ModeError> {
        let (width, height) = mode.size();
        if !self.switchable || width * height > self.capacity() {
            return Err(ModeError::Unchanged);
        }
        let mut address = self.native.address;
        match &mut self.backend {
            Backend::Virtio(gpu) => {
                if !gpu.mode(width, height, frame) {
                    self.switchable = false;
                    return Err(ModeError::BackingInUse);
                }
                address = frame.as_ptr() as usize;
            }
            Backend::Svga(gpu) => {
                if !gpu.mode(width, height) {
                    gpu.mode(previous.width, previous.height);
                    return Err(ModeError::Unchanged);
                }
            }
            Backend::Bochs => {
                if !Self::configure(width as u16, height as u16) {
                    Self::configure(previous.width as u16, previous.height as u16);
                    return Err(ModeError::Unchanged);
                }
            }
            Backend::Firmware => return Err(ModeError::Unchanged),
        }
        Ok(Video {
            address,
            width,
            height,
            stride: width,
            ..self.native
        })
    }
}
