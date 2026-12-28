//! The measure ZStack and Canvas share: children that each sit at an offset and grow the panel per
//! axis.

use crate::layout::measured::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::offer;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use glam::Vec2;

/// What `inner` leaves `child` past `at`, for measure and arrange alike, as a wrapping child offered
/// more reports a height for a width it won't get. Under zero where a negative margin gives the
/// difference back, as [`LayoutPass::measure`] takes it.
pub(super) fn room(tree: &Tree, child: NodeId, inner: Size, at: Vec2) -> Size {
    Size::new(inner.w - at.x, inner.h - at.y).max(tree.records.layout()[child.idx()].least_offer())
}

/// Measure the children of a per-axis-hug panel (ZStack / Canvas) and return the extent that
/// covers them. `offset` is where the panel places a child (zero for a ZStack, the declared
/// position for a Canvas). Each child is offered the [`room`] past its offset. A bounded axis
/// reports the child's own extent; a Hug axis folds the offset back in.
pub(super) fn measure(
    pass: &mut LayoutPass<'_>,
    node: NodeId,
    inner_avail: Size,
    mut offset: impl FnMut(&Tree, NodeId) -> Vec2,
) -> ContentMeasure {
    let tree = pass.tree();
    let hug = tree.records.layout()[node.idx()].size.hug_mask();
    // The child holds while the room past its position stays past its range, and under every offer
    // where it holds from the least it is offered.
    let room_from = |from: f32, least: f32, offset: f32, offer: f32| {
        if from > least {
            offer::held_at(offer::before(from, offset), offer)
        } else {
            0.0
        }
    };
    let mut max = ContentMeasure::ZERO;
    for c in tree.active_children(node) {
        let at = offset(tree, c);
        // A hug axis grows to cover where the child was put; a bounded one reports the child's
        // extent alone. The floor follows the extent.
        let child = pass.measure(c, room(tree, c, inner_avail, at));
        let least = tree.records.layout()[c.idx()].least_offer();
        let covered = |d: Size| Size::new(at.x + d.w, at.y + d.h).select(hug, d);
        max = ContentMeasure {
            size: max.size.max(covered(child.size)),
            floor: max.floor.max(covered(child.floor)),
            stable_from: max.stable_from.max(Size::new(
                room_from(child.stable_from.w, least.w, at.x, inner_avail.w),
                room_from(child.stable_from.h, least.h, at.y, inner_avail.h),
            )),
        };
    }
    max
}
