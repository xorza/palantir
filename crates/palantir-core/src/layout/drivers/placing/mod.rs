//! Placing: a widget's own fn puts its children where they go, run in arrange, with the size the
//! widget got and the content of a viewport beside it at hand.

use crate::layout::measured::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::layout_mode::PlacingId;
use crate::primitives::layout::placed_children::PlacedChildren;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use glam::Vec2;

#[derive(Clone, Copy, Debug)]
pub(super) struct Placing {
    node: NodeId,
    id: PlacingId,
}

impl Placing {
    pub(super) const fn new(node: NodeId, id: PlacingId) -> Self {
        Self { node, id }
    }

    /// The children add nothing. Each is measured all the same, so its row holds this pass's
    /// answer and not another's, which the measure cache would keep.
    pub(super) fn measure(self, pass: &mut LayoutPass<'_>, inner_avail: Size) -> ContentMeasure {
        let tree = pass.tree();
        let mut stable_from = Size::ZERO;
        for child in tree.children(self.node) {
            stable_from = stable_from.max(pass.measure(child.id, inner_avail).stable_from);
        }
        ContentMeasure {
            stable_from,
            ..ContentMeasure::ZERO
        }
    }

    pub(super) fn arrange(self, pass: &mut LayoutPass<'_>, inner: Size) {
        let tree = pass.tree();
        let content = tree
            .placings
            .def(self.id)
            .viewport
            .map(|viewport| pass.scroll_content(viewport));
        pass.count_place_call();
        // A child may be placed by a fn too: each run stacks its rects over those of the run around
        // it.
        let start = pass.placed_rects_mut().len();
        let rects = pass.placed_rects_mut();
        rects.extend(tree.children(self.node).map(|_| Rect::ZERO));
        let mut children = PlacedChildren {
            size: inner,
            content,
            rects: &mut rects[start..],
        };
        tree.placings.place(self.id, &mut children);
        for (idx, child) in tree.children(self.node).enumerate() {
            let rect = pass.placed_rects_mut()[start + idx];
            assert!(
                rect.min.is_finite()
                    && Vec2::from(rect.size).is_finite()
                    && rect.size.w >= 0.0
                    && rect.size.h >= 0.0,
                "a placed widget put its child {idx} at {rect:?}, not a finite rect of a length each way",
            );
            pass.arrange(child.id, rect);
        }
        pass.placed_rects_mut().truncate(start);
    }

    /// The content of the viewport the fn reads: a sibling's, so it may change with nothing in this
    /// subtree changed.
    pub(super) fn viewport_content(self, tree: &Tree, layout: &PlaneLayout) -> Option<Size> {
        let viewport = tree.placings.def(self.id).viewport?;
        Some(layout.scroll_content[viewport.idx()])
    }
}

#[cfg(test)]
mod tests;
