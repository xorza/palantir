//! Placing: a [`Layout`](crate::panels::layout::Layout), an app's or one of palantir's panels,
//! sizes a widget from its children and puts them where they go, the latter with the size the
//! widget got and the content of a viewport beside it at hand.

mod intrinsic_children;
mod pass_children;
pub(crate) mod placing_scratch;

use std::ops::Range;

use crate::layout::drivers::placing::intrinsic_children::IntrinsicChildren;
use crate::layout::drivers::placing::pass_children::PassChildren;
use crate::layout::drivers::placing::placing_scratch::PlacingScratch;
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::node_measure::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::panels::measured_children::{MeasureChild as _, MeasuredChildren};
use crate::panels::placed_children::{PlacedChildren, PlacedRow};
use crate::panels::run_layout::RunLayout;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::layout_mode::PlacingId;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use glam::{BVec2, Vec2};

/// A panel and the layout that sizes it and puts its children.
pub(super) struct Placing<'t, L: ?Sized> {
    node: NodeId,
    layout: &'t L,
    /// The viewport whose content the layout reads.
    viewport: Option<NodeId>,
    /// The axes with no give: a scroll's panned axes, where content takes what it measured.
    rigid: BVec2,
}

impl<'t> Placing<'t, dyn RunLayout + 't> {
    /// `node`, a placed widget, by the layout `id` an app gave it.
    pub(super) fn placed(tree: &'t Tree, node: NodeId, id: PlacingId) -> Self {
        Self {
            viewport: tree.placings.def(id).viewport,
            ..Self::new(node, tree.placings.layout(id))
        }
    }
}

impl<'t, L: RunLayout + ?Sized> Placing<'t, L> {
    /// `node`, one of palantir's panels, by the `layout` of it.
    pub(super) const fn new(node: NodeId, layout: &'t L) -> Self {
        Self {
            node,
            layout,
            viewport: None,
            rigid: BVec2::FALSE,
        }
    }

    /// This panel with no give on the axes `rigid` sets.
    pub(super) const fn rigid_on(self, rigid: BVec2) -> Self {
        Self { rigid, ..self }
    }

    /// What the layout answers for its children. One it did not measure is measured all the same,
    /// so its row holds this pass's answer.
    #[inline(never)]
    pub(super) fn measure(self, pass: &mut LayoutPass<'_>, inner_avail: Size) -> ContentMeasure {
        let tree = pass.tree();
        let run = pass.placing_mut().open(tree, self.node);
        let mut source = PassChildren {
            pass,
            run,
            offer: inner_avail,
            stable_from: Size::ZERO,
        };
        let mut children = MeasuredChildren::new(&mut source, run.count);
        let Measured { size, floor } = self.layout.run_measure(&mut children);
        for idx in 0..run.count {
            source.measure(idx, Room::ALL, Room::ALL);
        }
        let stable_from = source.stable_from;
        pass.placing_mut().close(run);
        ContentMeasure {
            size,
            floor,
            stable_from,
        }
    }

    /// The content sizes the layout answers, else its own measure: with no room along the axis for
    /// the least, and no bound for the most and on the other axis.
    pub(super) fn intrinsic(
        self,
        pass: &mut IntrinsicPass<'_>,
        query: IntrinsicQuery,
        content: &mut IntrinsicSizes,
    ) {
        let tree = pass.tree();
        let mut run = pass.placing_mut().open(tree, self.node);
        for (axis, req) in query.sizes() {
            let offer = match req {
                LenReq::MinContent => axis.compose_size(0.0, f32::INFINITY),
                LenReq::MaxContent => Size::INF,
            };
            let mut source = IntrinsicChildren {
                pass,
                run,
                query,
                req,
                offer,
            };
            let mut children = MeasuredChildren::new(&mut source, run.count);
            let answer = self.layout.run_content_size(&mut children, axis, req);
            run = run.next();
            let size = if let Some(size) = answer {
                size
            } else {
                source.run = run;
                let mut children = MeasuredChildren::new(&mut source, run.count);
                let Measured { size, floor } = self.layout.run_measure(&mut children);
                run = run.next();
                axis.main(match req {
                    LenReq::MinContent => floor,
                    LenReq::MaxContent => size,
                })
            };
            content.set(axis, req, size);
        }
        pass.placing_mut().close(run);
    }

    #[inline(never)]
    pub(super) fn arrange(self, pass: &mut LayoutPass<'_>, inner: Size) {
        let run = self.place(pass, inner);
        for at in run.clone() {
            let PlacedRow { node_idx, rect, .. } = pass.placing().rows[at];
            pass.arrange(NodeId(node_idx), rect);
        }
        pass.placing_mut().rows.truncate(run.start);
    }

    /// Has the layout put the children, and answers where [`PlacingScratch`] holds them and their
    /// rects.
    ///
    /// Never inlined, so that a level of nesting costs [`Self::arrange`] none of its stack.
    #[inline(never)]
    fn place(self, pass: &mut LayoutPass<'_>, inner: Size) -> Range<usize> {
        let tree = pass.tree();
        let content = self.viewport.map(|viewport| pass.scroll_content(viewport));
        // A child may be a placed widget too: each run stacks its children over those of the run
        // around it.
        let first = pass.placing().rows.len();
        for child in tree.children(self.node) {
            if child.visibility.is_collapsed() {
                pass.zero_subtree(child.id, Vec2::ZERO);
                continue;
            }
            let measured = pass.placed(child.id).rigid_on(self.rigid).measured;
            let scratch = pass.placing_mut();
            scratch.rows.push(PlacedRow {
                node_idx: child.id.0,
                bounds_idx: tree.records.extras()[child.id.idx()].bounds,
                measured,
                rect: Rect::ZERO,
            });
        }
        let PlacingScratch {
            offered: _,
            rows,
            works,
        } = pass.placing_mut();
        let mut children = PlacedChildren {
            size: inner,
            content,
            rows: &mut rows[first..],
            layouts: tree.records.layout(),
            bounds: &tree.bounds_table,
            child_align: tree.panel(self.node).child_align,
            rigid: self.rigid,
        };
        self.layout.run_place(works, &mut children);
        for (idx, row) in rows[first..].iter().enumerate() {
            let rect = row.rect;
            let Rect { min, size } = rect;
            // Not finite where any of the four is not.
            let finite = (min.x + min.y + size.w + size.h).is_finite();
            if finite && size.w >= 0.0 && size.h >= 0.0 {
                continue;
            }
            assert!(
                finite,
                "a layout put its child {idx} at {rect:?}, not a finite rect",
            );
            let least = tree.records.layout()[row.node_idx as usize].least_offer();
            assert!(
                size.w >= least.w,
                "a layout put its child {idx} at {rect:?}, narrower than {}",
                least.w,
            );
            assert!(
                size.h >= least.h,
                "a layout put its child {idx} at {rect:?}, lower than {}",
                least.h,
            );
        }
        first..rows.len()
    }
}

#[cfg(test)]
mod tests;
