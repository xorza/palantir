//! [`PassChildren`]: the children of a placed widget as the measure pass measures them.

use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::pass::LayoutPass;
use crate::panels::measured_children::MeasureChild;
use crate::panels::work_pool::WorkPool;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::offer;
use crate::primitives::layout::room::Room;
use crate::scene::tree::node_id::NodeId;

/// Notes of the room `offer` what the layout reads, for the measure cache.
#[derive(Debug)]
pub(super) struct PassChildren<'p, 'a> {
    pub(super) pass: &'p mut LayoutPass<'a>,
    /// The widget itself.
    pub(super) parent: NodeId,
    pub(super) offer: Size,
    /// Per axis the least offer from which the answers so far hold; see [`offer`].
    pub(super) stable_from: Size,
}

impl PassChildren<'_, '_> {
    const fn hold_from(&mut self, axis: Axis, from: f32) {
        self.stable_from = self.stable_from.max(axis.compose_size(from, 0.0));
    }
}

impl MeasureChild for PassChildren<'_, '_> {
    fn min_content(&mut self, node_idx: u32, axis: Axis) -> f32 {
        self.pass
            .intrinsics()
            .single(NodeId(node_idx), axis, LenReq::MinContent)
    }

    fn max_content(&mut self, node_idx: u32, axis: Axis) -> f32 {
        // Both, as a layout that shares its room asks for the least next.
        self.pass
            .intrinsics()
            .query(NodeId(node_idx), IntrinsicQuery::range(axis))
            .get(axis, LenReq::MaxContent)
    }

    fn fits(&mut self, axis: Axis, need: f32) -> bool {
        let fits = need <= axis.main(self.offer);
        self.hold_from(axis, if fits { need } else { offer::AT_OFFER_ONLY });
        fits
    }

    fn offer(&mut self, axis: Axis) -> f32 {
        self.hold_from(axis, offer::AT_OFFER_ONLY);
        axis.main(self.offer)
    }

    fn measure(&mut self, node_idx: u32, w: Room, h: Room) -> Measured {
        let node = NodeId(node_idx);
        let least = self.pass.tree().cur.nodes.layout()[node.idx()].least_offer();
        let offer = self.offer;
        let room = Size::new(w.within(offer.w, least.w), h.within(offer.h, least.h));
        let answer = self.pass.measure(node, room);
        let from = answer.stable_from;
        self.stable_from = self.stable_from.max(Size::new(
            w.holds_from(from.w, offer.w, least.w),
            h.holds_from(from.h, offer.h, least.h),
        ));
        answer.measured()
    }

    fn keep(&mut self, words: &[u32]) {
        let kept = &mut self.pass.scratch_mut().kept;
        kept.push(self.parent, words.iter().copied());
    }

    fn works(&mut self) -> &mut WorkPool {
        &mut self.pass.scratch_mut().placing.works
    }
}
