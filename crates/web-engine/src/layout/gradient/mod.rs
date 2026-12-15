mod geometry;
mod stops;
#[cfg(test)]
mod tests;

use super::{style::Length, Bounds, Builder, Item};
use alloc::{boxed::Box, vec::Vec};
use geometry::{Projection, Radial};
use serde::Deserialize;
use stops::{Color, Ramp};

const MAX_LAYERS: usize = 3;
const GRID: usize = 64;
const STRIP: usize = 256;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Layer {
    angle: f32,
    corner: [i8; 2],
    radial: Option<Radial>,
    stops: Box<[(u32, Length)]>,
    over: bool,
}

struct Brush {
    geometry: Projection,
    ramp: Ramp,
}

impl Brush {
    fn new(layer: &Layer, w: f32, h: f32) -> Option<Self> {
        let geometry = Projection::from(layer, w, h)?;
        let ramp = Ramp::new(&layer.stops, geometry.span)?;
        Some(Self { geometry, ramp })
    }
}

fn composite(brushes: &[Brush], x: f32, y: f32) -> Color {
    let mut ink = Color::default();
    for brush in brushes.iter().rev() {
        let t = brush.geometry.at(x, y);
        ink = brush.ramp.sample(t).over(ink);
    }
    ink
}

fn sampling(brushes: &[Brush], area: Bounds, radius: u8) -> [usize; 2] {
    let w = area.w as usize;
    let h = area.h as usize;
    if radius == 0 {
        if brushes.iter().all(|b| b.geometry.constant(0)) {
            return [1, h.min(STRIP)];
        }
        if brushes.iter().all(|b| b.geometry.constant(1)) {
            return [w.min(STRIP), 1];
        }
    }
    [w.min(GRID), h.min(GRID)]
}

pub(super) fn paint(
    layers: &[Layer],
    front: bool,
    area: Bounds,
    radius: u8,
    out: &mut Builder,
) -> Option<()> {
    if layers.is_empty() || area.w <= 0 || area.h <= 0 {
        return Some(());
    }
    if layers.len() > MAX_LAYERS {
        out.mark_partial();
        return Some(());
    }
    let w = area.w as f32;
    let h = area.h as f32;
    let mut brushes = Vec::new();
    for layer in layers.iter().filter(|layer| layer.over == front) {
        if let Some(brush) = Brush::new(layer, w, h) {
            brushes.push(brush);
        } else {
            out.mark_partial()
        }
    }
    if brushes.is_empty() {
        return Some(());
    }
    let [nx, ny] = sampling(&brushes, area, radius);
    let bytes = nx * ny * 4;
    if !out.raster_fits(area, bytes) {
        let [red, green, blue, a] = composite(&brushes, w * 0.5, h * 0.5).bytes();
        out.mark_partial();
        return out.push(Item::Box {
            area,
            radius,
            color: u32::from_be_bytes([a, red, green, blue]),
        });
    }
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(bytes).ok()?;
    let corner = f32::from(radius).min(w.min(h) * 0.5);
    for row in 0..ny {
        let y = (row as f32 + 0.5) * h / ny as f32;
        let dy = (corner - y.min(h - y)).max(0.);
        for col in 0..nx {
            let x = (col as f32 + 0.5) * w / nx as f32;
            let dx = (corner - x.min(w - x)).max(0.);
            let pixel = if dx * dx + dy * dy > corner * corner {
                [0; 4]
            } else {
                composite(&brushes, x, y).bytes()
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    out.push(Item::Raster {
        area,
        width: nx as u16,
        height: ny as u16,
        rgba: &rgba,
    })
}
