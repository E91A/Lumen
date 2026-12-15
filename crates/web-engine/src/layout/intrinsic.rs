use super::{Flow, Node};
use alloc::{vec, vec::Vec};

#[derive(Default, Clone, Copy)]
pub(super) struct Hint {
    width: f32,
    minimum: f32,
    percentage_image: bool,
    pub basis: Option<f32>,
}

pub(super) fn measure(nodes: &[&Node], flows: &[Flow]) -> Vec<Hint> {
    if !nodes.iter().any(|n| n.natural > 0) {
        return Vec::new();
    }
    let mut hints = vec![Hint::default(); nodes.len()];
    for i in (1..nodes.len()).rev() {
        let node = nodes[i];
        let css = &node.css;
        if matches!(css.position.as_str(), "fixed" | "absolute") {
            continue;
        }
        let row = nodes[node.parent].css.row();
        let mut hint = hints[i];
        if node.natural > 0 {
            hint.width = f32::from(node.natural.min(2048));
            hint.minimum = hint.width;
            hint.percentage_image = matches!(css.width(), Some((_, true)));
        }
        let minimum = css.preferred(hint.minimum.max(flows[i].intrinsic_width(!node.nowrap)));
        let width = css.preferred(hint.width.max(flows[i].intrinsic_width(false)));
        if row && hint.percentage_image && css.natural_basis() && width > 0. {
            hints[i].basis = Some(if css.constrained_width() {
                minimum
            } else {
                width
            });
        }
        let container = &mut hints[node.parent];
        let merge = |current: f32, next: f32| {
            if row {
                (current + next).min(8192.)
            } else {
                current.max(next)
            }
        };
        container.width = merge(container.width, width);
        container.minimum = merge(container.minimum, minimum);
        if !matches!(css.width(), Some((_, false))) {
            container.percentage_image |= hint.percentage_image;
        }
    }
    hints
}
