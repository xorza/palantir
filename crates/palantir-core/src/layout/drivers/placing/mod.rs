//! Placing: a [`Layout`], an app's or one of palantir's panels,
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
use crate::panels::child_settings::ChildAt;
use crate::panels::layout::Layout;
use crate::panels::measured_children::{MeasureChild, MeasuredChildren, OfferedChild};
use crate::panels::placed_children::{PlacedChildren, PlacedRow};
use crate::panels::run_layout::{Given, RunLayout};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::layout_mode::PlacingId;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::placings::PlacedLayout;
use glam::{BVec2, Vec2};

/// A panel and the layout that sizes it and puts its children.
pub(super) struct Placing<L> {
    node: NodeId,
    layout: L,
    /// The viewport whose content the layout reads.
    viewport: Option<NodeId>,
    /// The axes with no give: a scroll's panned axes, where content takes what it measured.
    rigid: BVec2,
    /// Where a child stands in its slot on an axis that neither it nor the widget aligns.
    child_align: Align,
}

impl<'t> Placing<PlacedLayout<'t>> {
    /// `node`, a placed widget, by the layout `id` an app gave it.
    pub(super) fn placed(tree: &'t Tree, node: NodeId, id: PlacingId) -> Self {
        Self {
            node,
            layout: tree.placings.layout(id),
            viewport: tree.placings.def(id).viewport,
            rigid: BVec2::FALSE,
            child_align: Align::default(),
        }
    }
}

impl<'t, L: Layout<List = ()>> Placing<Given<'t, L>> {
    /// `node`, one of palantir's panels, by the `layout` of it.
    pub(super) fn new(node: NodeId, layout: &'t L) -> Self {
        Self::with_list(node, layout, &())
    }
}

impl<'t, L: Layout> Placing<Given<'t, L>> {
    /// `node`, one of palantir's panels, by the `layout` of it and its `list`.
    pub(super) fn with_list(node: NodeId, layout: &'t L, list: &'t L::List) -> Self {
        Self {
            node,
            layout: Given { layout, list },
            viewport: None,
            rigid: BVec2::FALSE,
            child_align: Align::default(),
        }
    }
}

impl<L: RunLayout> Placing<L> {
    /// This panel with no give on the axes `rigid` sets.
    pub(super) fn rigid_on(self, rigid: BVec2) -> Self {
        Self { rigid, ..self }
    }

    /// This panel with its children at `child_align` where nothing else aligns them.
    pub(super) fn child_align(self, child_align: Align) -> Self {
        Self {
            child_align,
            ..self
        }
    }

    /// What the layout answers for its children. One it did not measure is measured all the same,
    /// so its row holds this pass's answer.
    #[inline(never)]
    pub(super) fn measure(self, pass: &mut LayoutPass<'_>, inner_avail: Size) -> ContentMeasure {
        let tree = pass.tree();
        let mut offered = pass.placing_mut().open(tree, self.node);
        let mut source = PassChildren {
            pass,
            parent: self.node,
            offer: inner_avail,
            stable_from: Size::ZERO,
        };
        let mut children = measured_children(tree, &mut source, &mut offered, 1);
        let Measured { size, floor } = self.layout.run_measure(&mut children);
        if children.measured_count < children.count() {
            for child in &offered {
                if child.measured_in == 0 {
                    source.measure(child.child_at.node_idx, Room::ALL, Room::ALL);
                }
            }
        }
        let stable_from = source.stable_from;
        pass.placing_mut().close(offered);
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
        let mut offered = pass.placing_mut().open(tree, self.node);
        let mut turn = 0;
        for (axis, req) in query.sizes() {
            let offer = match req {
                LenReq::MinContent => axis.compose_size(0.0, f32::INFINITY),
                LenReq::MaxContent => Size::INF,
            };
            let mut source = IntrinsicChildren {
                pass,
                query,
                req,
                offer,
            };
            turn += 1;
            let mut children = measured_children(tree, &mut source, &mut offered, turn);
            let answer = self.layout.run_content_size(&mut children, axis, req);
            let size = if let Some(size) = answer {
                size
            } else {
                turn += 1;
                let mut children = measured_children(tree, &mut source, &mut offered, turn);
                let Measured { size, floor } = self.layout.run_measure(&mut children);
                axis.main(match req {
                    LenReq::MinContent => floor,
                    LenReq::MaxContent => size,
                })
            };
            content.set(axis, req, size);
        }
        pass.placing_mut().close(offered);
    }

    #[inline(never)]
    pub(super) fn arrange(self, pass: &mut LayoutPass<'_>, inner: Size) {
        let run = self.place(pass, inner);
        for row in run.clone() {
            let PlacedRow {
                child_at: ChildAt { node_idx, .. },
                rect,
                ..
            } = pass.placing().rows[row];
            match rect {
                Some(rect) => {
                    let Rect { min, size } = rect;
                    // Not finite where any of the four is not.
                    let finite = (min.x + min.y + size.w + size.h).is_finite();
                    if !finite || size.w < 0.0 || size.h < 0.0 {
                        let layout = &pass.tree().records.layout()[node_idx as usize];
                        check_odd_rect(row - run.start, rect, layout.least_offer());
                    }
                    pass.arrange(NodeId(node_idx), rect);
                }
                None => pass.put_nowhere(NodeId(node_idx)),
            }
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
                child_at: tree.child_at(child.id),
                measured,
                rect: None,
            });
        }
        let PlacingScratch {
            free_lists: _,
            rows,
            works,
            kept,
        } = pass.placing_mut();
        let mut children = PlacedChildren {
            size: inner,
            content,
            child_rows: &mut rows[first..],
            tables: tree.settings_tables(),
            child_align: tree.panel(self.node).child_align.or(self.child_align),
            rigid: self.rigid,
        };
        self.layout
            .run_place(works, kept.of(self.node), &mut children);
        first..rows.len()
    }
}

/// The children of a panel of `tree` as its layout measures them, in run `turn` over `offered`.
fn measured_children<'c>(
    tree: &'c Tree,
    source: &'c mut dyn MeasureChild,
    offered: &'c mut [OfferedChild],
    turn: u32,
) -> MeasuredChildren<'c> {
    MeasuredChildren {
        source,
        offered,
        tables: tree.settings_tables(),
        turn,
        measured_count: 0,
    }
}

/// Panics unless `rect`, not finite or of a size under zero, is one that child `idx` may have: finite,
/// and no less than the `least` its margin takes back.
#[cold]
#[inline(never)]
fn check_odd_rect(idx: usize, rect: Rect, least: Size) {
    let Rect { min, size } = rect;
    assert!(
        min.is_finite() && size.w.is_finite() && size.h.is_finite(),
        "a layout put its child {idx} at {rect:?}, not a finite rect",
    );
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

#[cfg(test)]
mod tests;
