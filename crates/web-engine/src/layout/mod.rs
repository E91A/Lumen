mod background;
mod field;
mod flow;
mod font;
mod intrinsic;
mod layers;
mod style;
#[cfg(test)]
mod tests;
mod update;

use crate::pictures::Pictures;
use alloc::{boxed::Box, string::String, vec::Vec};
use flow::Flow;
use lumen_page_wire::{Bounds, Builder, Item};
use serde::Deserialize;
use taffy::{compute_leaf_layout, prelude::*};
use update::{Layer, Retained, Target};

const MAX_NODES: usize = 736;
const MAX_DEPTH: usize = 46;
const MAX_TEXT: usize = 64 * 1024;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Scene {
    width: u16,
    height: u16,
    title: String,
    background: u32,
    editing: bool,
    password: bool,
    focus: u16,
    retain: bool,
    links: bool,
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
    underline: bool,
    node: u16,
    url: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Node {
    parent: usize,
    element: u16,
    picture: u8,
    natural: u16,
    invert: u8,
    backdrop: u8,
    texture: Option<Box<background::Texture>>,
    css: style::Css,
    background: u32,
    stroke: u32,
    radius: u8,
    strokes: Option<[u32; 4]>,
    shield: bool,
    transparent: bool,
    runs: Vec<Span>,
    field: Option<field::Field>,
    ring: bool,
    align: String,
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
        images: &Pictures,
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
        let radius = self.radius.min(64);
        if self.shield {
            out.push(Item::Shield { area: r })?;
        }
        let fill = self.fill(out, r, radius)?;
        if self.backdrop != 0 && fill.w > 0 && fill.h > 0 {
            if let Some(texture) = &self.texture {
                texture.paint(self.backdrop, fill, images, self.invert, out)?;
            } else {
                images.paint(self.backdrop, fill, self.invert, out)?;
            }
        }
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
        if self.picture != 0 && images.paint(self.picture, layout.inner, self.invert, out)? {
            return Some(());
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
        flow.paint(out, self, layout.inner)
    }
}

fn layout(
    scene: &Scene,
    nodes: &[&Node],
    images: &Pictures,
    geometry: &mut Vec<(u16, Bounds)>,
) -> Option<(Builder, Option<Target>)> {
    let n = nodes.len();
    if !(1..=MAX_NODES).contains(&n)
        || !(64..=4096).contains(&scene.width)
        || !(32..=4096).contains(&scene.height)
    {
        return None;
    }
    let mut tree = TaffyTree::<usize>::with_capacity(n + 1);
    let root = tree
        .new_leaf(Style {
            display: Display::Block,
            size: Size {
                width: length(scene.width as f32),
                height: length(scene.height as f32),
            },
            ..Style::DEFAULT
        })
        .ok()?;
    let mut parents = Vec::with_capacity(n);
    let mut ids = Vec::with_capacity(n);
    let mut depth = Vec::with_capacity(n);
    let mut flows = Vec::with_capacity(n);
    let mut budget = MAX_TEXT;
    for (i, node) in nodes.iter().enumerate() {
        let level = if i == 0 {
            0
        } else {
            if node.parent >= i {
                return None;
            }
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
    let preferred = intrinsic::measure(nodes, &flows);
    for (i, node) in nodes.iter().enumerate() {
        let mut style = node.css.taffy();
        if let Some(width) = preferred.get(i).and_then(|hint| hint.basis) {
            style.flex_basis = length(width);
        }
        if i == 0 {
            style.size.width = length(scene.width as f32);
            style.min_size.height = length(scene.height as f32);
        }
        let id = tree.new_leaf_with_context(style, i).ok()?;
        let parent = layers::container(nodes, i);
        parents.push(parent);
        let target = parent.map_or(root, |index| ids[index]);
        tree.add_child(target, id).ok()?;
        ids.push(id);
    }
    drop(preferred);
    let viewport = Size {
        width: AvailableSpace::Definite(scene.width as f32),
        height: AvailableSpace::MaxContent,
    };
    tree.compute_layout_with_measure(root, viewport, |input, _, ctx, style| {
        compute_leaf_layout(
            input,
            style,
            |_, _| 0.,
            |known, available| {
                let Some(&mut i) = ctx else {
                    return Size::ZERO;
                };
                flows[i].measure(nodes[i], known, available)
            },
        )
    })
    .ok()?;
    let mut boxes = Vec::<Measured>::with_capacity(n);
    for (i, id) in ids.into_iter().enumerate() {
        let (x, y) = parents[i].map_or((0, 0), |index| (boxes[index].area.x, boxes[index].area.y));
        let m = bounds(tree.layout(id).ok()?, x, y, &nodes[i].css, parents[i]);
        let element = nodes[i].element;
        if element != 0 {
            geometry.push((element, m.area));
        }
        boxes.push(m);
    }
    drop(tree);
    let (width, height) = layers::extents(scene, nodes, &mut boxes);
    let mut out = Builder::new(
        width.min(4096) as u16,
        height.min(lumen_page_wire::MAX_HEIGHT as i32) as u32,
        scene.background,
        scene.editing,
        &scene.title,
    )?;
    out.set_focus(scene.focus);
    if scene.password {
        out.block_password();
    }
    let mut target = None;
    let mut layers = layers::Layers::new(n);
    for (i, node) in nodes.iter().enumerate() {
        let Some(view) = layers.select(&mut out, &boxes[i], node)? else {
            continue;
        };
        let edit = scene.retain && scene.editing && scene.focus != 0 && scene.focus == node.node;
        node.paint(
            &mut out,
            &boxes[i],
            &flows[i],
            images,
            edit.then_some(&mut target),
        )?;
        layers.children(&mut out, view, &boxes[i], node)?;
    }
    Some((out, target))
}

#[derive(Default)]
pub(super) struct Stream {
    bytes: usize,
    count: usize,
    groups: Vec<Vec<Node>>,
    geometry: Vec<(u16, Bounds)>,
    retained: Option<Retained>,
}

impl Stream {
    pub fn bounds(&self, element: u16) -> Option<Bounds> {
        self.geometry
            .iter()
            .find_map(|&(id, area)| (id == element).then_some(area))
    }

    fn account(&mut self, len: usize) -> Option<()> {
        self.bytes = self.bytes.checked_add(len)?;
        (self.bytes <= 512 * 1024).then_some(())
    }

    pub fn append(&mut self, bytes: &[u8]) -> Option<()> {
        self.retained = None;
        self.account(bytes.len())?;
        let batch: Vec<Node> = serde_json::from_slice(bytes).ok()?;
        if batch.is_empty() || batch.len() > 32 || self.count + batch.len() > MAX_NODES {
            return None;
        }

        self.count += batch.len();
        self.groups.push(batch);
        Some(())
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
        if scene.links
            && !list
                .checked()
                .and_then(lumen_page_wire::Frame::parse)?
                .layered
            && !scene.editing
        {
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
