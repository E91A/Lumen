use super::{Broker, Space, WinError};
use crate::devices::sound::{Clip, Tone, Wave};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Tone(u32, u32),
    Chime,
    Wave(u64, bool),
}

impl Sound {
    fn decode<'a>(self, memory: &'a Space<'_>) -> super::Result<(Clip<'a>, bool)> {
        Ok(match self {
            Self::Tone(hz, ms) => (
                Clip::Tone(Tone::new(hz, ms).ok_or(WinError::Parameter)?),
                false,
            ),
            Self::Chime => (Clip::Chime, true),
            Self::Wave(at, asynchronous) => {
                let header = memory.read(at, 12).ok_or(WinError::BadPointer)?;
                let len = Wave::size(header).ok_or(WinError::Parameter)?;
                let bytes = memory.read(at, len).ok_or(WinError::BadPointer)?;
                (
                    Clip::Wave(Wave::parse(bytes).ok_or(WinError::Parameter)?),
                    asynchronous,
                )
            }
        })
    }
}

impl Broker {
    pub fn play(
        &mut self,
        mem: &Space<'_>,
        sound: Sound,
        mut output: impl FnMut(Clip<'_>) -> bool,
    ) -> (u64, u32) {
        match sound.decode(mem) {
            Ok((clip, asynchronous)) if output(clip) => {
                (1, if asynchronous { 0 } else { clip.milliseconds() })
            }
            Ok(_) => {
                self.last_error = WinError::Denied as u32;
                (0, 0)
            }
            Err(error) => {
                self.last_error = error as u32;
                (0, 0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::{
        api::Api,
        broker::{Arguments, Effect},
        memory::SIZE,
    };

    #[test]
    fn fail_closed_on_paths_invalid_addresses_and_disabled_output() {
        let mut bytes = std::vec![0;SIZE];
        let mut mem = Space::new(&mut bytes);
        let mut broker = Broker::default();
        for flags in [0, 1, 2, 8, 12, 0x00020000, 0x00040004] {
            let args = Arguments {
                registers: [1, 0, flags, 0],
                ..Default::default()
            };
            assert_eq!(
                broker.dispatch(&mut mem, Api::PlaySoundA, args, 0, 1),
                Effect::Return(0)
            );
        }
        assert_eq!(
            broker.play(&mem, Sound::Wave(u64::MAX, false), |_| panic!()),
            (0, 0)
        );
        assert_eq!(broker.play(&mem, Sound::Tone(440, 200), |_| false), (0, 0));
        assert_eq!(broker.play(&mem, Sound::Tone(440, 200), |_| true), (1, 200));
        assert_eq!(broker.play(&mem, Sound::Chime, |_| true), (1, 0));
    }
}
