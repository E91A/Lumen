use super::{
    view::{Action, View},
    App, Context, Slot,
};
use crate::{
    fixed::Text,
    text,
    ui::{Font, Rect, Symbol},
};

fn size(kib: usize) -> Text<24> {
    if kib < 1024 {
        return text!(24, "{} KiB", kib);
    }
    let rounded = (kib * 10 + 512) / 1024;
    text!(24, "{}.{} MiB", rounded / 10, rounded % 10)
}

pub fn draw(v: &mut View<'_, '_>, area: Rect, ctx: &Context<'_>) {
    let t = v.theme;
    let s = ctx.stats;
    let r = area.inset(26);
    v.c.text(r.x, r.y - 4, "Memory", Font::Large, t.ink);
    let secs = ctx.ticks / 100;
    let uptime = text!(
        64,
        "Uptime   {:02}:{:02}:{:02}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    );
    v.c.text(
        r.right() - Font::Code.width(uptime.as_str()),
        r.y + 2,
        uptime.as_str(),
        Font::Code,
        t.muted,
    );

    let ram = r.at(0, 39, r.w, 12);
    let used =
        (s.committed_kib * r.w as usize / (s.memory_mib * 1024).max(1)).min(r.w as usize) as i32;
    v.c.round(ram, 6, t.control);
    v.c.round(ram.at(0, 0, used, ram.h), 6, t.accent);
    let line = text!(
        96,
        "{} in use    /    {} MiB detected",
        size(s.committed_kib).as_str(),
        s.memory_mib
    );
    v.c.text(r.x, r.y + 63, line.as_str(), Font::Body, t.body);
    let peak = text!(48, "Peak   {}", size(s.peak_kib).as_str());
    v.c.text(
        r.right() - Font::Body.width(peak.as_str()),
        r.y + 63,
        peak.as_str(),
        Font::Body,
        t.muted,
    );

    let groups = ctx.memory_groups();
    for (i, title) in ["System", "Browser & web", "Windows apps"]
        .into_iter()
        .enumerate()
    {
        let col = r.at(i as i32 * r.w / 3, 99, r.w / 3, 59);
        v.c.text(col.x, col.y, title, Font::SmallBold, t.muted);
        v.c.text(
            col.x,
            col.y + 21,
            size(groups[i]).as_str(),
            Font::Large,
            t.ink,
        );
    }
    v.c.fill(r.at(0, 168, r.w, 1), t.line);
    v.c.text(r.x, r.y + 184, "Running programs", Font::Strong, t.ink);
    let mut y = 210;
    for slot in Slot::ALL {
        let task = ctx.task(slot);
        if !task.state.active() {
            continue;
        }
        let row = r.at(0, y, r.w, 34);
        let icon = row.at(0, 0, 23, 34);
        if !v.c.program_icon(icon, task.icon) {
            v.c.symbol(Symbol::Apps, icon, 18, t.muted);
        }
        let title = ctx.label(slot);
        let target = if task.surface.is_some() {
            Some(App::Program(slot))
        } else if ctx.terminal == Some(slot) {
            Some(App::Terminal)
        } else {
            None
        };
        let hot = target.is_some_and(|app| v.bind(row.at(0, 0, r.w - 82, 34), Action::Show(app)));
        v.c.truncate(
            row.at(32, 0, r.w - 331, 34),
            title.as_str(),
            Font::Body,
            if hot { t.accent } else { t.ink },
        );
        let pid = text!(24, "PID {}", task.pid);
        v.c.truncate(
            row.at(r.w - 281, 0, 94, 34),
            pid.as_str(),
            Font::Small,
            t.muted,
        );
        let bytes = size(task.backing_kib);
        v.c.text(
            row.right() - 93 - Font::Code.width(bytes.as_str()),
            row.y + 9,
            bytes.as_str(),
            Font::Code,
            t.body,
        );
        v.button(
            row.at(r.w - 70, 2, 70, 30),
            "Stop",
            Action::Stop(slot),
            false,
        );
        y += 35;
    }
    if !ctx.busy() {
        v.c.text(
            r.x,
            r.y + 222,
            "No Windows programs running",
            Font::Body,
            t.muted,
        );
    }
    if r.h - y >= 39 {
        let row = r.at(0, r.h - 36, r.w, 36);
        v.c.symbol(Symbol::Shield, row.at(0, 0, 22, row.h), 18, t.good);
        v.c.truncate(
            row.at(32, 0, row.w - 35, row.h),
            "Each program has private memory and temporary files.",
            Font::Small,
            t.muted,
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn memory_units_have_no_float_dependency() {
        for (kib, label) in [
            (0, "0 KiB"),
            (320, "320 KiB"),
            (1024, "1.0 MiB"),
            (1536, "1.5 MiB"),
            (2047, "2.0 MiB"),
        ] {
            assert_eq!(super::size(kib).as_str(), label);
        }
    }
}
