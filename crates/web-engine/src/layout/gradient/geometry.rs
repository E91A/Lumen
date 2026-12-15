use super::{Layer, Length};
use alloc::vec::Vec;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Radial {
    position: [Length; 2],
    size: Vec<Length>,
    circle: bool,
    near: bool,
    side: bool,
}

pub(super) fn resolve(value: &Length, base: f32) -> Option<f32> {
    let (n, relative) = value.number()?;
    Some(if relative { n * base } else { n })
}

#[derive(Clone, Copy)]
pub(super) struct Projection {
    origin: [f32; 2],
    scale: [f32; 2],
    radial: bool,
    pub span: f32,
}

impl Projection {
    pub fn from(layer: &Layer, w: f32, h: f32) -> Option<Self> {
        if let Some(radial) = &layer.radial {
            return radial.projection(w, h);
        }
        let angle = layer.angle;
        if !angle.is_finite() || angle.abs() > 360.0 {
            return None;
        }
        let (x, y) = match layer.corner {
            [0, 0] => {
                let a = angle.to_radians();
                (libm::sinf(a), -libm::cosf(a))
            }
            [x @ (-1 | 1), y @ (-1 | 1)] => {
                let d = libm::sqrtf(w * w + h * h);
                (f32::from(x) * h / d, f32::from(y) * w / d)
            }
            _ => return None,
        };
        let span = w * x.abs() + h * y.abs();
        if span < 0.001 {
            return None;
        }
        Some(Self {
            origin: [w * 0.5, h * 0.5],
            scale: [x / span, y / span],
            radial: false,
            span,
        })
    }

    pub fn constant(&self, axis: usize) -> bool {
        !self.radial && (self.scale[axis] * self.span).abs() < 0.000001
    }

    pub fn at(&self, x: f32, y: f32) -> f32 {
        let dx = (x - self.origin[0]) * self.scale[0];
        let dy = (y - self.origin[1]) * self.scale[1];
        if self.radial {
            libm::sqrtf(dx * dx + dy * dy)
        } else {
            0.5 + dx + dy
        }
    }
}

impl Radial {
    fn projection(&self, w: f32, h: f32) -> Option<Projection> {
        let x = resolve(&self.position[0], w)?;
        let y = resolve(&self.position[1], h)?;
        let edge = |a: f32, b: f32| if self.near { a.min(b) } else { a.max(b) };
        let (rx, ry) = match &self.size[..] {
            [] => {
                let dx = edge(x.abs(), (w - x).abs());
                let dy = edge(y.abs(), (h - y).abs());
                if self.circle {
                    let r = if self.side {
                        edge(dx, dy)
                    } else {
                        libm::sqrtf(dx * dx + dy * dy)
                    };
                    (r, r)
                } else if self.side {
                    (dx, dy)
                } else {
                    (
                        dx * core::f32::consts::SQRT_2,
                        dy * core::f32::consts::SQRT_2,
                    )
                }
            }
            [r] if self.circle => {
                let radius = resolve(r, w)?;
                (radius, radius)
            }
            [a, b] if !self.circle => (resolve(a, w)?, resolve(b, h)?),
            _ => return None,
        };
        if rx < 0.001 || ry < 0.001 {
            return None;
        }
        Some(Projection {
            origin: [x, y],
            scale: [1. / rx, 1. / ry],
            radial: true,
            span: rx,
        })
    }
}
