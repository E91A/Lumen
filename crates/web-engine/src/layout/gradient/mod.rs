mod geometry;
mod stops;
#[cfg(test)]
mod tests;

use super::{length::Length, Bounds, Builder, Item};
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
    pub(super) index: u8,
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

fn sampling(brushes: &[Brush], area: Bounds) -> [usize; 2] {
    let w = area.w as usize;
    let h = area.h as usize;
    if brushes.iter().all(|b| b.geometry.constant(0)) {
        return [1, h.min(STRIP)];
    }
    if brushes.iter().all(|b| b.geometry.constant(1)) {
        return [w.min(STRIP), 1];
    }
    [w.min(GRID), h.min(GRID)]
}

pub(super) fn paint(layers: &[Layer], area: Bounds, radius: u8, out: &mut Builder) -> Option<()> {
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
    for layer in layers {
        if let Some(brush) = Brush::new(layer, w, h) {
            brushes.push(brush);
        } else {
            out.mark_partial()
        }
    }
    if brushes.is_empty() {
        return Some(());
    }
    let [nx, ny] = sampling(&brushes, area);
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
    let rgba = out.raster_mut(area.rounded(radius), nx as u16, ny as u16)?;
    for row in 0..ny {
        let y = (row as f32 + 0.5) * h / ny as f32;
        for col in 0..nx {
            let x = (col as f32 + 0.5) * w / nx as f32;
            let pixel = composite(&brushes, x, y).bytes();
            let index = (row * nx + col) * 4;
            rgba[index..index + 4].copy_from_slice(&pixel);
        }
    }
    Some(())
}
