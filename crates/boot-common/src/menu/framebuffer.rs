use super::{Firmware, FixedStr, MenuState};
use crate::{font, Video};

const BG: u32 = 0x101011;
const CARD: u32 = 0x18181a;
const CARD_SEL: u32 = 0x2d1f1a;
const LINE: u32 = 0x302c2a;
const ORANGE: u32 = 0xff6b2b;
const INK: u32 = 0xf4f2f0;
const BODY: u32 = 0xc5beb9;
const MUTED: u32 = 0x867e78;
const BAD: u32 = 0xf0625d;

#[derive(Default)]
pub struct FramebufferMenu {
    previous: Option<Frame>,
}

struct Frame {
    video: Video,
    firmware: Firmware,
    count: usize,
    selected: usize,
    scroll: usize,
    french: bool,
    countdown: Option<(u8, u8)>,
    error: FixedStr<64>,
}

struct Canvas(Video);

impl Canvas {
    fn fill(&self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        let v = self.0;
        let width = w.min(v.width.saturating_sub(x));
        let height = h.min(v.height.saturating_sub(y));
        if width == 0 || height == 0 {
            return;
        }
        let bpp = v.format.bytes();
        let packed = v.format.packed(color, x, y);
        for row in y..y + height {
            let address = v.address + (row * v.stride + x) * bpp;
            unsafe {
                match bpp {
                    4 => {
                        let ptr = address as *mut u32;
                        for i in 0..width {
                            ptr.add(i).write_volatile(packed);
                        }
                    }
                    2 => {
                        let ptr = address as *mut u16;
                        for i in 0..width {
                            ptr.add(i).write_volatile(packed as u16);
                        }
                    }
                    3 => {
                        let ptr = address as *mut u8;
                        for i in 0..width {
                            let p = ptr.add(i * 3);
                            p.write_volatile(packed as u8);
                            p.add(1).write_volatile((packed >> 8) as u8);
                            p.add(2).write_volatile((packed >> 16) as u8);
                        }
                    }
                    _ => {
                        let ptr = address as *mut u8;
                        for i in 0..width {
                            ptr.add(i)
                                .write_volatile(v.format.packed(color, x + i, row) as u8);
                        }
                    }
                }
            }
        }
    }

    fn border(&self, x: usize, y: usize, w: usize, h: usize, stroke: u32, bg: u32) {
        if w < 4 || h < 4 {
            return;
        }
        self.fill(x, y, w, 2, stroke);
        self.fill(x, y + h - 2, w, 2, stroke);
        self.fill(x, y + 2, 2, h - 4, stroke);
        self.fill(x + w - 2, y + 2, 2, h - 4, stroke);
        self.fill(x + 2, y + 2, w - 4, h - 4, bg);
    }

    fn text(&self, mut x: usize, y: usize, text: &str, scale: usize, color: u32) {
        let step = 8 * scale;
        for ch in text.bytes().take(self.0.width.saturating_sub(x) / step) {
            for (row, mut mask) in font::glyph(ch).into_iter().enumerate() {
                while mask != 0 {
                    let col = mask.leading_zeros() as usize;
                    let len = (mask << col).leading_ones() as usize;
                    self.fill(x + col * scale, y + row * scale, len * scale, scale, color);
                    mask &= (0xffu16 >> (col + len)) as u8;
                }
            }
            x += step;
        }
    }
}

