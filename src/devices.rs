pub mod pci;
pub mod pixel;
pub mod rtc;
pub mod sound;
pub mod usb;
pub mod virtio;

#[derive(Clone, Copy, Debug, Default)]
pub struct Devices {
    pub graphics: &'static str,
    pub display_id: (u16, u16),
    pub bits: usize,
    pub width: usize,
    pub height: usize,
    pub modes: bool,
    pub sound: Option<&'static str>,
    pub app_audio: bool,
    pub full_hd: bool,
    pub count: u16,
    pub network_adapter: bool,
    pub transport: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Wide,
    Standard,
    Classic,
    HdPlus,
    FullHd,
}

impl Resolution {
    pub const ALL: [Self; 5] = [
        Self::Classic,
        Self::Wide,
        Self::Standard,
        Self::HdPlus,
        Self::FullHd,
    ];

    pub fn size(self) -> (usize, usize) {
        match self {
            Self::Standard => (1280, 800),
            Self::Wide => (1280, 720),
            Self::Classic => (1024, 768),
            Self::HdPlus => (1600, 900),
            Self::FullHd => (1920, 1080),
        }
    }
}
