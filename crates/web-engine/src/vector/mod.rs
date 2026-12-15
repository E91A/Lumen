mod label;
mod path;
use alloc::vec::Vec;
pub(super) use label::Label;
mod style;
mod viewport;

use roxmltree::{Document, Node, ParsingOptions};
use style::{Sheet, Style};
use tiny_skia::{Mask, Pixmap, Transform};
use viewport::Viewport;

fn number(text: &str) -> Option<f32> {
    let s = text.trim();
    let value = s.strip_suffix("px").unwrap_or(s).parse::<f32>().ok()?;
    (value.abs() <= 1_000_000.0).then_some(value)
}

fn transform(value: Option<&str>) -> Option<Transform> {
    let Some(s) = value else {
        return Some(Transform::identity());
    };
    if s.len() > 1024 {
        return None;
    }
    let v = s.parse::<svgtypes::Transform>().ok()?;
    let t = Transform::from_row(
        v.a as f32, v.b as f32, v.c as f32, v.d as f32, v.e as f32, v.f as f32,
    );
    t.is_valid().then_some(t)
}

fn view_box(s: &str) -> Option<[f32; 4]> {
    let mut list = svgtypes::NumberListParser::from(s);
    let mut v = [0.0; 4];
    for item in &mut v {
        *item = list.next()?.ok()? as f32;
        if !item.is_finite() || item.abs() > 1_000_000.0 {
            return None;
        }
    }
    (list.next().is_none() && v[2] > 0.0 && v[3] > 0.0).then_some(v)
}

fn xml(mut s: &str) -> Option<&str> {
    s = s.strip_prefix('\u{feff}').unwrap_or(s).trim_start();

    if s.starts_with("<?xml ") {
        s = s.split_once("?>")?.1.trim_start();
    }
    while s.starts_with("<!--") {
        s = s.split_once("-->")?.1.trim_start();
    }
    if let Some(after) = s.strip_prefix("<!DOCTYPE svg PUBLIC ") {
        let (declaration, body) = after.split_once('>')?;
        if declaration.len() > 200
            || declaration.contains(['[', ']', '<', '&', '%'])
            || !declaration.starts_with("\"-//W3C//DTD SVG ")
            || !declaration.trim_end().ends_with(".dtd\"")
        {
            return None;
        }
        s = body.trim_start();
    }
    Some(s)
}

struct Canvas<'a, 'input> {
    target: Pixmap,
    labels: Vec<Label>,
    sheet: Sheet<'a, 'input>,
    viewports: usize,
    paths: usize,
    segments: usize,
    painted: bool,
}

impl<'a, 'input> Canvas<'a, 'input> {
    fn visit(
        &mut self,
        node: Node<'a, 'input>,
        parent: Style<'a>,
        mut view: Viewport,
        clip: Option<&Mask>,
        depth: u8,
    ) -> Option<()> {
        if depth > 16 {
            return None;
        }
        let Some(style) = parent.inherit(node, &self.sheet) else {
            return Some(());
        };
        let Some(local) = transform(node.attribute("transform")) else {
            return Some(());
        };
        view.matrix = view.matrix.pre_concat(local);
        let matrix = view.matrix;
        if !matrix.is_valid() {
            return Some(());
        }
        if matches!(node.tag_name().name(), "svg" | "g" | "a") {
            let mask = if depth > 0 && node.has_tag_name("svg") {
                self.viewports = self.viewports.checked_sub(1)?;
                let Some((child, mask)) = view.nested(node, &self.target, clip) else {
                    return Some(());
                };
                view = child;
                mask
            } else {
                None
            };
            for child in node.children().filter(Node::is_element) {
                self.visit(child, style, view, mask.as_ref().or(clip), depth + 1)?;
            }
        } else if node.has_tag_name("text") && self.labels.len() < 8 && clip.is_none() {
            if let Some(label) = Label::read(node, style, view, &self.target) {
                self.labels.push(label);
            }
        } else if matches!(
            node.tag_name().name(),
            "path" | "rect" | "ellipse" | "circle" | "line" | "polyline" | "polygon"
        ) {
            self.paths = self.paths.checked_sub(1)?;
            let Some(shape) = path::shape(node, view, self.segments.min(4096)) else {
                return Some(());
            };
            self.segments = self.segments.checked_sub(shape.len())?;
            let bounds = shape.bounds();
            let Some(screen) = bounds.transform(matrix) else {
                return Some(());
            };
            if [screen.left(), screen.top(), screen.right(), screen.bottom()]
                .iter()
                .any(|v| v.abs() > 16384.0)
            {
                return Some(());
            }
            if let Some(fill) = style.fill(&self.sheet, bounds) {
                self.target
                    .fill_path(&shape, &fill, style.rule, matrix, clip);
                self.painted = true;
            }
            if let Some((paint, stroke)) = style.stroke(&self.sheet, bounds) {
                let (sx, sy) = matrix.get_scale();
                if stroke.width * sx.max(sy) <= 2048.0 && shape.len() <= 1536 {
                    self.target
                        .stroke_path(&shape, &paint, &stroke, matrix, clip);
                    self.painted = true;
                }
            }
        }
        Some(())
    }
}

