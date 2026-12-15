use super::{number, transform};
use alloc::vec::Vec;
use roxmltree::Node;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Point, Rect, Shader,
    SpreadMode, Stroke, Transform,
};

#[derive(Clone, Copy)]
pub(super) struct Style<'a> {
    fill: &'a str,
    stroke: &'a str,
    color: &'a str,
    opacity: f32,
    fill_alpha: f32,
    stroke_alpha: f32,
    width: f32,
    cap: LineCap,
    join: LineJoin,
    pub rule: FillRule,
    pub anchor: f32,
    pub font_size: f32,
}

impl Default for Style<'_> {
    fn default() -> Self {
        Self {
            fill: "black",
            stroke: "none",
            color: "black",
            opacity: 1.0,
            fill_alpha: 1.0,
            stroke_alpha: 1.0,
            width: 1.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            rule: FillRule::Winding,
            anchor: 0.,
            font_size: 16.,
        }
    }
}

fn fraction(text: &str) -> Option<f32> {
    let value = if let Some(percent) = text.strip_suffix('%') {
        number(percent)? / 100.0
    } else {
        number(text)?
    };
    Some(value.clamp(0.0, 1.0))
}

fn declarations(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.split(';')
        .filter_map(|s| s.split_once(':'))
        .map(|(k, v)| (k.trim(), v.trim()))
        .take(48)
}

fn color(text: &str, alpha: f32) -> Option<Color> {
    let c = text.parse::<svgtypes::Color>().ok()?;
    Some(Color::from_rgba8(
        c.red,
        c.green,
        c.blue,
        (c.alpha as f32 * alpha + 0.5) as u8,
    ))
}

pub(super) struct Sheet<'a, 'input> {
    classes: Vec<(&'a str, &'a str)>,
    gradients: Vec<Node<'a, 'input>>,
}

impl<'a, 'input> Sheet<'a, 'input> {
    pub fn from(root: Node<'a, 'input>) -> Self {
        let mut sheet = Self {
            classes: Vec::new(),
            gradients: Vec::new(),
        };
        for node in root.descendants().filter(Node::is_element) {
            if node.has_tag_name("linearGradient") && sheet.gradients.len() < 32 {
                sheet.gradients.push(node);
            }
            if node.has_tag_name("style") {
                let text = node.text().unwrap_or_default();
                if text.len() > 8192 {
                    continue;
                }
                for rule in text.split('}') {
                    if sheet.classes.len() >= 64 {
                        break;
                    }
                    let Some((selector, props)) = rule.split_once('{') else {
                        continue;
                    };
                    if let Some(name) = selector.trim().strip_prefix('.') {
                        if !name.is_empty() && name.len() <= 96 && props.len() <= 1024 {
                            sheet.classes.push((name, props));
                        }
                    }
                }
            }
        }
        sheet
    }

    fn gradient(&self, id: &str, bounds: Rect, alpha: f32) -> Option<Shader<'static>> {
        let gradient = self
            .gradients
            .iter()
            .find(|g| g.attribute("id") == Some(id))?;
        let mut matrix = transform(gradient.attribute("gradientTransform"))?;
        if gradient.attribute("gradientUnits") != Some("userSpaceOnUse") {
            matrix = Transform::from_bbox(bounds.to_non_zero_rect()?).pre_concat(matrix);
        }
        let coord = |name, default| {
            gradient
                .attribute(name)
                .map(|value| {
                    if value.ends_with('%') {
                        fraction(value)
                    } else {
                        number(value)
                    }
                })
                .unwrap_or(Some(default))
        };
        let p1 = Point::from_xy(coord("x1", 0.0)?, coord("y1", 0.0)?);
        let p2 = Point::from_xy(coord("x2", 1.0)?, coord("y2", 0.0)?);
        let mut stops = Vec::new();
        for stop in gradient
            .children()
            .filter(|n| n.has_tag_name("stop"))
            .take(16)
        {
            let mut ink = stop.attribute("stop-color").unwrap_or("black");
            let mut opacity = stop
                .attribute("stop-opacity")
                .and_then(fraction)
                .unwrap_or(1.0);
            for (name, value) in declarations(stop.attribute("style").unwrap_or_default()) {
                match name {
                    "stop-color" => ink = value,
                    "stop-opacity" => opacity = fraction(value)?,
                    _ => {}
                }
            }
            let offset = stop.attribute("offset").and_then(fraction).unwrap_or(0.0);
            stops.push(GradientStop::new(offset, color(ink, opacity * alpha)?));
        }
        LinearGradient::new(p1, p2, stops, SpreadMode::Pad, matrix)
    }
}

