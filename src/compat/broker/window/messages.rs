use super::{
    Abi, Effect, Result, Space, WinError, HWND, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_KEYDOWN,
    WM_PAINT, WM_QUIT,
};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Message {
    pub hwnd: u64,
    pub id: u32,
    pub w: u64,
    pub l: u64,
    character: Option<char>,
}

impl Message {
    pub(super) fn new(id: u32, w: u64, l: u64) -> Self {
        Self {
            hwnd: if id == WM_QUIT { 0 } else { HWND },
            id,
            w,
            l,
            character: None,
        }
    }

    fn size(abi: Abi) -> usize {
        if abi == Abi::X64 {
            48
        } else {
            28
        }
    }

    pub(super) fn read(mem: &Space<'_>, abi: Abi, addr: u64) -> Result<Self> {
        mem.read(addr, Self::size(abi))
            .ok_or(WinError::BadPointer)?;
        let ptr = |i: u64| {
            abi.pointer(mem, addr + i * abi.width() as u64)
                .ok_or(WinError::BadPointer)
        };
        Ok(Self {
            hwnd: ptr(0)?,
            id: ptr(1)? as u32,
            w: ptr(2)?,
            l: ptr(3)?,
            character: None,
        })
    }

    fn write(self, mem: &mut Space<'_>, abi: Abi, addr: u64, time: u64) -> Result<u64> {
        let mut buffer = [0; 48];
        let width = abi.width();
        for (i, p) in [self.hwnd, self.id.into(), self.w, self.l]
            .iter()
            .enumerate()
        {
            buffer[width * i..width * (i + 1)].copy_from_slice(&p.to_le_bytes()[..width]);
        }
        buffer[width * 4..width * 4 + 4].copy_from_slice(&(time as u32).to_le_bytes());
        mem.write(addr, &buffer[..Self::size(abi)])
            .ok_or(WinError::BadPointer)?;
        Ok(u64::from(self.id != WM_QUIT))
    }
}

#[derive(Default)]
pub(super) struct Messages {
    pub(super) timers: super::timers::Timers,
    queue: [Message; 32],
    count: usize,
    paint: bool,
    pending: Option<(u64, Abi)>,
    last_key: Option<Message>,
}

impl Messages {
    pub(super) fn invalidate(&mut self) {
        self.paint = true;
    }

    pub(super) fn take_paint(&mut self) -> bool {
        core::mem::take(&mut self.paint)
    }

    pub(super) fn character(&mut self, key: u64, ch: char) {
        let mut message = Message::new(WM_KEYDOWN, key, 1);
        message.character = Some(ch);
        self.enqueue(message);
    }

    pub(super) fn translate(&mut self, message: Message) -> bool {
        if message.id != WM_KEYDOWN || message.hwnd != HWND {
            return false;
        }
        if let Some(ch) = self
            .last_key
            .take()
            .filter(|key| key.w == message.w && key.l == message.l)
            .and_then(|key| key.character)
        {
            for &mut unit in ch.encode_utf16(&mut [0; 2]) {
                self.enqueue(Message::new(WM_CHAR, unit.into(), message.l));
            }
            return true;
        }
        false
    }

    pub(super) fn enqueue(&mut self, message: Message) {
        if matches!(message.id, WM_CLOSE | WM_DESTROY | WM_QUIT) {
            if self.queue[..self.count]
                .iter()
                .any(|entry| entry.id == message.id)
            {
                return;
            }

            if self.count == self.queue.len() {
                self.count -= 1;
            }
        } else if self.count >= self.queue.len() - 3 {
            return;
        }
        self.queue[self.count] = message;
        self.count += 1;
    }

    fn take(&mut self, ms: u64) -> Option<Message> {
        let message = if self.count != 0 {
            let next = self.queue[0];
            self.queue.copy_within(1..self.count, 0);
            self.count -= 1;
            next
        } else if self.take_paint() {
            Message::new(WM_PAINT, 0, 0)
        } else {
            self.timers.next(ms)?
        };
        self.last_key = (message.id == WM_KEYDOWN).then_some(message);
        Some(message)
    }

    pub(super) fn receive(
        &mut self,
        mem: &mut Space<'_>,
        addr: u64,
        abi: Abi,
        ms: u64,
    ) -> Result<Effect> {
        if self.pending.is_some() {
            return Err(WinError::Busy);
        }
        if !mem.writable(addr, Message::size(abi)) {
            return Err(WinError::BadPointer);
        }
        if let Some(message) = self.take(ms) {
            return Ok(Effect::Return(message.write(mem, abi, addr, ms)?));
        }
        self.pending = Some((addr, abi));
        Ok(Effect::WaitMessage)
    }

    pub(super) fn wake(&mut self, mem: &mut Space<'_>, ms: u64) -> Result<Option<u64>> {
        let Some((addr, abi)) = self.pending else {
            return Ok(None);
        };
        let Some(message) = self.take(ms) else {
            return Ok(None);
        };
        self.pending = None;
        message.write(mem, abi, addr, ms).map(Some)
    }
}
