use super::{Message, Result, WinError};

const WM_TIMER: u32 = 0x113;

#[derive(Clone, Copy)]
struct Timer {
    id: u64,
    interval: u64,
    due: u64,
}

#[derive(Default)]
pub(super) struct Timers {
    slots: [Option<Timer>; 8],
}

impl Timers {
    pub(super) fn set(&mut self, id: u64, period: u32, now: u64) -> Result<u64> {
        if id == 0 {
            return Err(WinError::Parameter);
        }
        let slot = self
            .slots
            .iter()
            .position(|v| v.is_some_and(|item| item.id == id))
            .or_else(|| self.slots.iter().position(Option::is_none))
            .ok_or(WinError::TooMany)?;
        let interval = u64::from(period.clamp(10, i32::MAX as u32));
        self.slots[slot] = Some(Timer {
            id,
            interval,
            due: now.saturating_add(interval),
        });
        Ok(id)
    }

    pub(super) fn kill(&mut self, id: u64) -> Result<()> {
        let slot = self
            .slots
            .iter_mut()
            .find(|v| v.is_some_and(|item| item.id == id))
            .ok_or(WinError::Handle)?;
        *slot = None;
        Ok(())
    }

    pub(super) fn next(&mut self, now: u64) -> Option<Message> {
        let timer = self
            .slots
            .iter_mut()
            .flatten()
            .filter(|v| v.due <= now)
            .min_by_key(|v| v.due)?;
        let remaining = timer.interval - (now - timer.due) % timer.interval;
        timer.due = now.saturating_add(remaining);
        Some(Message::new(WM_TIMER, timer.id, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_replace_coalesce_and_cancel() {
        let mut timers = Timers::default();
        for id in 1..=8 {
            assert_eq!(timers.set(id, 30, 0), Ok(id));
        }
        assert!(timers.set(9, 1, 0).is_err());
        assert_eq!(timers.set(1, 1, 0), Ok(1));
        assert!(timers.next(9).is_none());
        assert_eq!(timers.next(10), Some(Message::new(WM_TIMER, 1, 0)));
        assert_eq!(timers.next(29), Some(Message::new(WM_TIMER, 1, 0)));
        for _ in 0..8 {
            assert!(timers.next(211).is_some());
        }
        assert!(timers.next(211).is_none());
        timers.kill(1).unwrap();
        assert!(timers.kill(1).is_err());
        assert!(timers.next(220).is_none());
        assert!(timers.set(9, 100, 221).is_ok());
    }
}