impl FramebufferMenu {
    #[allow(clippy::missing_safety_doc)]
    pub unsafe fn draw(&mut self, state: &MenuState, video: Video) {
        let w = video.width;
        let h = video.height;
        let bytes = video.format.bytes();
        if video.address == 0
            || video.stride < w
            || (matches!(bytes, 2 | 4) && !video.address.is_multiple_of(bytes))
            || video
                .stride
                .checked_mul(h)
                .and_then(|n| n.checked_mul(bytes))
                .and_then(|len| video.address.checked_add(len))
                .is_none()
        {
            return;
        }
        let canvas = Canvas(video);
        let panel_w = w.min(760).saturating_sub(48);
        let px = w.saturating_sub(panel_w) / 2;
        let header_y = (h.saturating_sub(560) / 2).max(28);
        let list_y = header_y + 66;
        let max_visible = (h.saturating_sub(list_y + 110) / 48).clamp(1, 9);
        let scroll = state.selected.saturating_sub(max_visible - 1);
        let countdown = (state.countdown_active && state.timeout_secs > 0)
            .then_some((state.remaining_secs, state.timeout_secs));
        let previous = self.previous.as_ref().filter(|last| {
            last.video == video
                && last.firmware == state.firmware
                && last.count == state.count
                && w >= 640
                && h >= 400
        });

        if previous.is_none() {
            canvas.fill(0, 0, w, h, BG);
            canvas.fill(px, header_y, 6, 36, ORANGE);
            canvas.text(px + 20, header_y + 2, "Lumen Boot Manager", 2, INK);

            let badge = match state.firmware {
                Firmware::Uefi => "UEFI x86-64",
                Firmware::Bios => "BIOS x86-64",
            };
            let badge_w = badge.len() * 8 + 20;
            let bx = px + panel_w.saturating_sub(badge_w);
            canvas.border(bx, header_y + 4, badge_w, 26, LINE, CARD);
            canvas.text(bx + 10, header_y + 13, badge, 1, ORANGE);

            let sub = "Select an operating system or boot mode to start";
            canvas.text(px + 20, header_y + 26, sub, 1, MUTED);

            canvas.fill(px, header_y + 48, panel_w, 1, LINE);
        }

        for row_idx in 0..max_visible {
            let idx = scroll + row_idx;
            let Some(entry) = state.entries.get(idx).and_then(Option::as_ref) else {
                break;
            };
            if previous.is_some_and(|last| {
                last.scroll == scroll && (idx == last.selected) == (idx == state.selected)
            }) {
                continue;
            }
            let ry = list_y + row_idx * 48;
            let selected = idx == state.selected;
            canvas.border(
                px,
                ry,
                panel_w,
                42,
                if selected { ORANGE } else { LINE },
                if selected { CARD_SEL } else { CARD },
            );
            if selected {
                canvas.fill(px, ry, 5, 42, ORANGE);
            }

            let mut num = FixedStr::<4>::new();
            if idx < 9 {
                num.push_u64((idx + 1) as u64);
                num.push_str(".");
            } else {
                num.push_str(" ");
            }
            canvas.text(
                px + 14,
                ry + 9,
                num.as_str(),
                1,
                if selected { ORANGE } else { MUTED },
            );
            canvas.text(
                px + 38,
                ry + 8,
                entry.title.as_str(),
                1,
                if selected { INK } else { BODY },
            );
            canvas.text(px + 38, ry + 24, entry.detail.as_str(), 1, MUTED);
        }

        if previous.is_none_or(|last| last.countdown != countdown || last.error != state.error) {
            let status_y = h.saturating_sub(82);
            if previous.is_some() {
                canvas.fill(px, status_y, w - px, 20, BG);
            }
            if !state.error.is_empty() {
                canvas.text(px, status_y, state.error.as_str(), 1, BAD);
            } else if state.countdown_active && state.timeout_secs > 0 {
                let mut msg = FixedStr::<64>::from_text("Starting selected entry in ");
                msg.push_u64(u64::from(state.remaining_secs));
                msg.push_str("s  (press any key to pause)");
                canvas.text(px, status_y, msg.as_str(), 1, BODY);
                let bar_y = status_y + 16;
                canvas.fill(px, bar_y, panel_w, 4, LINE);
                let filled =
                    panel_w * usize::from(state.remaining_secs) / usize::from(state.timeout_secs);
                canvas.fill(px, bar_y, filled, 4, ORANGE);
            } else {
                canvas.text(
                    px,
                    status_y,
                    "Automatic boot paused. Press Enter to start the highlighted entry.",
                    1,
                    MUTED,
                );
            }
        }
        if previous.is_none_or(|last| last.french != state.french_kbd) {
            let foot_y = h.saturating_sub(36);
            canvas.fill(px, foot_y.saturating_sub(12), panel_w, 1, LINE);
            if previous.is_some() {
                canvas.fill(px, foot_y, w - px, 8, BG);
            }
            let kbd = if state.french_kbd {
                "F2 Keyboard: FR (AZERTY)"
            } else {
                "F2 Keyboard: US (QWERTY)"
            };
            canvas.text(
                px,
                foot_y,
                "Up/Down Select   Enter Boot   1-9 Start   Esc Pause",
                1,
                MUTED,
            );
            let kx = px + panel_w.saturating_sub(kbd.len() * 8);
            canvas.text(kx, foot_y, kbd, 1, BODY);
        }

        self.previous = Some(Frame {
            video,
            firmware: state.firmware,
            count: state.count,
            selected: state.selected,
            scroll,
            french: state.french_kbd,
            countdown,
            error: state.error,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        menu::{MenuKey, Target},
        PixelFormat,
    };
    use std::vec;

    #[test]
    fn incremental_draw_matches_repainting_without_touching_padding() {
        const STRIDE: usize = 652;
        let mut pixels = vec![0xdead_beef_u32; STRIDE * 480];
        let mut expected = pixels.clone();
        let video = Video {
            address: pixels.as_mut_ptr() as usize,
            width: 640,
            height: 480,
            stride: STRIDE,
            format: PixelFormat::Bgrx,
        };
        let reference = Video {
            address: expected.as_mut_ptr() as usize,
            ..video
        };
        let mut menu = MenuState::new(Firmware::Uefi, 11);
        for _ in 0..12 {
            menu.push("Lumen", "Setup", Target::Reboot);
        }
        let mut renderer = FramebufferMenu::default();
        for step in 0..10 {
            match step {
                0 => (),
                1 | 2 => {
                    menu.on_second_tick();
                }
                3 | 4 => {
                    menu.on_key(MenuKey::Down);
                }
                5 => {
                    menu.on_key(MenuKey::F2);
                }
                6 => {
                    menu.set_default(11);
                }
                7 => {
                    menu.on_key(MenuKey::Down);
                }
                8 => menu.set_error("Boot failed"),
                _ => {
                    menu.on_key(MenuKey::Escape);
                }
            }
            unsafe {
                renderer.draw(&menu, video);
                FramebufferMenu::default().draw(&menu, reference);
            }
            assert!(pixels == expected, "frame {step}");
        }
        assert!(pixels
            .chunks_exact(STRIDE)
            .all(|row| row[640..].iter().all(|&p| p == 0xdead_beef)));
    }

    #[test]
    fn countdown_does_not_repaint_static_regions() {
        let mut pixels = vec![0u32; 800 * 600];
        let video = Video {
            address: pixels.as_mut_ptr() as usize,
            width: 800,
            height: 600,
            stride: 800,
            format: PixelFormat::Bgrx,
        };
        let mut menu = MenuState::new(Firmware::Bios, 3);
        menu.push("Lumen", "Setup", Target::Reboot);
        let mut renderer = FramebufferMenu::default();
        unsafe { renderer.draw(&menu, video) };
        pixels.fill(u32::MAX);
        menu.on_second_tick();
        unsafe { renderer.draw(&menu, video) };
        let touched = pixels.iter().filter(|&&p| p != u32::MAX).count();
        assert!(touched > 0 && touched <= 800 * 20);
    }
}
