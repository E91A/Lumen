use super::{math::Calculations, Flow, Node};
use alloc::{string::String, vec::Vec};
use core::slice;
use taffy::{
    compute::{
        compute_block_layout, compute_cached_layout, compute_flexbox_layout, compute_grid_layout,
        compute_hidden_layout, compute_leaf_layout, compute_oof_layout, compute_root_layout,
        round_layout, BlockContext,
    },
    prelude::*,
    Cache, CacheTree, CalcHandle, LayoutBlockContainer, LayoutContainingBlock,
    LayoutFlexboxContainer, LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree,
    RoundTree, RunMode, TraversePartialTree, TraverseTree,
};

struct Entry {
    style: Style,
    children: Vec<NodeId>,
    positioned: Vec<NodeId>,
    cache: Cache,
    unrounded: Layout,
    layout: Layout,
}

impl Entry {
    fn new(style: Style) -> Self {
        Self {
            style,
            children: Vec::new(),
            positioned: Vec::new(),
            cache: Cache::default(),
            unrounded: Layout::with_order(0),
            layout: Layout::with_order(0),
        }
    }
}

pub(super) struct Tree<'a> {
    entries: Vec<Entry>,
    nodes: &'a [&'a Node],
    flows: &'a [Flow],
    pub math: Calculations<'a>,
}

impl<'a> Tree<'a> {
    pub fn new(nodes: &'a [&'a Node], flows: &'a [Flow], root: Style) -> Self {
        let mut entries = Vec::with_capacity(nodes.len() + 1);
        entries.push(Entry::new(root));
        Self {
            entries,
            nodes,
            flows,
            math: Calculations::default(),
        }
    }

    pub fn append(&mut self, style: Style, parent: Option<usize>) {
        let target = parent.map_or(0, |p| p + 1);
        let id = self.entries.len();
        self.entries[target].children.push(NodeId::from(id));
        self.entries.push(Entry::new(style));
    }

    pub fn measure(&mut self, viewport: Size<AvailableSpace>) {
        let root = NodeId::new(0);
        compute_root_layout(self, root, viewport);
        round_layout(self, root);
    }

    pub fn layout(&self, index: usize) -> &Layout {
        &self.entries[index + 1].layout
    }

    fn arrange(
        &mut self,
        id: NodeId,
        input: LayoutInput,
        block: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        if input.run_mode == RunMode::PerformHiddenLayout {
            return compute_hidden_layout(self, id);
        }
        compute_cached_layout(self, id, input, |tree, id, params| {
            let index = usize::from(id);
            let current = &tree.entries[index];
            let mut output = if current.style.display == Display::None {
                compute_hidden_layout(tree, id)
            } else if current.children.is_empty() {
                compute_leaf_layout(
                    params,
                    &current.style,
                    |token, base| tree.math.resolve(token, base),
                    |known, available| {
                        if index == 0 {
                            return Size::ZERO;
                        }
                        tree.flows[index - 1].measure(tree.nodes[index - 1], known, available)
                    },
                )
            } else {
                match current.style.display {
                    Display::Grid => compute_grid_layout(tree, id, params),
                    Display::Flex => compute_flexbox_layout(tree, id, params),
                    Display::FlowRoot => compute_block_layout(tree, id, params, None),
                    Display::Block => compute_block_layout(tree, id, params, block),
                    Display::None => unreachable!(),
                }
            };
            if params.run_mode == RunMode::PerformLayout {
                compute_oof_layout(tree, id, &mut output);
            }
            output
        })
    }
}

impl TraversePartialTree for Tree<'_> {
    type ChildIter<'a>
        = core::iter::Copied<slice::Iter<'a, NodeId>>
    where
        Self: 'a;

    fn child_ids(&self, id: NodeId) -> Self::ChildIter<'_> {
        self.entries[usize::from(id)].children.iter().copied()
    }

    fn child_count(&self, id: NodeId) -> usize {
        self.entries[usize::from(id)].children.len()
    }

    fn get_child_id(&self, id: NodeId, position: usize) -> NodeId {
        self.entries[usize::from(id)].children[position]
    }
}

impl TraverseTree for Tree<'_> {}

impl CacheTree for Tree<'_> {
    fn cache_get(&self, id: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.entries[usize::from(id)].cache.get(input)
    }

    fn cache_store(&mut self, id: NodeId, input: &LayoutInput, result: LayoutOutput) {
        self.entries[usize::from(id)].cache.store(input, result);
    }

    fn cache_clear(&mut self, id: NodeId) {
        self.entries[usize::from(id)].cache.clear();
    }
}

impl LayoutPartialTree for Tree<'_> {
    type CustomIdent = String;
    type CoreContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_core_container_style(&self, id: NodeId) -> &Style {
        &self.entries[usize::from(id)].style
    }

    fn set_unrounded_layout(&mut self, id: NodeId, layout: &Layout) {
        self.entries[usize::from(id)].unrounded = *layout;
    }

    fn resolve_calc_value(&self, token: CalcHandle, basis: f32) -> f32 {
        self.math.resolve(token, basis)
    }

    fn compute_child_layout(&mut self, id: NodeId, input: LayoutInput) -> LayoutOutput {
        self.arrange(id, input, None)
    }
}

impl LayoutContainingBlock for Tree<'_> {
    type OofItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_oof_item_style(&self, id: NodeId) -> &Style {
        self.get_core_container_style(id)
    }

    fn clear_hoisted_children(&mut self, id: NodeId) {
        self.entries[usize::from(id)].positioned.clear()
    }

    fn add_hoisted_children(&mut self, id: NodeId, children: &[NodeId]) {
        self.entries[usize::from(id)]
            .positioned
            .extend_from_slice(children)
    }
}

impl RoundTree for Tree<'_> {
    fn get_unrounded_layout(&self, id: NodeId) -> Layout {
        self.entries[usize::from(id)].unrounded
    }

    fn set_final_layout(&mut self, id: NodeId, layout: &Layout) {
        self.entries[usize::from(id)].layout = *layout;
    }

    fn is_out_of_flow(&self, id: NodeId) -> bool {
        let style = self.get_core_container_style(id);
        style.display != Display::None && style.position.is_out_of_flow()
    }

    fn hoisted_child_count(&self, id: NodeId) -> usize {
        self.entries[usize::from(id)].positioned.len()
    }

    fn get_hoisted_child_id(&self, id: NodeId, index: usize) -> NodeId {
        self.entries[usize::from(id)].positioned[index]
    }
}

impl LayoutBlockContainer for Tree<'_> {
    type BlockContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type BlockItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_block_container_style(&self, id: NodeId) -> &Style {
        self.get_core_container_style(id)
    }

    fn get_block_child_style(&self, id: NodeId) -> &Style {
        self.get_core_container_style(id)
    }

    fn compute_block_child_layout(
        &mut self,
        id: NodeId,
        input: LayoutInput,
        context: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.arrange(id, input, context)
    }
}

impl LayoutFlexboxContainer for Tree<'_> {
    type FlexboxContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_flexbox_container_style(&self, id: NodeId) -> &Style {
        self.get_core_container_style(id)
    }

    fn get_flexbox_child_style(&self, id: NodeId) -> &Style {
        self.get_core_container_style(id)
    }
}

impl LayoutGridContainer for Tree<'_> {
    type GridContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type GridItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_grid_container_style(&self, id: NodeId) -> &Style {
        self.get_core_container_style(id)
    }

    fn get_grid_child_style(&self, id: NodeId) -> &Style {
        self.get_core_container_style(id)
    }
}