impl<'a> Style<'a> {
    pub fn inherit(mut self, node: Node<'a, '_>, sheet: &Sheet<'a, '_>) -> Option<Self> {
        let mut visible = true;
        let mut opacity = 1.0;
        let mut apply = |key: &str, value: &'a str| {
            let value = value.trim();
            match key {
                "fill" => self.fill = value,
                "stroke" => self.stroke = value,
                "color" => self.color = value,
                "font-size" => {
                    if let Some(size) = number(value).filter(|n| *n > 0.0 && *n <= 1024.0) {
                        self.font_size = size;
                    }
                }
                "text-anchor" => {
                    self.anchor = match value {
                        "middle" => 0.5,
                        "end" => 1.0,
                        _ => 0.0,
                    }
                }
                "opacity" => opacity = fraction(value).unwrap_or(1.0),
                "fill-opacity" => self.fill_alpha = fraction(value).unwrap_or(self.fill_alpha),
                "stroke-opacity" => {
                    self.stroke_alpha = fraction(value).unwrap_or(self.stroke_alpha)
                }
                "stroke-width" => self.width = number(value).unwrap_or(self.width),
                "stroke-linecap" => {
                    self.cap = match value {
                        "round" => LineCap::Round,
                        "square" => LineCap::Square,
                        _ => LineCap::Butt,
                    }
                }
                "stroke-linejoin" => {
                    self.join = match value {
                        "round" => LineJoin::Round,
                        "bevel" => LineJoin::Bevel,
                        _ => LineJoin::Miter,
                    }
                }
                "fill-rule" => {
                    self.rule = if value == "evenodd" {
                        FillRule::EvenOdd
                    } else {
                        FillRule::Winding
                    }
                }
                "visibility" if value == "hidden" => visible = false,
                "display" if value == "none" => visible = false,
                _ => {}
            }
        };
        for a in node.attributes().take(64) {
            apply(a.name(), a.value());
        }
        if let Some(classes) = node.attribute("class") {
            for &(name, props) in &sheet.classes {
                if classes.split_ascii_whitespace().take(20).any(|s| s == name) {
                    for (k, v) in declarations(props) {
                        apply(k, v);
                    }
                }
            }
        }
        for (k, v) in declarations(node.attribute("style").unwrap_or_default()) {
            apply(k, v);
        }
        self.opacity *= opacity;
        (visible && self.opacity > 0.0).then_some(self)
    }

    pub fn text_color(&self) -> Option<u32> {
        let fill = if self.fill.eq_ignore_ascii_case("currentColor") {
            self.color
        } else {
            self.fill
        };
        let rgba = fill.parse::<svgtypes::Color>().ok()?;
        let alpha = (rgba.alpha as f32 * self.fill_alpha * self.opacity + 0.5) as u8;
        (alpha != 0).then_some(u32::from_be_bytes([alpha, rgba.red, rgba.green, rgba.blue]))
    }

    fn ink(&self, value: &str, alpha: f32, sheet: &Sheet, bounds: Rect) -> Option<Paint<'static>> {
        let value = if value.eq_ignore_ascii_case("currentColor") {
            self.color
        } else {
            value
        };
        let alpha = alpha * self.opacity;
        if value == "none" || alpha <= 0.0 {
            return None;
        }
        let shader = if let Some(id) = value
            .strip_prefix("url(#")
            .and_then(|s| s.strip_suffix(')'))
        {
            sheet.gradient(id, bounds, alpha)?
        } else {
            Shader::SolidColor(color(value, alpha)?)
        };
        Some(Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        })
    }

    pub fn fill(&self, sheet: &Sheet, bounds: Rect) -> Option<Paint<'static>> {
        self.ink(self.fill, self.fill_alpha, sheet, bounds)
    }

    pub fn stroke(&self, sheet: &Sheet, bounds: Rect) -> Option<(Paint<'static>, Stroke)> {
        if self.width <= 0.0 || self.width > 2048.0 {
            return None;
        }
        let paint = self.ink(self.stroke, self.stroke_alpha, sheet, bounds)?;
        let stroke = Stroke {
            width: self.width,
            line_cap: self.cap,
            line_join: self.join,
            ..Stroke::default()
        };
        Some((paint, stroke))
    }
}
