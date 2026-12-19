use crate::config::FixedStr;
use crate::handoff::Firmware;

mod framebuffer;
pub use framebuffer::FramebufferMenu;

pub const MAX_ENTRIES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    LumenUefi {
        volume: u8,
        flags: u32,
        alt_path: bool,
    },
    LumenBios {
        drive: u8,
        is_cd: bool,
        part_lba: u64,
        flags: u32,
    },
    ChainloadUefi {
        volume: u8,
        path: FixedStr<64>,
    },
    ChainloadBiosVbr {
        drive: u8,
        lba: u64,
        mbr_entry: [u8; 16],
    },
    ChainloadBiosMbr {
        drive: u8,
    },
    Reboot,
    Shutdown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuEntry {
    pub title: FixedStr<48>,
    pub detail: FixedStr<64>,
    pub target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Enter,
    Escape,
    F2,
    Digit(u8),
    Space,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Continue,
    Redraw,
    Boot(usize),
}

pub struct MenuState {
    pub firmware: Firmware,
    pub entries: [Option<MenuEntry>; MAX_ENTRIES],
    pub count: usize,
    pub selected: usize,
    pub timeout_secs: u8,
    pub remaining_secs: u8,
    pub countdown_active: bool,
    pub french_kbd: bool,
    pub error: FixedStr<64>,
}

impl MenuState {
    pub fn new(firmware: Firmware, timeout_secs: u8) -> Self {
        Self {
            firmware,
            entries: [None; MAX_ENTRIES],
            count: 0,
            selected: 0,
            timeout_secs,
            remaining_secs: timeout_secs,
            countdown_active: timeout_secs > 0,
            french_kbd: false,
            error: FixedStr::new(),
        }
    }

    pub fn push(&mut self, title: &str, detail: &str, target: Target) -> bool {
        if self.count >= MAX_ENTRIES {
            return false;
        }
        self.entries[self.count] = Some(MenuEntry {
            title: FixedStr::from_text(title),
            detail: FixedStr::from_text(detail),
            target,
        });
        self.count += 1;
        true
    }

    pub fn set_default(&mut self, index: usize) {
        if index < self.count {
            self.selected = index;
        }
    }

    pub fn set_error(&mut self, msg: &str) {
        self.error = FixedStr::from_text(msg);
        self.countdown_active = false;
    }

    pub fn entry(&self, index: usize) -> Option<MenuEntry> {
        self.entries.get(index).copied().flatten()
    }

    pub fn on_key(&mut self, key: MenuKey) -> MenuAction {
        let status_changed = self.countdown_active || !self.error.is_empty();
        self.countdown_active = false;
        self.error.clear();
        match key {
            MenuKey::Up => {
                if self.count > 0 {
                    self.selected = if self.selected == 0 {
                        self.count - 1
                    } else {
                        self.selected - 1
                    };
                }
                MenuAction::Redraw
            }
            MenuKey::Down => {
                if self.count > 0 {
                    self.selected = (self.selected + 1) % self.count;
                }
                MenuAction::Redraw
            }
            MenuKey::Enter => {
                if self.selected < self.count {
                    MenuAction::Boot(self.selected)
                } else {
                    MenuAction::Continue
                }
            }
            MenuKey::F2 => {
                self.french_kbd = !self.french_kbd;
                MenuAction::Redraw
            }
            MenuKey::Digit(n) => {
                if n >= 1 {
                    let idx = (n - 1) as usize;
                    if idx < self.count {
                        self.selected = idx;
                        return MenuAction::Boot(idx);
                    }
                }
                if status_changed {
                    MenuAction::Redraw
                } else {
                    MenuAction::Continue
                }
            }
            MenuKey::Escape | MenuKey::Space | MenuKey::Other => {
                if status_changed {
                    MenuAction::Redraw
                } else {
                    MenuAction::Continue
                }
            }
        }
    }

    pub fn on_second_tick(&mut self) -> MenuAction {
        if !self.countdown_active || self.count == 0 {
            return MenuAction::Continue;
        }
        if self.remaining_secs <= 1 {
            self.remaining_secs = 0;
            self.countdown_active = false;
            return MenuAction::Boot(self.selected);
        }
        self.remaining_secs -= 1;
        MenuAction::Redraw
    }
}

pub fn render_text_grid(state: &MenuState, grid: &mut [[u8; 80]; 25]) {
    grid.fill([b' '; 80]);
    let put = |g: &mut [[u8; 80]; 25], row: usize, col: usize, s: &str| {
        let n = s.len().min(80 - col);
        g[row][col..col + n].copy_from_slice(&s.as_bytes()[..n]);
    };
    let header = match state.firmware {
        Firmware::Uefi => "LUMEN BOOT MANAGER [UEFI x86-64]",
        Firmware::Bios => "LUMEN BOOT MANAGER [BIOS x86-64]",
    };
    put(grid, 1, 3, header);
    grid[2][3..77].fill(b'-');
    let max_rows = 14;
    let scroll = state.selected.saturating_sub(max_rows - 1);
    for i in 0..max_rows {
        let idx = scroll + i;
        let Some(entry) = state.entries.get(idx).and_then(Option::as_ref) else {
            break;
        };
        let row = 4 + i;
        let marker = if idx == state.selected { "> " } else { "  " };
        put(grid, row, 3, marker);
        put(grid, row, 5, entry.title.as_str());
        put(grid, row, 42, entry.detail.as_str());
    }
    if !state.error.is_empty() {
        put(grid, 20, 3, state.error.as_str());
    } else if state.countdown_active {
        let mut msg = FixedStr::<64>::from_text("Booting in ");
        msg.push_u64(u64::from(state.remaining_secs));
        msg.push_str("s (press any key to pause)");
        put(grid, 20, 3, msg.as_str());
    }
    put(
        grid,
        22,
        3,
        "Up/Down: Select  Enter: Boot  F2: US/FR  Esc: Pause",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_navigation_countdown_and_keyboard_toggle() {
        let mut m = MenuState::new(Firmware::Bios, 3);
        m.push("Lumen", "Installed", Target::Reboot);
        m.push("Windows", "NTFS", Target::Shutdown);
        assert_eq!(m.on_second_tick(), MenuAction::Redraw);
        assert_eq!(m.remaining_secs, 2);
        assert_eq!(m.on_key(MenuKey::Down), MenuAction::Redraw);
        assert!(!m.countdown_active);
        assert_eq!(m.selected, 1);
        assert_eq!(m.on_second_tick(), MenuAction::Continue);
        assert_eq!(m.on_key(MenuKey::F2), MenuAction::Redraw);
        assert!(m.french_kbd);
        assert_eq!(m.on_key(MenuKey::Enter), MenuAction::Boot(1));
    }

    #[test]
    fn timeout_reaches_boot_action() {
        let mut m = MenuState::new(Firmware::Uefi, 2);
        m.push("Lumen", "Setup", Target::Reboot);
        assert_eq!(m.on_second_tick(), MenuAction::Redraw);
        assert_eq!(m.on_second_tick(), MenuAction::Boot(0));
    }
}
