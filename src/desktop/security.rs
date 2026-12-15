use super::{
    view::{Action, View},
    Context,
};
use crate::{
    text,
    ui::{Font, Rect, Symbol},
};

pub fn draw(v: &mut View<'_, '_>, area: Rect, ctx: &Context<'_>) {
    let t = v.theme;
    let r = area.inset(24);
    let report = ctx.stats.checks;
    v.c.text(r.x, r.y, "Protection", Font::Large, t.ink);
    let status = if report.failed == 0 {
        text!(96, "{} catalog checks passed", report.checked)
    } else {
        text!(96, "{} programs failed verification", report.failed)
    };
    let mark = if report.failed == 0 { t.good } else { t.bad };
    v.c.symbol(Symbol::Shield, r.at(0, 39, 22, 32), 20, mark);
    v.c.truncate(
        r.at(31, 39, r.w - 186, 32),
        status.as_str(),
        Font::Strong,
        t.body,
    );
    v.button(
        r.at(r.w - 138, 39, 138, 32),
        "Verify files",
        Action::Verify,
        false,
    );
    let policy = text!(
        112,
        "{} signatures. Select a drive file and press Ctrl + I to scan.",
        crate::compat::guard::SIGNATURE_COUNT
    );
    let storage = match (ctx.stats.writable, ctx.stats.encrypted) {
        (false, _) if ctx.stats.live => ("Live desktop", "Changes last until you shut down."),
        (false, _) => (
            "Storage unavailable",
            "Your changes may be lost when you exit.",
        ),
        (true, true) => (
            "Encrypted notes, settings and saved apps",
            "Your Lumen passphrase unlocks this profile.",
        ),
        (true, false) => ("Test storage", "This test profile is unencrypted."),
    };
    let admission = ("Offline file scanning", policy.as_str());
    let entries = [
        storage,
        admission,
        (
            "Run once",
            "Lumen checks file integrity and asks before running external apps.",
        ),
        (
            "App isolation",
            "No network, personal folders, raw devices or access to notes.",
        ),
    ];
    let step = ((r.h - 87) / 4).min(83);
    for (i, (name, detail)) in entries.into_iter().enumerate() {
        let row = r.at(0, 87 + i as i32 * step, r.w, step);
        let y = (step - 43) / 2;
        v.c.fill(row.at(0, 0, r.w, 1), t.line);
        let color = if i == 0 && !ctx.stats.writable {
            t.bad
        } else {
            t.ink
        };
        v.c.text(row.x, row.y + y, name, Font::Bold, color);
        v.c.truncate(row.at(0, y + 23, row.w, 21), detail, Font::Body, t.body);
    }
}
