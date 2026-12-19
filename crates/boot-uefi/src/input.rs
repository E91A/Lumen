use crate::uefi::{BootServices, Handle, InputKey, SystemTable};
use core::ptr::null_mut;
use lumen_boot_common::{
    menu::{FramebufferMenu, MenuAction, MenuKey, MenuState},
    Video,
};

const EVT_TIMER: u32 = 0x8000_0000;
const TIMER_PERIODIC: u32 = 1;
const SECOND: u64 = 10_000_000;

struct Timer<'a> {
    bs: &'a BootServices,
    event: Handle,
}

impl<'a> Timer<'a> {
    unsafe fn start(bs: &'a BootServices) -> Option<Self> {
        let mut event = 0;
        if (bs.create_event)(EVT_TIMER, 0, None, null_mut(), &mut event) != 0 || event == 0 {
            return None;
        }
        let timer = Self { bs, event };
        ((bs.set_timer)(event, TIMER_PERIODIC, SECOND) == 0).then_some(timer)
    }
}

impl Drop for Timer<'_> {
    fn drop(&mut self) {
        unsafe {
            (self.bs.close_event)(self.event);
        }
    }
}

pub unsafe fn poll_key(system: &SystemTable) -> Option<MenuKey> {
    if system.con_in.is_null() {
        return None;
    }
    let mut k = InputKey {
        scan_code: 0,
        unicode_char: 0,
    };
    if ((*system.con_in).read_key_stroke)(system.con_in, &mut k) != 0 {
        return None;
    }
    Some(match (k.scan_code, k.unicode_char) {
        (0x01, _) => MenuKey::Up,
        (0x02, _) => MenuKey::Down,
        (0x0c, _) => MenuKey::F2,
        (0x17, _) => MenuKey::Escape,
        (_, 0x0d | 0x0a) => MenuKey::Enter,
        (_, 0x20) => MenuKey::Space,
        (_, c) if (b'1' as u16..=b'9' as u16).contains(&c) => MenuKey::Digit((c as u8) - b'0'),
        _ => MenuKey::Other,
    })
}

pub unsafe fn select(
    bs: &BootServices,
    system: &SystemTable,
    menu: &mut MenuState,
    video: Video,
) -> usize {
    let mut display = FramebufferMenu::default();
    display.draw(menu, video);
    let key = system.con_in.as_ref().map_or(0, |input| input.wait_for_key);
    let mut timer = if menu.countdown_active {
        Timer::start(bs)
    } else {
        None
    };
    let mut polls = 0;
    let mut events_supported = key != 0 || system.con_in.is_null();
    loop {
        if !menu.countdown_active {
            timer = None;
        }
        let events = [key, timer.as_ref().map_or(0, |clock| clock.event)];
        let start = usize::from(key == 0);
        let end = 1 + usize::from(timer.is_some());
        let action =
            if events_supported && start < end && (!menu.countdown_active || timer.is_some()) {
                let mut index = 0;
                if (bs.wait_for_event)(end - start, events.as_ptr().add(start), &mut index) != 0 {
                    events_supported = false;
                    continue;
                }
                if start == 0 && index == 0 {
                    let Some(key) = poll_key(system) else {
                        continue;
                    };
                    menu.on_key(key)
                } else {
                    menu.on_second_tick()
                }
            } else if let Some(key) = poll_key(system) {
                menu.on_key(key)
            } else {
                (bs.stall)(20_000);
                polls += 1;
                if polls < 50 {
                    continue;
                }
                polls = 0;
                menu.on_second_tick()
            };
        match action {
            MenuAction::Boot(index) => return index,
            MenuAction::Redraw => display.draw(menu, video),
            MenuAction::Continue => {}
        }
    }
}
