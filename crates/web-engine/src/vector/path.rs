use super::Viewport;
use roxmltree::Node;
use svgtypes::{PathParser, PathSegment, SimplePathSegment as Op, SimplifyingPathParser};
use tiny_skia::{Path, PathBuilder, Rect};

fn finite(v: f64) -> Option<f32> {
    if v.abs() <= 1_000_000.0 {
        Some(v as f32)
    } else {
        None
    }
}

fn curves(d: &str, limit: usize) -> Option<Path> {
    for (i, seg) in PathParser::from(d).enumerate() {
        if i >= limit {
            return None;
        }
        if let PathSegment::EllipticalArc {
            rx,
            ry,
            x_axis_rotation,
            x,
            y,
            ..
        } = seg.ok()?
        {
            for v in [rx, ry, x_axis_rotation, x, y] {
                finite(v)?;
            }
            if rx != 0.0 && ry != 0.0 && !(1.0 / 4096.0..=4096.0).contains(&(rx / ry).abs()) {
                return None;
            }
        }
    }
    let mut path = PathBuilder::new();
    for (i, op) in SimplifyingPathParser::from(d).enumerate() {
        if i >= limit {
            return None;
        }
        match op.ok()? {
            Op::MoveTo { x, y } => path.move_to(finite(x)?, finite(y)?),
            Op::LineTo { x, y } => path.line_to(finite(x)?, finite(y)?),
            Op::Quadratic { x1, y1, x, y } => {
                path.quad_to(finite(x1)?, finite(y1)?, finite(x)?, finite(y)?)
            }
            Op::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => path.cubic_to(
                finite(x1)?,
                finite(y1)?,
                finite(x2)?,
                finite(y2)?,
                finite(x)?,
                finite(y)?,
            ),
            Op::ClosePath => path.close(),
        }
    }
    path.finish()
}

pub(super) fn shape(node: Node, view: Viewport, limit: usize) -> Option<Path> {
    let n = |name: &str| view.coordinate(node.attribute(name), name).unwrap_or(0.0);
    match node.tag_name().name() {
        "path" => curves(node.attribute("d")?, limit),
        "rect" => Some(PathBuilder::from_rect(Rect::from_xywh(
            n("x"),
            n("y"),
            n("width"),
            n("height"),
        )?)),
        "circle" => PathBuilder::from_circle(n("cx"), n("cy"), n("r")),
        "ellipse" => {
            let (rx, ry) = (n("rx"), n("ry"));
            PathBuilder::from_oval(Rect::from_xywh(
                n("cx") - rx,
                n("cy") - ry,
                rx * 2.0,
                ry * 2.0,
            )?)
        }
        "line" => {
            let mut path = PathBuilder::new();
            path.move_to(n("x1"), n("y1"));
            path.line_to(n("x2"), n("y2"));
            path.finish()
        }
        "polygon" | "polyline" => {
            let mut path = PathBuilder::new();
            for (i, (x, y)) in svgtypes::PointsParser::from(node.attribute("points")?).enumerate() {
                if i >= limit {
                    return None;
                }
                if i == 0 {
                    path.move_to(finite(x)?, finite(y)?);
                } else {
                    path.line_to(finite(x)?, finite(y)?);
                }
            }
            if node.has_tag_name("polygon") {
                path.close();
            }
            path.finish()
        }
        _ => None,
    }
}
