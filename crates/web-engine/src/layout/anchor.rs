use super::Measured;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Placement {
    source: u16,
    x: Option<Axis>,
    y: Option<Axis>,
}

#[derive(Deserialize)]
struct Axis {
    from: u8,
    to: u8,
    shift: i32,
}

impl Axis {
    fn origin(&self, start: i32, span: i32, size: i32) -> Option<i32> {
        if self.from > 2 || self.to > 2 || self.shift.unsigned_abs() > 240_000 {
            return None;
        }
        let offset = (span * i32::from(self.from) - size * i32::from(self.to)) / 2;
        start.checked_add(offset)?.checked_add(self.shift)
    }
}

impl Placement {
    pub(super) fn apply(&self, previous: &[Measured], panel: &mut Measured) -> Option<()> {
        let source = previous.get(usize::from(self.source))?.area;
        if let Some(axis) = &self.x {
            let x = axis
                .origin(source.x, source.w, panel.area.w)?
                .clamp(-8192, 8192);
            panel.inner.x += x - panel.area.x;
            panel.area.x = x;
            panel.right = x + panel.area.w;
        }
        if let Some(axis) = &self.y {
            let y = axis
                .origin(source.y, source.h, panel.area.h)?
                .clamp(-120000, 120000);
            panel.inner.y += y - panel.area.y;
            panel.area.y = y;
            panel.bottom = y + panel.area.h;
        }
        Some(())
    }
}
