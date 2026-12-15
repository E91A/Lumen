use super::{Browse, Browser, Context, Item, Kind};
use crate::desktop::App;
use crate::{
    compat::{abi::Abi, pe},
    desktop::{
        editor::lines::Lines,
        view::{Action, View},
        Desktop,
    },
    text,
    ui::{wallpaper, Font, Symbol},
};

const NOTE_ROWS: usize = 14;
const TEXT_WIDTH: i32 = 486;

impl Browser {
    pub(super) fn scroll_preview(&mut self, text: &str, delta: i32) {
        let rows = Lines::new(text, TEXT_WIDTH, Font::Text).count();
        self.preview_offset = self
            .preview_offset
            .saturating_add_signed(delta as isize)
            .min(rows.saturating_sub(NOTE_ROWS));
    }
}

impl Desktop {
    pub(in crate::desktop) fn preview(&self, v: &mut View<'_, '_>, ctx: &Context<'_>, item: Item) {
        if let Some(scan) = item.scan_result(ctx) {
            self.file_scan(v, ctx, item, scan);
            return;
        }
        let t = v.theme;
        let h = match item {
            Item::Wallpaper(_) => 435,
            Item::Note(_) | Item::Stored(_, Kind::Text | Kind::Html) => 446,
            Item::Executable(_) | Item::Saved(_) | Item::Stored(_, Kind::Executable) => 272,
            Item::Stored(_, _) => return,
        };
        let r = self
            .screen
            .at((self.screen.w - 548) / 2, (self.screen.h - h) / 2, 548, h);
        let name = item.name(&self.profile, ctx);
        v.c.tint(self.screen, 0x030304, 90);
        v.c.shadow(r, 11);
        v.c.border(r, 11, t.line, t.surface);
        v.bind(r, Action::Focus);
        let glyph = r.at(16, 0, 24, 52);
        if !item.artwork(v.c, glyph, ctx) {
            v.c.symbol(item.icon(), glyph, 20, t.body);
        }
        v.c.truncate(
            r.at(49, 0, r.w - 110, 52),
            name.as_str(),
            Font::Strong,
            t.ink,
        );
        v.tool(
            r.at(r.w - 48, 9, 36, 34),
            Action::Dismiss,
            Symbol::Close,
            18,
            false,
        );
        v.c.fill(r.at(1, 51, r.w - 2, 1), t.line);
        let action = Self::preview_action(item, ctx);
        match item {
            Item::Wallpaper(i) => wallpaper::draw(v.c, r.at(18, 68, 512, 320), i),
            Item::Note(i) | Item::Stored(i, Kind::Text | Kind::Html) => {
                let text = if matches!(item, Item::Note(_)) {
                    self.profile.notes()[i].body.as_str()
                } else {
                    ctx.media
                        .text
                        .filter(|(id, _)| *id == i)
                        .map(|(_, text)| text)
                        .unwrap_or_default()
                };
                if text.is_empty() {
                    v.c.label(
                        r.at(14, 150, r.w - 28, 72),
                        "Empty document",
                        Font::Text,
                        t.muted,
                    );
                }
                let rows = Lines::new(text, TEXT_WIDTH, Font::Text).count();
                let first = self
                    .files
                    .preview_offset
                    .min(rows.saturating_sub(NOTE_ROWS));
                if rows > NOTE_ROWS {
                    let track = r.at(r.w - 18, 72, 4, NOTE_ROWS as i32 * 22);
                    let h = (track.h * NOTE_ROWS as i32 / rows as i32).max(10);
                    let y = (track.h - h) * first as i32 / (rows - NOTE_ROWS) as i32;
                    v.c.round(track, 2, t.control);
                    v.c.round(track.at(0, y, 4, h), 2, t.muted);
                    if first > 0 {
                        v.tool(
                            r.at(r.w - 226, r.h - 41, 31, 31),
                            Action::Browse(Browse::PreviewScroll(-12)),
                            Symbol::Up,
                            16,
                            false,
                        );
                    }
                    if first + NOTE_ROWS < rows {
                        v.tool(
                            r.at(r.w - 190, r.h - 41, 31, 31),
                            Action::Browse(Browse::PreviewScroll(12)),
                            Symbol::Down,
                            16,
                            false,
                        );
                    }
                }
                for (n, line) in Lines::new(text, TEXT_WIDTH, Font::Text)
                    .skip(first)
                    .take(NOTE_ROWS)
                    .enumerate()
                {
                    v.c.text(
                        r.x + 24,
                        r.y + 72 + 22 * n as i32,
                        line.text,
                        Font::Text,
                        t.body,
                    );
                }
            }
            Item::Stored(_, Kind::Other | Kind::Folder | Kind::Volume) => return,
            Item::Executable(i) | Item::Saved(i) | Item::Stored(i, Kind::Executable) => {
                let details = match item {
                    Item::Executable(_) => ctx.details.get(i).copied(),
                    Item::Saved(_) => ctx.media.installed(i),
                    _ => ctx.media.program(i),
                };
                match details.unwrap_or(Err(pe::Error::Integrity)) {
                    Ok(info) => {
                        let arch = match info.abi {
                            Abi::X86 => "32-bit",
                            Abi::X64 => "64-bit",
                        };
                        let label = text!(
                            96,
                            "{} Windows {}",
                            arch,
                            if info.graphical {
                                "app"
                            } else {
                                "console program"
                            }
                        );
                        v.c.text(r.x + 24, r.y + 75, label.as_str(), Font::Heading, t.ink);
                        let status = text!(
                            96,
                            "Imports resolved  ·  {} Windows functions linked",
                            info.services
                        );
                        v.c.text(r.x + 24, r.y + 114, status.as_str(), Font::Body, t.good);
                        if ctx.media.dependencies.is_empty() {
                            v.c.text(
                                r.x + 24,
                                r.y + 150,
                                "Private memory and temporary files only.",
                                Font::Body,
                                t.body,
                            );
                        } else {
                            let dlls = text!(288, "Also runs   {}", ctx.media.dependencies);
                            v.c.truncate(
                                r.at(24, 144, r.w - 48, 28),
                                dlls.as_str(),
                                Font::Body,
                                t.body,
                            );
                        }
                        v.c.text(
                            r.x + 24,
                            r.y + 176,
                            "No access to notes, the network or physical devices.",
                            Font::Body,
                            t.muted,
                        );
                    }
                    Err(e) => {
                        v.c.text(
                            r.x + 24,
                            r.y + 75,
                            "This program cannot run in Lumen",
                            Font::Heading,
                            t.ink,
                        );
                        let reason = text!(180, "{}", e);
                        v.c.truncate(
                            r.at(24, 110, r.w - 48, 32),
                            reason.as_str(),
                            Font::Body,
                            t.bad,
                        );
                        let (a, b) = match e {
                            pe::Error::Driver => (
                                "Lumen cannot load Windows drivers.",
                                "Open Games for compatibility details.",
                            ),
                            pe::Error::MissingLibrary(_) => (
                                "Keep the original program and its DLLs together.",
                                "Only use libraries from the program’s publisher.",
                            ),
                            pe::Error::Missing(_) => (
                                "This program needs a Windows function that",
                                "Lumen does not yet provide.",
                            ),
                            pe::Error::Blocked => (
                                "This file is on Lumen’s local blocklist.",
                                "It has not been started.",
                            ),
                            pe::Error::Integrity => (
                                "The program no longer matches its checksum.",
                                "Use a fresh copy from a trusted source.",
                            ),
                            _ => (
                                "Check the original file and system requirements.",
                                "The program has not been started.",
                            ),
                        };
                        v.c.text(r.x + 24, r.y + 150, a, Font::Body, t.body);
                        v.c.text(r.x + 24, r.y + 176, b, Font::Body, t.muted);
                    }
                }
            }
        }
        let status = text!(
            64,
            "{}   ·   {}",
            item.kind(),
            item.size(&self.profile, ctx).as_str()
        );
        let store = self.can_store(item, ctx);
        if store {
            v.button(
                r.at(r.w - 314, h - 42, 158, 32),
                "Save to Programs",
                Action::SaveProgram,
                false,
            );
        }
        v.c.truncate(
            r.at(20, h - 47, if store { 205 } else { 280 }, 42),
            status.as_str(),
            Font::Small,
            t.muted,
        );
        let label = match action {
            Action::Dismiss => "Close",
            Action::Show(App::Games) => "Open Games",
            _ if matches!(item, Item::Wallpaper(_)) => "Set wallpaper",
            _ => item.verb(),
        };
        v.button(r.at(r.w - 146, h - 42, 128, 32), label, action, true);
    }

    pub(in crate::desktop) fn preview_action(item: Item, ctx: &Context<'_>) -> Action {
        if item.scan_result(ctx).is_some() {
            return Action::Dismiss;
        }
        match item {
            Item::Saved(i) if !matches!(ctx.media.installed(i), Some(Ok(_))) => Action::Dismiss,
            Item::Stored(i, Kind::Executable) => match ctx.media.program(i) {
                Some(Ok(_)) => Action::File(item),
                Some(Err(pe::Error::Driver)) => Action::Show(App::Games),
                _ => Action::Dismiss,
            },
            Item::Stored(_, Kind::Html) => Action::File(item),
            Item::Stored(_, _) => Action::Dismiss,
            Item::Executable(i) => match ctx.details.get(i) {
                Some(Ok(_)) => Action::File(item),
                Some(Err(pe::Error::Driver)) => Action::Show(App::Games),
                _ => Action::Dismiss,
            },
            _ => Action::File(item),
        }
    }
}
