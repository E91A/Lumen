use super::{Context, Item};
use crate::{
    compat::guard::{Scan, SIGNATURE_COUNT},
    desktop::{
        view::{Action, View},
        Desktop,
    },
    text,
    ui::{Font, Symbol},
};

impl Item {
    pub(in crate::desktop) fn scan_index(self) -> Option<usize> {
        match self {
            Self::Stored(id, kind) if !kind.container() => Some(id),
            _ => None,
        }
    }

    pub(super) fn scan_result(self, ctx: &Context<'_>) -> Option<Scan> {
        let index = self.scan_index()?;
        ctx.media
            .scan
            .filter(|(id, _)| *id == index)
            .map(|(_, report)| report)
    }
}

impl Desktop {
    pub(super) fn file_scan(
        &self,
        v: &mut View<'_, '_>,
        ctx: &Context<'_>,
        item: Item,
        scan: Scan,
    ) {
        let t = v.theme;
        let w = 512;
        let h = 326;
        let r = self
            .screen
            .at((self.screen.w - w) / 2, (self.screen.h - h) / 2, w, h);
        let x = r.x + 24;
        v.c.tint(self.screen, 0x030304, 90);
        v.c.shadow(r, 11);
        v.c.border(r, 11, t.line, t.surface);
        v.bind(r, Action::Focus);
        v.c.symbol(Symbol::Shield, r.at(16, 0, 26, 52), 20, t.body);
        v.c.text(x + 26, r.y + 17, "File scan", Font::Strong, t.ink);
        v.tool(
            r.at(w - 48, 9, 36, 34),
            Action::Dismiss,
            Symbol::Close,
            18,
            false,
        );
        v.c.fill(r.at(1, 51, w - 2, 1), t.line);
        let (title, details, color) = if scan.blocked() {
            (
                "File blocked",
                "This file matches a known signature. Do not run it.",
                t.bad,
            )
        } else {
            (
                "No signature matched",
                "New or modified malware can still go undetected.",
                t.ink,
            )
        };
        v.c.text(x, r.y + 70, title, Font::Heading, color);
        v.c.text(x, r.y + 102, details, Font::Body, t.body);
        v.c.truncate(
            r.at(24, 141, w - 48, 23),
            item.name(&self.profile, ctx).as_str(),
            Font::Bold,
            t.ink,
        );
        let size = item.size(&self.profile, ctx);
        let label = text!(76, "{}   ·   {}   ·   SHA-256", item.kind(), size.as_str());
        v.c.text(x, r.y + 166, label.as_str(), Font::Small, t.muted);
        let hash = scan.hex();
        let (first, second) = hash.as_str().split_at(32);
        for (i, line) in [first, second].into_iter().enumerate() {
            v.c.text(x, r.y + 194 + i as i32 * 21, line, Font::Mono, t.body);
        }
        v.c.fill(r.at(1, 258, w - 2, 1), t.line);
        let notice = text!(80, "Checked locally against {} signatures", SIGNATURE_COUNT);
        v.c.truncate(
            r.at(24, 268, w - 174, 46),
            notice.as_str(),
            Font::Small,
            t.muted,
        );
        v.button(r.at(w - 132, 274, 108, 34), "Close", Action::Dismiss, true);
    }
}
