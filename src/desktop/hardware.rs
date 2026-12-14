use super::{
    view::{Action, View},
    Context,
};
use crate::{
    devices::Resolution,
    text,
    ui::{Font, Rect, Symbol},
};

fn heading(v: &mut View<'_, '_>, r: Rect, title: &str, icon: Symbol) {
    v.c.symbol(icon, r.at(0, 0, 24, 28), 20, v.theme.body);
    v.c.text(r.x + 34, r.y + 4, title, Font::Strong, v.theme.ink);
}

pub fn draw(v: &mut View<'_, '_>, area: Rect, ctx: &Context<'_>, link: &str) {
    let r = area.inset(24);
    let t = v.theme;
    let d = ctx.stats.devices;
    heading(v, r, "Display", Symbol::Display);
    let label = text!(
        96,
        "{}     ·     {} × {}     ·     {}-bit color",
        d.graphics,
        d.width,
        d.height,
        d.bits
    );
    v.c.truncate(
        r.at(34, 30, r.w - 34, 25),
        label.as_str(),
        Font::Body,
        t.body,
    );
    if d.modes {
        let count = if d.full_hd { 5 } else { 3 };
        let width = 116.min((r.w - 38) / count);
        let group = r.at(34, 64, width * count + 4, 34);
        v.c.round(group, 7, t.control);
        for (i, mode) in Resolution::ALL.into_iter().take(count as usize).enumerate() {
            let (w, h) = mode.size();
            let title = text!(32, "{} × {}", w, h);
            let active = (w, h) == (d.width, d.height);
            v.option(
                group.at(2 + i as i32 * width, 2, width, 30),
                title.as_str(),
                active,
                if active {
                    Action::Focus
                } else {
                    Action::Resolution(mode)
                },
            );
        }
    } else {
        v.c.text(
            r.x + 34,
            r.y + 72,
            "The display mode is set at boot.",
            Font::Body,
            t.muted,
        );
    }
    v.c.fill(r.at(0, 119, r.w, 1), t.line);
    let sound = r.at(0, 136, r.w, 72);
    heading(v, sound, "Audio output", Symbol::Speaker);
    let name = text!(72, "{}   ·   Stereo, 48 kHz", d.sound.unwrap_or_default());
    let label = if d.sound.is_some() {
        name.as_str()
    } else {
        "No supported audio output"
    };
    v.c.truncate(sound.at(34, 30, r.w - 308, 26), label, Font::Body, t.body);
    if d.sound.is_some() {
        let policy = if d.app_audio {
            "App audio on"
        } else {
            "App audio off"
        };
        v.button(
            sound.at(r.w - 258, 12, 131, 34),
            policy,
            Action::AppAudio,
            d.app_audio,
        );
        v.button(
            sound.at(r.w - 117, 12, 117, 34),
            "Test sound",
            Action::Sound,
            false,
        );
    }
    v.c.fill(r.at(0, 210, r.w, 1), t.line);
    let network = r.at(0, 228, r.w, 98);
    heading(v, network, "Network", Symbol::Wifi);
    let connection = match d.transport {
        Some(name) => text!(92, "{}   ·   Private browser connection", name),
        None if d.network_adapter => text!(92, "Browser connection is disabled."),
        None => text!(92, "Only offline pages are available."),
    };
    v.c.truncate(
        network.at(34, 33, network.w - 212, 24),
        connection.as_str(),
        Font::Body,
        t.body,
    );
    if d.transport.is_some() {
        v.tool(
            network.at(network.w - 167, 6, 33, 33),
            Action::Web(super::browser::Web::CheckLink),
            Symbol::Reload,
            18,
            false,
        );
    }
    v.c.truncate(
        network.at(34, 54, network.w - 48, 24),
        link,
        Font::Body,
        t.muted,
    );
    v.button(
        network.at(network.w - 127, 6, 127, 33),
        "Open browser",
        Action::Show(super::App::Browser),
        false,
    );
    let info = text!(
        100,
        "{} PCI functions     ·     Display  {:04x}:{:04x}",
        d.count,
        d.display_id.0,
        d.display_id.1
    );
    v.c.fill(r.at(0, r.h - 36, r.w, 1), t.line);
    v.c.text(r.x, r.bottom() - 20, info.as_str(), Font::Small, t.muted);
}
