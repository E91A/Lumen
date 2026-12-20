use super::{layers, stacking, Flow, Measured, Node, Pictures, Scene, Target};
use alloc::{vec, vec::Vec};
use lumen_page_wire::{Bounds, Builder, Item};

pub(super) struct Display<'a> {
    pub scene: &'a Scene,
    pub nodes: &'a [&'a Node],
    pub boxes: &'a [Measured],
    pub flows: &'a [Flow],
    pub size: (i32, i32),
    pub limited: bool,
}

impl Display<'_> {
    fn required(&self, node: &Node) -> bool {
        node.shield || self.scene.editing && self.scene.focus != 0 && node.node == self.scene.focus
    }

    fn foreground(&self) -> Vec<bool> {
        let mut keep = vec![false; self.nodes.len()];
        for (i, node) in self.nodes.iter().enumerate() {
            keep[i] = self.required(node) || i != 0 && keep[node.parent];
        }
        for i in (1..self.nodes.len()).rev() {
            if keep[i] {
                keep[self.nodes[i].parent] = true;
            }
        }
        keep
    }

    pub fn paint(
        &self,
        images: &Pictures,
        geometry: &mut Vec<(u16, [i32; 10])>,
    ) -> Option<(Builder, Option<Target>)> {
        let (width, height) = self.size;
        let (scene, nodes, flows, boxes) = (self.scene, self.nodes, self.flows, self.boxes);
        let order = stacking::paint_order(nodes);
        let mut prefix = nodes.len();
        let mut foreground = Vec::<bool>::new();
        'frame: loop {
            geometry.clear();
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
            if scene.partial || self.limited || !foreground.is_empty() {
                out.mark_partial();
            }
            let mut target = None;
            let mut frame_images = images.frame();
            let mut layers = layers::Layers::new(nodes.len());
            let mut bottom = i32::from(scene.height);
            for (step, &index) in order.iter().enumerate() {
                let i = usize::from(index);
                if step >= prefix && !foreground[i] {
                    continue;
                }
                let node = nodes[i];
                let mut extent = bottom;
                let complete = out.try_segment(|out| {
                    let Some(view) = layers.select(out, &boxes[i], node)? else {
                        return Some(());
                    };
                    if scene.anchor == Some(i) {
                        let area = boxes[i].area;
                        if (-8192..=8192).contains(&area.x) && (-8192..=119800).contains(&area.y) {
                            out.push(Item::Anchor {
                                area: Bounds {
                                    w: area.w.max(1),
                                    h: area.h.max(1),
                                    ..area
                                },
                            })?;
                        }
                    }
                    let edit = scene.anchor.is_none()
                        && scene.retain
                        && scene.editing
                        && scene.focus != 0
                        && scene.focus == node.node;
                    node.paint(
                        out,
                        &boxes[i],
                        &flows[i],
                        view,
                        &mut frame_images,
                        edit.then_some(&mut target),
                    )?;
                    layers.children(out, view, i, &boxes[i], node)?;
                    if !node.runs.is_empty() || node.picture != 0 || node.field.is_some() {
                        let area = boxes[i].area;
                        extent = extent.max(area.y + area.h);
                    }
                    Some(())
                })?;
                if !complete {
                    if i == 0 || !foreground.is_empty() {
                        return None;
                    }
                    if order[step..]
                        .iter()
                        .any(|&item| self.required(nodes[usize::from(item)]))
                    {
                        foreground = self.foreground();
                        prefix = step * 3 / 4;
                        continue 'frame;
                    }
                    out.limit_height(bottom as u32);
                    break;
                }
                bottom = extent;
                if node.element != 0 {
                    let layout = &boxes[i];
                    let a = layout.area;
                    let c = layout.inner;
                    geometry.push((
                        node.element,
                        [
                            a.x,
                            a.y,
                            a.w,
                            a.h,
                            c.x - a.x,
                            c.y - a.y,
                            c.w.max(0),
                            c.h.max(0),
                            (layout.right - a.x).max(a.w),
                            (layout.bottom - a.y).max(a.h),
                        ],
                    ));
                }
            }
            if !foreground.is_empty() {
                out.limit_height(bottom as u32);
            }
            return Some((out, target));
        }
    }
}
