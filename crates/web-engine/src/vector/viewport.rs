use super::{number, view_box};
use roxmltree::Node;
use svgtypes::{Align, AspectRatio};
use tiny_skia::{FillRule, Mask, PathBuilder, Pixmap, Rect, Transform};

#[derive(Clone, Copy)]
pub(super) struct Viewport {
    pub matrix: Transform,
    size: [f32; 2],
    level: u8,
}

fn alignment(value: Align) -> [f32; 2] {
    use Align::*;
    let x = match value {
        XMidYMin | XMidYMid | XMidYMax => 0.5,
        XMaxYMin | XMaxYMid | XMaxYMax => 1.0,
        _ => 0.0,
    };
    let y = match value {
        XMinYMid | XMidYMid | XMaxYMid => 0.5,
        XMinYMax | XMidYMax | XMaxYMax => 1.0,
        _ => 0.0,
    };
    [x, y]
}

fn dimension(text: Option<&str>, fallback: f32, base: f32) -> Option<f32> {
    let Some(text) = text.map(str::trim).filter(|s| *s != "auto") else {
        return Some(fallback);
    };
    if let Some(percent) = text.strip_suffix('%') {
        let v = number(percent)? * base / 100.0;
        (v.abs() <= 1_000_000.0).then_some(v)
    } else {
        number(text)
    }
}

impl Viewport {
    pub fn root(node: Node, size: [f32; 2], pixels: [u32; 2]) -> Option<Self> {
        Self {
            matrix: Transform::from_scale(pixels[0] as f32 / size[0], pixels[1] as f32 / size[1]),
            size,
            level: 0,
        }
        .fit(node)
    }

    fn fit(mut self, node: Node) -> Option<Self> {
        let Some(value) = node.attribute("viewBox") else {
            return Some(self);
        };
        let [x, y, w, h] = view_box(value)?;
        let ratio = node
            .attribute("preserveAspectRatio")
            .and_then(|s| s.parse::<AspectRatio>().ok())
            .unwrap_or_default();
        let [width, height] = self.size;
        let (mut sx, mut sy) = (width / w, height / h);
        if ratio.align != Align::None {
            sx = if ratio.slice { sx.max(sy) } else { sx.min(sy) };
            sy = sx;
        }
        let [ax, ay] = alignment(ratio.align);
        let tx = (width - w * sx) * ax - x * sx;
        let ty = (height - h * sy) * ay - y * sy;
        self.matrix = self
            .matrix
            .pre_concat(Transform::from_row(sx, 0.0, 0.0, sy, tx, ty));
        self.size = [width / sx, height / sy];
        self.matrix.is_valid().then_some(self)
    }

    pub fn coordinate(self, value: Option<&str>, name: &str) -> Option<f32> {
        let [w, h] = self.size;
        let base = match name {
            "y" | "y1" | "y2" | "cy" | "ry" | "height" | "dy" => h,
            "r" => libm::sqrtf(0.5 * (w * w + h * h)),
            _ => w,
        };
        dimension(value, 0.0, base)
    }

    pub fn nested(
        self,
        node: Node,
        target: &Pixmap,
        parent: Option<&Mask>,
    ) -> Option<(Self, Option<Mask>)> {
        if self.level >= 4 {
            return None;
        }
        let [width, height] = self.size;
        let x = dimension(node.attribute("x"), 0.0, width)?;
        let y = dimension(node.attribute("y"), 0.0, height)?;
        let w = dimension(node.attribute("width"), width, width)?;
        let h = dimension(node.attribute("height"), height, height)?;
        let rect = Rect::from_xywh(x, y, w, h)?;
        if rect.is_empty() {
            return None;
        }
        let child = Self {
            matrix: self.matrix.pre_translate(x, y),
            size: [w, h],
            level: self.level + 1,
        }
        .fit(node)?;
        if node.attribute("overflow") == Some("visible") {
            return Some((child, None));
        }
        let extent = rect.transform(self.matrix)?;
        if extent.right() <= 0.0
            || extent.bottom() <= 0.0
            || extent.left() >= target.width() as f32
            || extent.top() >= target.height() as f32
            || [extent.top(), extent.left(), extent.right(), extent.bottom()]
                .iter()
                .any(|v| v.abs() > 16384.0)
        {
            return None;
        }
        let mut mask = Mask::new(target.width(), target.height())?;
        let path = PathBuilder::from_rect(rect);
        mask.fill_path(&path, FillRule::Winding, false, self.matrix);
        if let Some(parent) = parent {
            for (p, &q) in mask.data_mut().iter_mut().zip(parent.data()) {
                *p &= q;
            }
        }
        Some((child, Some(mask)))
    }
}
