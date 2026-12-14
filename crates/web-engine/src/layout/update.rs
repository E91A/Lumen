use super::{Bounds, Builder, Item, Node};
use lumen_page_wire::{Frame, Mark};

pub(super) struct Target {
    pub id: u16,
    pub area: Bounds,
    pub start: Mark,
    pub end: Mark,
}

pub(super) enum Layer {
    Field(Target),
    Links(Mark, Mark),
}

pub(super) struct Retained {
    pub list: Builder,
    pub layer: Layer,
}

pub(super) fn ring(out: &mut Builder, r: Bounds) -> Option<()> {
    if r.x + r.w <= 8192 && r.y + r.h <= 119800 && r.w > 3 && r.h > 3 {
        for area in [
            Bounds { h: 2, ..r },
            Bounds {
                y: r.y + r.h - 2,
                h: 2,
                ..r
            },
            Bounds { w: 2, ..r },
            Bounds {
                x: r.x + r.w - 2,
                w: 2,
                ..r
            },
        ] {
            out.push(Item::Box {
                area,
                color: 0xff3983d8,
                radius: 1,
            })?;
        }
    }
    Some(())
}

impl Retained {
    pub fn focus(&mut self, id: u16) -> Option<&[u8]> {
        let Layer::Links(start, end) = &mut self.layer else {
            return None;
        };
        self.list.set_focus(id);
        let frame = Frame::parse(self.list.checked()?)?;
        let area = frame
            .focused()
            .and_then(|(r, url)| (!url.is_empty()).then_some(r));
        self.list.replace(*start, end, |out| {
            if let Some(area) = area {
                ring(out, area)?;
            }
            Some(())
        })?;
        self.list.checked()
    }

    pub fn edit(&mut self, node: &Node) -> Option<&[u8]> {
        let field = node.field.as_ref()?;
        let Layer::Field(t) = &mut self.layer else {
            return None;
        };
        if t.id == 0
            || node.node != t.id
            || node.runs.len() != 1
            || node.runs[0].text.len() > 4 * 4096
        {
            return None;
        }
        self.list.replace(t.start, &mut t.end, |commands| {
            field.paint(commands, node, t.area)
        })?;
        self.list.checked()
    }
}
