mod path;
mod style;

use roxmltree::{Document, Node, ParsingOptions};
use style::{Sheet, Style};
use tiny_skia::{Pixmap, Transform};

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
    sheet: Sheet<'a, 'input>,
    paths: usize,
    segments: usize,
    painted: bool,
}

impl<'a, 'input> Canvas<'a, 'input> {
    fn visit(
        &mut self,
        node: Node<'a, 'input>,
        parent: Style<'a>,
        matrix: Transform,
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
        let matrix = matrix.pre_concat(local);
        if !matrix.is_valid() {
            return Some(());
        }
        if depth == 0 || matches!(node.tag_name().name(), "g" | "a") {
            for child in node.children().filter(Node::is_element) {
                self.visit(child, style, matrix, depth + 1)?;
            }
        } else if matches!(
            node.tag_name().name(),
            "path" | "rect" | "ellipse" | "circle" | "line" | "polyline" | "polygon"
        ) {
            self.paths = self.paths.checked_sub(1)?;
            let Some(shape) = path::shape(node, self.segments.min(4096)) else {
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
                    .fill_path(&shape, &fill, style.rule, matrix, None);
                self.painted = true;
            }
            if let Some((paint, stroke)) = style.stroke(&self.sheet, bounds) {
                let (sx, sy) = matrix.get_scale();
                if stroke.width * sx.max(sy) <= 2048.0 && shape.len() <= 1536 {
                    self.target
                        .stroke_path(&shape, &paint, &stroke, matrix, None);
                    self.painted = true;
                }
            }
        }
        Some(())
    }
}

pub(super) fn draw(input: &str, budget: usize) -> Option<(usize, usize, Pixmap)> {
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
    let [x, y, vw, vh] = view.unwrap_or([0.0, 0.0, width, height]);
    let (mut sx, mut sy) = (pw as f32 / vw, ph as f32 / vh);
    if root.attribute("preserveAspectRatio") != Some("none") {
        sx = sx.min(sy);
        sy = sx;
    }
    let tx = (pw as f32 - vw * sx) * 0.5 - x * sx;
    let ty = (ph as f32 - vh * sy) * 0.5 - y * sy;
    let matrix = Transform::from_row(sx, 0.0, 0.0, sy, tx, ty);
    let mut canvas = Canvas {
        target: Pixmap::new(pw, ph)?,
        sheet: Sheet::from(root),
        paths: 192,
        segments: 8192,
        painted: false,
    };
    canvas.visit(root, Style::default(), matrix, 0)?;
    canvas.painted.then_some((nw, nh, canvas.target))
}

#[cfg(test)]
mod tests {
    use super::*;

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
