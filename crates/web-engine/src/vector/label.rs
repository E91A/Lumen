use super::{number, Style, Viewport};
use alloc::string::String;
use roxmltree::Node;
use tiny_skia::Pixmap;

pub(crate) struct Label {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub anchor: f32,
    pub color: u32,
}

fn shift(view: Viewport, node: Node, axis: &str, size: f32) -> Option<f32> {
    let s = node.attribute(axis).map(str::trim).unwrap_or("0");
    if let Some(em) = s.strip_suffix("em") {
        return Some(number(em)? * size);
    }
    view.coordinate(Some(s), axis)
}

impl Label {
    pub(super) fn read(node: Node, style: Style, view: Viewport, canvas: &Pixmap) -> Option<Self> {
        let m = view.matrix;
        if m.sx <= 0.0
            || m.sy <= 0.0
            || m.kx != 0.0
            || m.ky != 0.0
            || node.children().any(|n| n.is_element())
        {
            return None;
        }
        let raw = node.text()?.trim();
        if raw.is_empty()
            || raw.len() > 192
            || raw.contains(|c: char| {
                c.is_control() && !c.is_ascii_whitespace()
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return None;
        }
        let x =
            view.coordinate(node.attribute("x"), "x")? + shift(view, node, "dx", style.font_size)?;
        let y =
            view.coordinate(node.attribute("y"), "y")? + shift(view, node, "dy", style.font_size)?;
        let x = (x * m.sx + m.tx) / canvas.width() as f32;
        let y = (y * m.sy + m.ty) / canvas.height() as f32;
        let size = style.font_size * m.sy / canvas.height() as f32;
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) || !(0.0..=2.0).contains(&size) {
            return None;
        }
        let mut text = String::new();
        for part in raw.split_ascii_whitespace() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(part);
        }
        Some(Self {
            text,
            x,
            y,
            size,
            anchor: style.anchor,
            color: style.text_color()?,
        })
    }
}
