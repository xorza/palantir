//! [`PanelRun`]: a layout sizes a widget from its children and puts them where they go, the latter
//! with the size the widget got and the content of a viewport beside it at hand.

mod intrinsic_children;
mod pass_children;
pub(crate) mod placing_scratch;

use std::ops::Range;

use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::layout_scratch::LayoutScratch;
use crate::layout::node_measure::ContentMeasure;
use crate::layout::panel_run::intrinsic_children::IntrinsicChildren;
use crate::layout::panel_run::pass_children::PassChildren;
use crate::layout::panel_run::placing_scratch::PlacingScratch;
use crate::layout::pass::LayoutPass;
use crate::panels::layers::Layers;
use crate::panels::measured_children::{MeasureChild, MeasuredChildren, OfferedChild};
use crate::panels::own_size::OwnSize;
use crate::panels::place_ctx::PlaceRoom;
use crate::panels::placed_children::{PlacedChildren, PlacedRow};
use crate::panels::settings_tables::ChildAt;
use crate::panels::work_pool::WorkPool;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::primitives::layout::room::Room;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::scene::tree::Tree;
use crate::scene::tree::layout_def::StoredLayout;
use crate::scene::tree::node_id::NodeId;
use glam::Vec2;

/// A panel and the layout that sizes it and puts its children.
///
/// [`Self::measure`] and [`Self::arrange`], through which a tree nests, are never inlined: each level
/// would hold more of the stack, and a deep tree outgrow the fastest cache.
pub(super) struct PanelRun<'t> {
    node: NodeId,
    pans: ScrollAxes,
    run: LayoutRun<'t>,
}

/// What runs over the children: core's own layers, or a layout of any type.
enum LayoutRun<'t> {
    Layers(Layers),
    Stored {
        layout: StoredLayout<'t>,
        own: OwnSize<'t>,
    },
}