pub(super) struct Raster {
    pub natural: (usize, usize),
    pub pixels: Pixmap,
    pub labels: Vec<Label>,
}

#[cfg(test)]
fn draw(input: &str, budget: usize) -> Option<(usize, usize, Pixmap)> {
    let raster = rasterize(input, budget)?;
    Some((raster.natural.0, raster.natural.1, raster.pixels))
}

pub(super) fn rasterize(input: &str, budget: usize) -> Option<Raster> {
    if input.len() > 120 * 1024 || budget == 0 {
        return None;
    }
    let doc = Document::parse_with_options(
        xml(input)?,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 1024,
            entity_resolver: None,
        },
    )
    .ok()?;
    let root = doc.root_element();
    if !root.has_tag_name("svg") {
        return None;
    }
    let view = root.attribute("viewBox").and_then(view_box);
    let w = root.attribute("width").and_then(number);
    let h = root.attribute("height").and_then(number);
    let aspect = view.map(|v| v[2] / v[3]).unwrap_or(2.0);
    let width = w
        .or_else(|| h.map(|n| n * aspect))
        .or_else(|| view.map(|v| v[2]))
        .unwrap_or(300.0);
    let height = h.unwrap_or(width / aspect);
    if !(0.0 < width && width <= 2048.0 && 0.0 < height && height <= 2048.0) {
        return None;
    }
    let (nw, nh) = (
        (width + 0.5).max(1.0) as usize,
        (height + 0.5).max(1.0) as usize,
    );
    let limit = budget.min(48 * 1024);
    if limit < (nw * nh).min(1024) {
        return None;
    }
    let scale = libm::sqrtf(limit as f32 / (nw * nh) as f32).min(1.0);
    let (pw, ph) = (
        (nw as f32 * scale).max(1.0) as u32,
        (nh as f32 * scale).max(1.0) as u32,
    );
    if pw * ph > limit as u32 {
        return None;
    }
    let viewport = Viewport::root(root, [width, height], [pw, ph])?;
    let mut canvas = Canvas {
        target: Pixmap::new(pw, ph)?,
        labels: Vec::new(),
        sheet: Sheet::from(root),
        viewports: 64,
        paths: 192,
        segments: 8192,
        painted: false,
    };
    canvas.visit(root, Style::default(), viewport, None, 0)?;
    (canvas.painted || !canvas.labels.is_empty()).then_some(Raster {
        natural: (nw, nh),
        pixels: canvas.target,
        labels: canvas.labels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentage_shapes_use_the_closest_viewport() {
        let svg=br#"<svg width="40" height="20" viewBox="0 0 20 10">
        <rect width="100%" height="100%" fill="red"/>
        <svg x="50%" width="50%" height="100%"><rect x="20%" width="50%" height="50%" fill="blue"/></svg>
        <circle cx="25%" cy="50%" r="10%" fill="lime"/>
        </svg>"#;
        let (_, _, p) = draw(core::str::from_utf8(svg).unwrap(), 1024).unwrap();
        let sample = |x: usize, y: usize| &p.data()[(40 * y + x) * 4..(40 * y + x + 1) * 4];
        assert_eq!(sample(10, 10), [0, 255, 0, 255]);
        assert_eq!(sample(22, 4), [255, 0, 0, 255]);
        assert_eq!(sample(25, 4), [0, 0, 255, 255]);
        assert_eq!(sample(35, 4), [255, 0, 0, 255]);
        assert_eq!(sample(25, 12), [255, 0, 0, 255]);
    }

    #[test]
    fn shapes_paths_styles_and_alpha() {
        let svg = r#"<svg viewBox="0 0 40 20"><style>.water{fill:rgb(10,110,210)}</style>
        <g transform="translate(2 2)" class="water"><rect width="8" height="8"/>
        <circle cx="23" cy="12" r="4" fill="red" opacity=".5"/></g>
        <path d="M12,1 h6 v6 h-6 z" style="fill:lime"/>
        <path d="M30 1 a5 5 0 1 1 0 10 Z" fill="aqua"/></svg>"#;
        let (w, h, p) = draw(svg, 1024).unwrap();
        assert_eq!((w, h), (40, 20));
        let sample = |x: usize, y: usize| &p.data()[4 * (y * w + x)..4 * (y * w + x + 1)];
        assert_eq!(sample(1, 1), [0, 0, 0, 0]);
        assert_eq!(sample(5, 5), [10, 110, 210, 255]);
        assert_eq!(sample(25, 14), [128, 0, 0, 128]);
        assert_eq!(sample(15, 4), [0, 255, 0, 255]);
        assert_eq!(sample(32, 6), [0, 255, 255, 255]);
    }

    #[test]
    fn standard_preamble_and_local_gradient() {
        let data = r#"<?xml version="1.0"?><!-- editor -->
        <!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
        <svg xmlns="http://www.w3.org/2000/svg" width="100" height="10">
        <defs><linearGradient id="ink"><stop style="stop-color:red"/><stop offset="100%" stop-color="blue"/></linearGradient></defs>
        <rect width="100" height="10" fill="url(#ink)"/></svg>"#;
        let (_, _, p) = draw(data, 1024).unwrap();
        assert!(p.data()[0] > 230);
        assert!(p.data()[99 * 4 + 2] > 230);
    }

    #[test]
    fn nested_sprite_aligns_scales_and_clips_to_each_viewport() {
        let input = r#"<svg width="20" height="32">
          <rect width="20" height="32" fill="lime"/>
          <svg width="50%" height="8" x="25%" y="8" viewBox="-1 -1 4 4">
            <rect width="2" height="2" fill="red"/>
            <svg x="2" y="2" width="4" height="4" viewBox="0 0 2 2">
              <rect x="-2" y="-2" width="8" height="8" fill="blue"/>
            </svg>
          </svg>
          <svg x="2" y="16" width="16" height="8" viewBox="0 0 2 2" preserveAspectRatio="xMaxYMin meet">
            <rect width="2" height="2" fill="red"/>
          </svg>
          <svg width="100%" y="24" height="8" viewBox="0 0 2 2" preserveAspectRatio="none">
            <rect width="1" height="2" fill="blue"/>
          </svg>
        </svg>"#;
        let (w, _, p) = draw(input, 1024).unwrap();
        let color = |x: usize, y: usize| &p.data()[4 * (y * w + x)..4 * (y * w + x + 1)];
        assert_eq!(color(8, 10), [255, 0, 0, 255]);
        assert_eq!(color(13, 14), [0, 0, 255, 255]);
        for (x, y) in [(12, 13), (15, 14), (9, 18), (10, 30)] {
            assert_eq!(color(x, y), [0, 255, 0, 255]);
        }
        assert_eq!(color(13, 16), [255, 0, 0, 255]);
        assert_eq!(color(10, 18), [255, 0, 0, 255]);
        assert_eq!(color(9, 30), [0, 0, 255, 255]);
    }

    #[test]
    fn svg_sampling_preserves_alignment_and_nested_size_limits() {
        let svg = r#"<svg viewBox="0 0 24 24">
        <svg x="4" y="4" width="8" height="4" viewBox="0 0 2 2" preserveAspectRatio="xMinYMax slice">
            <rect y="1" width="2" height="1" fill="red"/>
        </svg>
        <svg height="0"><rect width="24" height="24" fill="lime"/></svg>
        <svg viewBox="0 0 1 0"><rect width="24" height="24" fill="blue"/></svg>
        <svg width="1e98"><rect width="24" height="24" fill="yellow"/></svg>
        </svg>"#;
        let (w, _, p) = draw(svg, 1024).unwrap();
        let offset = 4 * (5 * w + 8);
        assert_eq!(&p.data()[offset..offset + 4], [255, 0, 0, 255]);
        assert_eq!(p.data().chunks_exact(4).filter(|v| v[3] != 0).count(), 32);
    }

    #[test]
    fn inert_xml_limits_paths_and_output() {
        for data in [
            r#"<svg><script>alert()</script><image href="https://example.org/a"/></svg>"#,
            r#"<svg><foreignObject><rect width="4" height="4"/></foreignObject></svg>"#,
            r#"<svg width="16384" height="400"><rect width="5" height="5"/></svg>"#,
            r#"<!DOCTYPE svg [<!ENTITY no "bad">]><svg><rect width="4" height="4"/></svg>"#,
            r#"<svg><path d="M0 0 A1e300 100 0 0 0 10 5"/></svg>"#,
        ] {
            assert!(draw(data, 48000).is_none());
        }
        let (w, h, p) = draw(
            r#"<svg viewBox="0 0 1000 800"><rect width="5" height="5"/></svg>"#,
            20000,
        )
        .unwrap();
        assert_eq!((w, h), (1000, 800));
        assert!(p.width() * p.height() <= 20000);
    }
}
