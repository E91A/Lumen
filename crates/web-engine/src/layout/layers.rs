use super::{Measured, Node, Scene};
use alloc::vec::Vec;
use lumen_page_wire::{
    Bounds, Builder, Item, DOCUMENT, FIRST_REGION, FIXED, MAX_HEIGHT, MAX_REGIONS,
};

pub(super) fn container(nodes: &[&Node], i: usize) -> Option<usize> {
    let node = nodes[i];
    if i == 0 {
        return None;
    }
    if !node.css.out_of_flow() {
        return Some(node.parent);
    }
    let fixed = node.css.fixed();
    let mut p = node.parent;
    while p != 0 {
        if if fixed {
            nodes[p].css.containing
        } else {
            nodes[p].css.positioned()
        } {
            return Some(p);
        }
        p = nodes[p].parent;
    }
    None
}

pub(super) fn extents(scene: &Scene, nodes: &[&Node], boxes: &mut [Measured]) -> (i32, i32) {
    let mut width = i32::from(scene.width);
    let mut height = i32::from(scene.height);
    for i in (0..boxes.len()).rev() {
        let b = &boxes[i];
        let [x, y] = nodes[i].css.overflow;
        let right = if x == 0 { b.right } else { b.area.x + b.area.w };
        let bottom = if y == 0 {
            b.bottom
        } else {
            b.area.y + b.area.h
        };
        if let Some(p) = b.parent {
            boxes[p].right = boxes[p].right.max(right);
            boxes[p].bottom = boxes[p].bottom.max(bottom);
        } else if !nodes[i].css.fixed() {
            width = width.max(right);
            height = height.max(bottom);
        }
    }
    (width, height)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct View {
    layer: u8,
    clip: Option<Bounds>,
}

impl View {
    const ROOT: Self = Self {
        layer: DOCUMENT,
        clip: None,
    };

    pub(super) fn overlaps(self, area: Bounds) -> bool {
        self.clip.is_none_or(|clip| {
            area.x < clip.x + clip.w
                && clip.x < area.x + area.w
                && area.y < clip.y + clip.h
                && clip.y < area.y + area.h
        })
    }

    fn intersect(self, area: Bounds, axes: [u8; 2]) -> Option<Self> {
        let old = self.clip.unwrap_or(Bounds {
            x: 0,
            y: 0,
            w: 8192,
            h: 65535,
        });
        let mut r = old;
        if axes[0] != 0 {
            r.x = r.x.max(area.x);
            r.w = (old.x + old.w).min(area.x + area.w) - r.x;
        }
        if axes[1] != 0 {
            r.y = r.y.max(area.y);
            r.h = (old.y + old.h).min(area.y + area.h) - r.y;
        }
        (r.w > 0 && r.h > 0).then_some(Self {
            layer: self.layer,
            clip: Some(r),
        })
    }
}

pub(super) struct Layers {
    views: Vec<Option<View>>,
    active: View,
    regions: u8,
}

impl Layers {
    pub fn new(n: usize) -> Self {
        Self {
            views: alloc::vec![None; n],
            active: View::ROOT,
            regions: 0,
        }
    }

    pub fn select(&mut self, out: &mut Builder, b: &Measured, node: &Node) -> Option<Option<View>> {
        let inherited = match b.parent {
            Some(index) => self.views[index],
            None if node.css.fixed() => Some(View {
                layer: FIXED,
                clip: None,
            }),
            None => Some(View::ROOT),
        };
        let Some(view) = inherited.filter(|_| !node.transparent) else {
            return Some(None);
        };
        if self.active != view {
            out.push(Item::View {
                layer: view.layer,
                clip: view.clip,
            })?;
            self.active = view;
        }
        Some(Some(view))
    }

    pub fn children(
        &mut self,
        out: &mut Builder,
        view: View,
        index: usize,
        b: &Measured,
        node: &Node,
    ) -> Option<()> {
        let r = b.area;
        let [x, y] = node.css.overflow;
        let width = if x == 2 {
            (b.right - r.x).clamp(r.w, 8192)
        } else {
            r.w
        };
        let height = if y == 2 {
            (b.bottom - r.y).clamp(r.h, MAX_HEIGHT as i32)
        } else {
            r.h
        };
        let child = if x == 0 && y == 0 {
            Some(view)
        } else if (width > r.w || height > r.h)
            && r.w > 0
            && r.h > 0
            && (-8192..=8192).contains(&r.x)
            && (-8192..=MAX_HEIGHT as i32).contains(&r.y)
            && (self.regions as usize) < MAX_REGIONS
        {
            let id = if node.element != 0 {
                node.element
            } else {
                0x8000 + index as u16
            };
            out.push(Item::Region {
                area: r,
                node: id,
                width: width as u16,
                height: height as u32,
            })?;
            let layer = FIRST_REGION + self.regions;
            self.regions += 1;
            Some(View { layer, clip: None })
        } else {
            view.intersect(r, [x, y])
        };
        self.views[index] = child;
        Some(())
    }
}

impl Node {
    pub(super) fn fill(&self, out: &mut Builder, r: Bounds, radius: u8) -> Option<Bounds> {
        if self.background >> 24 != 0 {
            out.push(Item::Box {
                area: r,
                color: self.background,
                radius,
            })?;
        }
        let [t, rt, bt, l] = self
            .css
            .edges
            .unwrap_or([self.css.border; 4])
            .map(|v| i32::from(v.min(32)));
        if let Some(strokes) = self.strokes {
            let sides = [
                Bounds { h: t.min(r.h), ..r },
                Bounds {
                    x: r.x + r.w - rt.min(r.w),
                    w: rt.min(r.w),
                    ..r
                },
                Bounds {
                    y: r.y + r.h - bt.min(r.h),
                    h: bt.min(r.h),
                    ..r
                },
                Bounds { w: l.min(r.w), ..r },
            ];
            for (area, color) in sides.into_iter().zip(strokes) {
                if area.w > 0
                    && area.h > 0
                    && area.x <= 8192
                    && area.y <= MAX_HEIGHT as i32
                    && color >> 24 != 0
                {
                    out.push(Item::Box {
                        area,
                        color,
                        radius: 0,
                    })?;
                }
            }
        } else if t > 0 && self.stroke >> 24 != 0 {
            out.push(Item::Outline {
                area: r,
                color: self.stroke,
                radius,
                width: t as u8,
            })?;
        }
        Some(Bounds {
            x: r.x + l,
            y: r.y + t,
            w: r.w - l - rt,
            h: r.h - t - bt,
        })
    }
}
