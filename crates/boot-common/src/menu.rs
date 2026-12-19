//! Interactive BIOS & UEFI Boot Manager menu state machine and dual framebuffer/text renderer.

use crate::config::FixedStr;
use crate::font;
use crate::handoff::{Firmware, Video};

pub const MAX_ENTRIES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    LumenUefi {
        volume: u8,
        flags: u32,
        alt_path: bool, // false => \EFI\LUMEN\LUMEN.EFI, true => \EFI\BOOT\BOOTX64.EFI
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
        let was_counting = self.countdown_active;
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
                if was_counting {
                    MenuAction::Redraw
                } else {
                    MenuAction::Continue
                }
            }
            MenuKey::Escape | MenuKey::Space | MenuKey::Other => {
                if was_counting {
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

// Lumen dark palette matching src/setup/paint.rs
const BG: u32 = 0x101011;
const CARD: u32 = 0x18181a;
const CARD_SEL: u32 = 0x2d1f1a;
const LINE: u32 = 0x302c2a;
const ORANGE: u32 = 0xff6b2b;
const INK: u32 = 0xf4f2f0;
const BODY: u32 = 0xc5beb9;
const MUTED: u32 = 0x867e78;
const BAD: u32 = 0xf0625d;

/// Writes pixels directly to a linear framebuffer using the caller's pixel writer.
pub fn render_framebuffer<F>(state: &MenuState, video: Video, mut put_pixel: F)
where
    F: FnMut(usize, usize, u32),
{
    let w = video.width;
    let h = video.height;
    let fill = |put: &mut F, x0: usize, y0: usize, rw: usize, rh: usize, color: u32| {
        let x1 = (x0 + rw).min(w);
        let y1 = (y0 + rh).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                put(x, y, color);
            }
        }
    };
    let border = |put: &mut F, x0: usize, y0: usize, rw: usize, rh: usize, stroke: u32, bg: u32| {
        fill(put, x0, y0, rw, rh, bg);
        if rw >= 2 && rh >= 2 {
            fill(put, x0, y0, rw, 2, stroke);
            fill(put, x0, y0 + rh - 2, rw, 2, stroke);
            fill(put, x0, y0, 2, rh, stroke);
            fill(put, x0 + rw - 2, y0, 2, rh, stroke);
        }
    };
    let draw_text = |put: &mut F, x0: usize, y0: usize, text: &str, scale: usize, color: u32| {
        let step = 8 * scale;
        let mut cx = x0;
        for &ch in text.as_bytes() {
            if cx + step > w {
                break;
            }
            let bits = font::glyph(ch);
            for (row, &mask) in bits.iter().enumerate() {
                for col in 0..8 {
                    if mask & (0x80 >> col) != 0 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                let px = cx + col * scale + sx;
                                let py = y0 + row * scale + sy;
                                if px < w && py < h {
                                    put(px, py, color);
                                }
                            }
                        }
                    }
                }
            }
            cx += step;
        }
    };

    fill(&mut put_pixel, 0, 0, w, h, BG);

    let panel_w = w.min(760).saturating_sub(48);
    let px = (w.saturating_sub(panel_w)) / 2;
    let top = h.saturating_sub(560) / 2;
    let header_y = top.max(28);

    // Accent bar & brand title
    fill(&mut put_pixel, px, header_y, 6, 36, ORANGE);
    draw_text(
        &mut put_pixel,
        px + 20,
        header_y + 2,
        "Lumen Boot Manager",
        2,
        INK,
    );

    let badge = match state.firmware {
        Firmware::Uefi => "UEFI x86-64",
        Firmware::Bios => "BIOS x86-64",
    };
    let badge_w = badge.len() * 8 + 20;
    let bx = px + panel_w.saturating_sub(badge_w);
    border(&mut put_pixel, bx, header_y + 4, badge_w, 26, LINE, CARD);
    draw_text(&mut put_pixel, bx + 10, header_y + 13, badge, 1, ORANGE);

    let sub = "Select an operating system or boot mode to start";
    draw_text(&mut put_pixel, px + 20, header_y + 26, sub, 1, MUTED);

    fill(&mut put_pixel, px, header_y + 48, panel_w, 1, LINE);

    // Menu entries
    let list_y = header_y + 66;
    let max_visible = ((h.saturating_sub(list_y + 110)) / 48).clamp(4, 9);
    let scroll = if state.selected >= max_visible {
        state.selected + 1 - max_visible
    } else {
        0
    };

    for row_idx in 0..max_visible {
        let idx = scroll + row_idx;
        let Some(entry) = state.entry(idx) else {
            break;
        };
        let ry = list_y + row_idx * 48;
        let selected = idx == state.selected;
        border(
            &mut put_pixel,
            px,
            ry,
            panel_w,
            42,
            if selected { ORANGE } else { LINE },
            if selected { CARD_SEL } else { CARD },
        );
        if selected {
            fill(&mut put_pixel, px, ry, 5, 42, ORANGE);
        }

        let mut num = FixedStr::<4>::new();
        if idx < 9 {
            num.push_u64((idx + 1) as u64);
            num.push_str(".");
        } else {
            num.push_str(" ");
        }
        draw_text(
            &mut put_pixel,
            px + 14,
            ry + 9,
            num.as_str(),
            1,
            if selected { ORANGE } else { MUTED },
        );
        draw_text(
            &mut put_pixel,
            px + 38,
            ry + 8,
            entry.title.as_str(),
            1,
            if selected { INK } else { BODY },
        );
        draw_text(
            &mut put_pixel,
            px + 38,
            ry + 24,
            entry.detail.as_str(),
            1,
            MUTED,
        );
    }

    // Status / countdown / error area
    let status_y = h.saturating_sub(82);
    if !state.error.is_empty() {
        draw_text(&mut put_pixel, px, status_y, state.error.as_str(), 1, BAD);
    } else if state.countdown_active && state.timeout_secs > 0 {
        let mut msg = FixedStr::<64>::from_text("Starting selected entry in ");
        msg.push_u64(u64::from(state.remaining_secs));
        msg.push_str("s  (press any key to pause)");
        draw_text(&mut put_pixel, px, status_y, msg.as_str(), 1, BODY);
        let bar_y = status_y + 16;
        fill(&mut put_pixel, px, bar_y, panel_w, 4, LINE);
        let filled = panel_w * usize::from(state.remaining_secs) / usize::from(state.timeout_secs);
        fill(&mut put_pixel, px, bar_y, filled, 4, ORANGE);
    } else {
        draw_text(
            &mut put_pixel,
            px,
            status_y,
            "Automatic boot paused. Press Enter to start the highlighted entry.",
            1,
            MUTED,
        );
    }

    // Footer hints
    let foot_y = h.saturating_sub(36);
    fill(&mut put_pixel, px, foot_y - 12, panel_w, 1, LINE);
    let kbd = if state.french_kbd {
        "F2 Keyboard: FR (AZERTY)"
    } else {
        "F2 Keyboard: US (QWERTY)"
    };
    draw_text(
        &mut put_pixel,
        px,
        foot_y,
        "Up/Down Select   Enter Boot   1-9 Quick boot   Esc Pause",
        1,
        MUTED,
    );
    let kx = px + panel_w.saturating_sub(kbd.len() * 8);
    draw_text(&mut put_pixel, kx, foot_y, kbd, 1, BODY);
}

/// Renders an 80x25 ASCII text grid for VGA text mode or UEFI ConOut fallback.
pub fn render_text_grid(state: &MenuState, grid: &mut [[u8; 80]; 25]) {
    for row in grid.iter_mut() {
        row.fill(b' ');
    }
    let put = |g: &mut [[u8; 80]; 25], row: usize, col: usize, s: &str| {
        if row >= 25 {
            return;
        }
        for (i, &b) in s.as_bytes().iter().enumerate() {
            if col + i < 80 {
                g[row][col + i] = b;
            }
        }
    };
    let header = match state.firmware {
        Firmware::Uefi => "LUMEN BOOT MANAGER [UEFI x86-64]",
        Firmware::Bios => "LUMEN BOOT MANAGER [BIOS x86-64]",
    };
    put(grid, 1, 3, header);
    grid[2][3..77].fill(b'-');
    let max_rows = 14;
    let scroll = if state.selected >= max_rows {
        state.selected + 1 - max_rows
    } else {
        0
    };
    for i in 0..max_rows {
        let idx = scroll + i;
        let Some(entry) = state.entry(idx) else {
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
