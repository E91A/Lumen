use super::{Node, MAX_DEPTH, MAX_NODES};
use alloc::{vec, vec::Vec};

const _: () = assert!(MAX_NODES <= u16::MAX as usize);

pub(super) fn paint_order(nodes: &[&Node]) -> Vec<u16> {
    let count = nodes.len();
    if !nodes.iter().any(|node| node.stack.unwrap_or(0) != 0) {
        return (0..count as u16).collect();
    }
    let mut contexts = vec![0u16; count];
    let mut entries = Vec::with_capacity(count);
    for (index, node) in nodes.iter().enumerate().skip(1) {
        let context = contexts[node.parent];
        let rank = node.stack.unwrap_or(0);
        let owner = if rank > 0 {
            context
        } else {
            node.parent as u16
        };
        contexts[index] = if node.stack.is_some() {
            index as u16
        } else {
            context
        };
        entries.push((owner, rank, index as u16));
    }
    entries.sort_unstable();
    let mut first = contexts;
    first.fill(0);
    let mut next = vec![0u16; count];
    for (parent, _, index) in entries.into_iter().rev() {
        next[usize::from(index)] = first[usize::from(parent)];
        first[usize::from(parent)] = index;
    }

    let mut pending = Vec::with_capacity(MAX_DEPTH + 1);
    let mut order = Vec::with_capacity(count);
    pending.push(0u16);
    while let Some(index) = pending.pop() {
        order.push(index);
        let i = usize::from(index);
        if next[i] != 0 {
            pending.push(next[i]);
        }
        if first[i] != 0 {
            pending.push(first[i]);
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(input: &[(usize, Option<i32>)]) -> Vec<u16> {
        let nodes: Vec<_> = input
            .iter()
            .map(|&(parent, stack)| Node {
                parent,
                stack,
                ..Node::default()
            })
            .collect();
        paint_order(&nodes.iter().collect::<Vec<_>>())
    }

    #[test]
    fn descendants_share_ranks_only_inside_their_context() {
        assert_eq!(
            order(&[
                (0, None),
                (0, None),
                (1, Some(2)),
                (2, Some(-2)),
                (1, Some(1)),
                (0, Some(1)),
                (4, Some(90))
            ]),
            [0, 1, 4, 6, 5, 2, 3]
        );
        assert_eq!(
            order(&[(0, None), (0, Some(0)), (1, Some(20)), (0, Some(1))]),
            [0, 1, 2, 3]
        );
    }

    #[test]
    fn ties_preserve_document_order_and_negative_siblings_paint_first() {
        assert_eq!(
            order(&[
                (0, None),
                (0, None),
                (0, Some(i32::MAX)),
                (0, Some(i32::MIN)),
                (0, Some(i32::MAX))
            ]),
            [0, 3, 1, 2, 4]
        );
    }
}
