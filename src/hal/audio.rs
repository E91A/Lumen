mod ac97;
mod hda;

use super::{arena::Arena, pci::Function};
pub type Registers = super::mmio::Registers<0x4000>;

use lumen::devices::sound::{Clip, PCM_BYTES};

pub enum Output {
    Ac97(ac97::Output),
    Hda(hda::Output),
}

impl Output {
    pub fn init(
        device: Option<Function>,
        registers: Option<Registers>,
        arena: &mut Arena,
    ) -> Option<Self> {
        let card = device?;
        if card.is_hda() {
            hda::Output::init(card, registers?, arena).map(Self::Hda)
        } else {
            ac97::Output::init(card, arena).map(Self::Ac97)
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Ac97(_) => "Intel AC’97",
            Self::Hda(_) => "Intel HD Audio",
        }
    }

    pub fn play(&mut self, clip: Clip<'_>) -> bool {
        match self {
            Self::Ac97(out) => out.play(clip),
            Self::Hda(out) => out.play(clip),
        }
    }

    pub fn poll(&mut self) {
        if let Self::Hda(out) = self {
            out.poll();
        }
    }
}