impl<'t> PanelRun<'t> {
    /// `node` of `tree` by its layout; `None` for a leaf, which has no children.
    #[expect(
        clippy::inline_always,
        reason = "else a call for each leaf, which cost a grid 5 % of its layout"
    )]
    #[inline(always)]
    pub(super) fn new(tree: &'t Tree, node: NodeId) -> Option<Self> {
        let settings = tree.cur.settings(node);
        let core = settings.core;
        let run = match core.meta.layout() {
            NodeLayout::Leaf => return None,
            NodeLayout::Layers(child_align) => LayoutRun::Layers(Layers { child_align }),
            NodeLayout::Stored(id) => LayoutRun::Stored {
                layout: tree.stored_layout(id),
                own: OwnSize(settings),
            },
        };
        Some(Self {
            node,
            pans: core.meta.pans(),
            run,
        })
    }

    /// What the layout answers for its children. One it did not measure is measured all the same,
    /// so its row holds this pass's answer.
    #[inline(never)]
    pub(super) fn measure(&self, pass: &mut LayoutPass<'_>, inner_avail: Size) -> ContentMeasure {
        let tree = pass.tree();
        if let LayoutRun::Stored { .. } = self.run {
            pass.count_measure_call(self.node);
        }
        let mut offered = pass.scratch_mut().placing.open(tree, self.node);
        let mut source = PassChildren {
            pass,
            parent: self.node,
            offer: inner_avail,
            stable_from: Size::ZERO,
        };
        let mut children = measured_children(tree, &mut source, &mut offered, 1);
        let Measured { size, floor } = self.run.measure(&mut children);
        if children.measured_count < children.count() {
            for child in &offered {
                if child.measured_in == 0 {
                    source.measure(child.child_at.node_idx, Room::ALL, Room::ALL);
                }
            }
        }
        let stable_from = source.stable_from;
        pass.scratch_mut().placing.close(offered);
        ContentMeasure {
            size,
            floor,
            stable_from,
        }
    }

    /// The content sizes the layout answers, else its own measure: with no room along the axis for
    /// the least, and no bound for the most and on the other axis.
    pub(super) fn intrinsic(
        &self,
        pass: &mut IntrinsicPass<'_>,
        query: IntrinsicQuery,
        content: &mut IntrinsicSizes,
    ) {
        let tree = pass.tree;
        let mut offered = pass.scratch.placing.open(tree, self.node);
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
            let answer = self.run.content_size(&mut children, axis, req);
            let size = if let Some(size) = answer {
                size
            } else {
                turn += 1;
                let mut children = measured_children(tree, &mut source, &mut offered, turn);
                let Measured { size, floor } = self.run.measure(&mut children);
                axis.main(match req {
                    LenReq::MinContent => floor,
                    LenReq::MaxContent => size,
                })
            };
            content.set(axis, req, size);
        }
        pass.scratch.placing.close(offered);
    }

    /// Arranges each child where the layout puts it in the inner box, of size `inner`, and in its
    /// coordinates: [`LayoutPass::arrange`] moves each onto the page with a single add, so a moved subtree is
    /// rebuilt exactly. Nothing gives way on an axis the panel pans.
    #[inline(never)]
    pub(super) fn arrange(&self, pass: &mut LayoutPass<'_>, inner: Size) {
        let run = self.place(pass, inner);
        for row in run.clone() {
            let PlacedRow {
                child_at: ChildAt { node_idx, .. },
                rect,
                ..
            } = pass.scratch().placing.rows[row];
            match rect {
                Some(rect) => {
                    let Rect { min, size } = rect;
                    // Not finite where any of the four is not.
                    let finite = (min.x + min.y + size.w + size.h).is_finite();
                    if !finite || size.w < 0.0 || size.h < 0.0 {
                        let layout = &pass.tree().cur.nodes.layout()[node_idx as usize];
                        check_odd_rect(row - run.start, rect, layout.least_offer());
                    }
                    pass.arrange(NodeId(node_idx), rect);
                }
                None => pass.put_nowhere(NodeId(node_idx)),
            }
        }
        pass.scratch_mut().placing.rows.truncate(run.start);
    }

    /// Has the layout put the children, and answers where [`PlacingScratch`] holds them and their
    /// rects.
    ///
    /// Never inlined, so that a level of nesting costs [`Self::arrange`] none of its stack.
    #[inline(never)]
    fn place(&self, pass: &mut LayoutPass<'_>, inner: Size) -> Range<usize> {
        let tree = pass.tree();
        let room = pass.place_room(self.node, inner);
        let rigid = self.pans.pan_mask();
        if let LayoutRun::Stored { .. } = self.run {
            pass.count_place_call(self.node);
        }
        // A child may be a placed widget too: each run stacks its children over those of the run
        // around it.
        let first = pass.scratch().placing.rows.len();
        for child in tree.children(self.node) {
            if child.visibility.is_collapsed() {
                pass.zero_subtree(child.id, Vec2::ZERO);
                continue;
            }
            let measured = pass.measured(child.id).rigid_on(rigid);
            let rows = &mut pass.scratch_mut().placing.rows;
            rows.push(PlacedRow {
                child_at: tree.cur.child_at(child.id),
                measured,
                rect: None,
            });
        }
        let LayoutScratch { placing, kept, .. } = pass.scratch_mut();
        let PlacingScratch { rows, works, .. } = placing;
        let mut children = PlacedChildren {
            child_rows: &mut rows[first..],
            tables: tree.cur.settings_tables(),
            rigid,
        };
        self.run
            .place(room, works, kept.of(self.node), &mut children);
        first..rows.len()
    }
}

impl LayoutRun<'_> {
    #[inline]
    fn measure(&self, children: &mut MeasuredChildren<'_>) -> Measured {
        match self {
            Self::Layers(_) => Layers::measure(children),
            Self::Stored { layout, own } => layout.store.measure(layout.idx, *own, children),
        }
    }

    #[inline]
    fn content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        match self {
            Self::Layers(_) => Some(Layers::largest(children, axis, req)),
            Self::Stored { layout, own } => layout
                .store
                .content_size(layout.idx, *own, children, axis, req),
        }
    }

    #[inline]
    fn place(
        &self,
        room: PlaceRoom,
        works: &mut WorkPool,
        kept: &[u32],
        children: &mut PlacedChildren<'_>,
    ) {
        match self {
            Self::Layers(layers) => layers.place(room.size, children),
            Self::Stored { layout, own } => layout
                .store
                .place(layout.idx, *own, room, works, kept, children),
        }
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
        tables: tree.cur.settings_tables(),
        turn,
        measured_count: 0,
    }
}

/// Panics unless `rect`, not finite or of a size under zero, is one that child `idx` may have:
/// finite, and no less than the `least` its margin takes back.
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
