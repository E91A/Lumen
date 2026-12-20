mod anchor;
mod background;
mod display;
mod field;
mod flow;
mod font;
mod gradient;
mod grid;
mod intrinsic;
mod keywords;
mod labels;
mod layers;
mod length;
mod math;
mod stacking;
mod style;
#[cfg(test)]
mod tests;
mod tree;
mod update;

use crate::pictures::{FrameImages, Pictures};
use alloc::{boxed::Box, string::String, vec::Vec};
use flow::Flow;
use lumen_page_wire::{Bounds, Builder, Item};
use serde::Deserialize;
use taffy::prelude::*;
use update::{Layer, Retained, Target};

const MAX_NODES: usize = 1280;
const MAX_DEPTH: usize = 46;
const MAX_TEXT: usize = 64 * 1024;
const MAX_SCENE: usize = 512 * 1024;
const SCENE_HEADER: usize = 1024;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Scene {
    width: u16,
    height: u16,
    title: String,
    background: u32,
    editing: bool,
    password: bool,
    partial: bool,
    focus: u16,
    retain: bool,
    links: bool,
    anchor: Option<usize>,
    jump: Option<u16>,
    edit: Option<Box<Node>>,
    nodes: Vec<Node>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Span {
    text: String,
    color: u32,
    font: u8,
    spacing: i8,
    concealed: bool,
    underline: bool,
    left: u8,
    right: u8,
    radius: u8,
    background: u32,
    node: u16,
    url: String,
}

#[derive(Deserialize)]
struct BoxShadow {
    color: u32,
    offset: [i8; 2],
    blur: u8,
    spread: i8,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Node {
    parent: usize,
    element: u16,
    picture: u8,
    object: Option<Box<background::Texture>>,
    tint: Option<u32>,
    natural: u16,
    invert: u8,
    textures: Box<[background::Texture]>,
    gradients: Box<[gradient::Layer]>,
    shadows: Box<[BoxShadow]>,
    placement: Option<Box<anchor::Placement>>,
    stack: Option<i32>,
    css: style::Css,
    background: u32,
    stroke: u32,
    radius: u8,
    strokes: Option<[u32; 4]>,
    shield: bool,
    transparent: bool,
    concealed: bool,
    runs: Vec<Span>,
    field: Option<field::Field>,
    choice: u8,
    ring: bool,
    align: keywords::TextAlign,
    line: u8,
    middle: bool,
    nowrap: bool,
    preserve: bool,
    node: u16,
    url: String,
}

struct Measured {
    area: Bounds,
    inner: Bounds,
    parent: Option<usize>,
    clip_radius: u8,
    right: i32,
    bottom: i32,
}

fn bounds(
    layout: &Layout,
    left: i32,
    top: i32,
    css: &style::Css,
    parent: Option<usize>,
) -> Measured {
    let mut area = Bounds {
        x: left + layout.location.x.clamp(-8192., 8192.) as i32,
        y: top + layout.location.y.clamp(-120000., 120000.) as i32,
        w: layout.size.width.clamp(0., 8192.) as i32,
        h: layout.size.height.clamp(0., 65535.) as i32,
    };
    area.x += css.translate(0, area.w);
    area.y += css.translate(1, area.h);
    let p = layout.padding;
    let b = layout.border;
    let l = (p.left + b.left) as i32;
    let t = (p.top + b.top) as i32;
    let inner = Bounds {
        x: area.x + l,
        y: area.y + t,
        w: area.w - l - (p.right + b.right) as i32,
        h: area.h - t - (p.bottom + b.bottom) as i32,
    };
    Measured {
        area,
        inner,
        parent,
        clip_radius: 0,
        right: area.x + area.w,
        bottom: area.y + area.h,
    }
}

impl Node {
    fn paint(
        &self,
        out: &mut Builder,
        layout: &Measured,
        flow: &Flow,
        view: layers::View,
        images: &mut FrameImages<'_>,
        active: Option<&mut Option<Target>>,
    ) -> Option<()> {
        let r = layout.area;
        if r.w <= 0
            || r.h <= 0
            || !(-8192..=8192).contains(&r.x)
            || !(-8192..=119800).contains(&r.y)
        {
            return Some(());
        }
        if self.concealed {
            return if self.field.is_some() {
                Some(())
            } else {
                flow.paint(out, self, layout.inner)
            };
        }
        let radius = self.radius.max(layout.clip_radius).min(64);
        if self.shield {
            out.push(Item::Shield { area: r })?;
        }
        for layer in self.shadows.iter().take(3).rev() {
            if layer.color >> 24 == 0 {
                continue;
            }
            let shadow = lumen_page_wire::Shadow {
                color: layer.color,
                radius,
                offset: layer.offset,
                blur: layer.blur,
                spread: layer.spread,
            };
            if view.overlaps(shadow.extent(r)) {
                out.push(Item::Shadow { area: r, shadow })?;
            }
        }
        if !view.overlaps(r) && self.runs.is_empty() && self.field.is_none() {
            return Some(());
        }
        let fill = self.fill(out, r, radius)?;
        background::paint(self, fill, radius, images, out)?;
        if self.ring {
            update::ring(out, r)?;
        }
        if self.node != 0 {
            out.push(Item::Hit {
                area: r,
                node: self.node,
                url: &self.url,
            })?;
        }
        if self.picture != 0 {
            let target = self
                .object
                .as_ref()
                .and_then(|object| object.tile(layout.inner))
                .unwrap_or(layout.inner);
            if images.crop(
                self.picture,
                target,
                layout.inner.rounded(
                    radius.saturating_sub(
                        (layout.inner.x - r.x)
                            .max(layout.inner.y - r.y)
                            .clamp(0, 64) as u8,
                    ),
                ),
                self.invert,
                self.tint,
                out,
            )? {
                return labels::paint(
                    out,
                    target,
                    layout.inner,
                    images.labels(self.picture),
                    self.invert,
                );
            }
        }
        if let Some(field) = &self.field {
            let start = out.mark();
            field.paint(out, self, layout.inner)?;
            if let Some(slot) = active {
                *slot = Some(Target {
                    id: self.node,
                    area: layout.inner,
                    start,
                    end: out.mark(),
                });
            }
            return Some(());
        }
        let mut text = layout.inner;
        if matches!(self.choice, 1 | 2) && r.w >= 22 && r.h >= 14 {
            let arrow = Bounds {
                x: r.x + r.w - 19,
                y: r.y + (r.h - 16) / 2,
                w: 14,
                h: 16,
            };
            if (-8192..=8192).contains(&arrow.x) && (-8192..=119800).contains(&arrow.y) {
                out.push(Item::Text {
                    area: arrow,
                    font: 8,
                    spacing: 0,
                    color: self.runs.first().map_or(0xff20242a, |run| run.color),
                    label: if self.choice == 2 { "▴" } else { "▾" },
                })?;
                text.w = text.w.min((arrow.x - text.x - 3).max(0));
            }
        }
        flow.paint(out, self, text)
    }
}

fn layout(
    scene: &Scene,
    nodes: &[&Node],
    images: &Pictures,
    geometry: &mut Vec<(u16, [i32; 10])>,
) -> Option<(Builder, Option<Target>)> {
    let n = nodes.len();
    if !(1..=MAX_NODES).contains(&n)
        || !(64..=4096).contains(&scene.width)
        || !(32..=4096).contains(&scene.height)
    {
        return None;
    }
    let mut parents = Vec::with_capacity(n);
    let mut depth = Vec::with_capacity(n);
    let mut flows = Vec::with_capacity(n);
    let mut budget = MAX_TEXT;
    let mut spans = [0u8; MAX_NODES];
    for (i, node) in nodes.iter().enumerate() {
        let level = if i == 0 {
            0
        } else {
            if node.parent >= i {
                return None;
            }
            spans[node.parent] = spans[node.parent].saturating_add(node.css.column_span());
            depth[node.parent] + 1
        };
        if level > MAX_DEPTH {
            return None;
        }
        depth.push(level);
        for span in &node.runs {
            budget = budget.checked_sub(span.text.len())?;
        }
        flows.push(Flow::shape(node)?);
    }
    let mut tree = tree::Tree::new(
        nodes,
        &flows,
        Style {
            display: Display::Block,
            size: Size {
                width: length(scene.width as f32),
                height: length(scene.height as f32),
            },
            ..Style::DEFAULT
        },
    );
    let preferred = intrinsic::measure(nodes, &flows);
    let mut limited_flow = false;
    for (i, node) in nodes.iter().enumerate() {
        let mut style = node.css.taffy(&mut tree.math);
        if let Some(implicit) = &node.css.implicit {
            let (flow, limited) = implicit.flow(spans[i]);
            style.grid_auto_flow = flow;
            limited_flow |= limited;
            implicit.apply(&mut style, &mut tree.math);
        }
        if let Some(hint) = preferred.get(i) {
            if hint.proportional {
                style.size.width = auto();
            }
            if let Some(width) = hint.basis {
                style.flex_basis = length(width)
            }
            if let Some(width) = hint.minimum_width {
                style.min_size.width = length(width)
            }
        }
        if i == 0 {
            style.size.width = length(scene.width as f32);
            style.min_size.height = length(scene.height as f32);
        }
        let parent = layers::container(nodes, i);
        parents.push(parent);
        tree.append(style, parent);
    }
    drop(preferred);
    let viewport = Size {
        width: AvailableSpace::Definite(scene.width as f32),
        height: AvailableSpace::MaxContent,
    };
    tree.measure(viewport);
    let mut boxes = Vec::<Measured>::with_capacity(n);
    for (i, node) in nodes.iter().enumerate() {
        let (x, y) = parents[i].map_or((0, 0), |index| (boxes[index].area.x, boxes[index].area.y));
        let mut m = bounds(tree.layout(i), x, y, &node.css, parents[i]);
        if let Some(placement) = &node.placement {
            placement.apply(&boxes, &mut m)?;
        }
        if let Some(parent) = m.parent {
            let outer = &boxes[parent];
            if m.area == outer.area {
                m.clip_radius = outer.clip_radius;
                let ancestor = nodes[parent];
                if ancestor.css.overflow.iter().all(|&mode| mode != 0) {
                    m.clip_radius = m.clip_radius.max(ancestor.radius.min(64));
                }
            }
        }
        boxes.push(m);
    }
    drop(tree);
    let (width, height) = layers::extents(scene, nodes, &mut boxes);
    display::Display {
        scene,
        nodes,
        boxes: &boxes,
        flows: &flows,
        size: (width, height),
        limited: limited_flow,
    }
    .paint(images, geometry)
}

#[derive(Default)]
pub(super) struct Stream {
    bytes: usize,
    count: usize,
    groups: Vec<Box<[Node]>>,
    geometry: Vec<(u16, [i32; 10])>,
    retained: Option<Retained>,
}

impl Stream {
    #[cfg(test)]
    pub fn bounds(&self, element: u16) -> Option<Bounds> {
        let [x, y, w, h, ..] = self.metrics(element)?;
        Some(Bounds { x, y, w, h })
    }

    pub fn metrics(&self, element: u16) -> Option<[i32; 10]> {
        self.geometry
            .iter()
            .find_map(|(id, area)| (*id == element).then_some(area))
            .copied()
    }

    fn account(&mut self, len: usize) -> Option<()> {
        let total = self.bytes.checked_add(len)?;
        if total > MAX_SCENE {
            return None;
        }
        self.bytes = total;
        Some(())
    }

    pub fn append(&mut self, bytes: &[u8]) -> Option<bool> {
        if self.bytes.checked_add(bytes.len())? > MAX_SCENE - SCENE_HEADER {
            return (self.count != 0).then_some(false);
        }
        let batch: Box<[Node]> = serde_json::from_slice(bytes).ok()?;
        if batch.is_empty() || batch.len() > 32 || self.count + batch.len() > MAX_NODES {
            return None;
        }

        self.account(bytes.len())?;
        self.retained = None;
        self.count += batch.len();
        self.groups.push(batch);
        Some(true)
    }

    pub fn present<T>(
        &mut self,
        bytes: &[u8],
        images: &Pictures,
        send: impl FnOnce(&[u8]) -> T,
    ) -> Option<T> {
        let mut pending = core::mem::take(self);
        pending.account(bytes.len())?;
        let scene: Scene = serde_json::from_slice(bytes).ok()?;
        if scene.jump.is_some() || scene.edit.is_some() {
            if pending.count != 0 || !scene.nodes.is_empty() {
                return None;
            }
            let mut active = pending.retained.take()?;
            let frame = match (scene.jump, scene.edit) {
                (None, Some(edit)) => active.edit(&edit)?,
                (Some(id), None) => active.focus(id)?,
                _ => return None,
            };
            let result = send(frame);
            self.retained = Some(active);
            self.geometry = pending.geometry;
            return Some(result);
        }
        pending.retained = None;
        if pending.count != 0 && !scene.nodes.is_empty() {
            return None;
        }
        if scene.nodes.len() > MAX_NODES {
            return None;
        }
        let mut nodes = Vec::with_capacity(pending.count + scene.nodes.len());
        nodes.extend(pending.groups.iter().flatten());
        nodes.extend(&scene.nodes);
        pending.geometry.clear();
        let (mut list, target) = layout(&scene, &nodes, images, &mut pending.geometry)?;
        self.geometry = pending.geometry;
        if scene.anchor.is_none() && scene.links && !scene.editing && !list.frame()?.layered {
            let end = list.mark();
            let mut active = Retained {
                list,
                layer: Layer::Links(end, end),
            };
            let result = if scene.focus != 0 {
                send(active.focus(scene.focus)?)
            } else {
                send(active.list.checked()?)
            };
            self.retained = Some(active);
            Some(result)
        } else {
            let result = send(list.checked()?);
            if let Some(target) = target {
                self.retained = Some(Retained {
                    list,
                    layer: Layer::Field(target),
                });
            }
            Some(result)
        }
    }

    #[cfg(test)]
    fn finish(&mut self, bytes: &[u8], images: &Pictures) -> Option<Vec<u8>> {
        self.present(bytes, images, |data| data.to_vec())
    }
}

#[cfg(test)]
pub fn render(bytes: &[u8]) -> Option<Vec<u8>> {
    Stream::default().finish(bytes, &Pictures::default())
}
