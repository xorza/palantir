//! The absolute-position driver: children sit at their own offsets; the container reports the extent covering them.

use crate::layout::drivers::{LayoutDriver, per_axis_hug};
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_range::IntrinsicRange;
use crate::layout::measured::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::offer;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;

#[derive(Clone, Copy, Debug)]
pub(super) struct Canvas {
    node: NodeId,
}

impl Canvas {
    pub(super) const fn new(node: NodeId) -> Self {
        Self { node }
    }
}

impl LayoutDriver for Canvas {
    fn outside_input(self, _tree: &Tree, _layout: &PlaneLayout) -> Option<Size> {
        None
    }

    /// Children sit at their `bounds.pos` (parent-inner coords), each measured against the room
    /// past where it sits; see [`per_axis_hug::measure`].
    ///
    /// A `Hug` axis reports `max(child_pos + child_desired)`; a bounded one `max(child_desired)`, no
    /// further than its offer, as WPF's `Canvas.MeasureOverride` asks for nothing: no child widens
    /// the canvas or moves what stands beside it. An offer the children fill holds alone, a smaller
    /// one giving less. Refused: a canvas that keeps its content's width and gives way at arrange
    /// alone, as the row beside it measures that width. Negative positions render outside `inner` (the
    /// running max starts at 0); build scrollable negative-origin canvases on
    /// [`crate::widgets::scroll::Scroll`].
    ///
    /// A bounded axis has no floor: a child larger than the canvas overflows it, as in CSS scroll
    /// containers and WPF's Canvas. A floor would rise through every `Fill` parent and push a
    /// window's layout past the window.
    fn measure(self, pass: &mut LayoutPass<'_>, inner_avail: Size) -> ContentMeasure {
        let hug = pass.tree().records.layout()[self.node.idx()]
            .size
            .hug_mask();
        let measured =
            per_axis_hug::measure(pass, self.node, inner_avail, |tree, c| tree.bounds(c).pos);
        let bounded = |size: f32, offer: f32, from: f32| {
            if size > offer {
                offer::AT_OFFER_ONLY
            } else {
                from.max(size)
            }
        };
        let ContentMeasure {
            size,
            floor,
            stable_from,
        } = measured;
        ContentMeasure {
            size: size.select(hug, size.min(inner_avail)),
            floor: floor.select(hug, Size::ZERO),
            stable_from: stable_from.select(
                hug,
                Size::new(
                    bounded(size.w, inner_avail.w, stable_from.w),
                    bounded(size.h, inner_avail.h, stable_from.h),
                ),
            ),
        }
    }

    /// Each child gets a slot at `bounds.pos`, sized per its desired size; `Fill` falls back to intrinsic as in `measure`.
    fn arrange(self, pass: &mut LayoutPass<'_>, inner: Size) {
        let tree = pass.tree();
        let canvas_size = tree.records.layout()[self.node.idx()].size;
        for child in tree.children(self.node) {
            let c = child.id;
            let placed = pass.placed(c);
            let pos = placed.bounds.pos;
            // A bounded axis gives the room past the child's position, exactly what `measure` offered, so a wrapping child arranges at the width it shaped against. A Hug axis gives the desired.
            let room = per_axis_hug::room(tree, c, inner, pos);
            let slot = pass.desired(c).select(canvas_size.hug_mask(), room);
            let child_rect = Rect {
                min: pos,
                size: placed.arrange_size(slot),
            };
            pass.arrange(c, child_rect);
        }
    }

    /// Intrinsic size of a Canvas, mirroring `measure`: `Hug` returns `max(child.pos + child.intrinsic)`; `Fill` drops the offset so a `.at(...)` past `available` cannot floor it, and has no min-content, as `measure` gives it no floor.
    fn intrinsic(self, pass: &mut IntrinsicPass<'_>, query: IntrinsicQuery) -> IntrinsicRange {
        let axis = query.axis();
        let hug = axis
            .main_sizing(pass.tree().records.layout()[self.node.idx()].size)
            .is_hug();
        let range = pass.children_max(self.node, query, |tree, c| {
            if hug {
                axis.main_v(tree.bounds(c).pos)
            } else {
                0.0
            }
        });
        if hug {
            range
        } else {
            IntrinsicRange { min: 0.0, ..range }
        }
    }
}

#[cfg(test)]
mod tests;
