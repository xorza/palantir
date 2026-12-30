//! [`IntrinsicChildren`]: the children of a placed widget as a query for its content size measures
//! them.

use crate::layout::drivers::placing::placing_scratch::ChildRun;
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::panels::measured_children::{ChildSettings, MeasureChild};
use crate::panels::work_pool::WorkPool;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use crate::scene::tree::node_id::NodeId;

/// Each child measures to its own content size, whatever room it is given: `req` on both axes.
#[derive(Debug)]
pub(super) struct IntrinsicChildren<'p, 'a> {
    pub(super) pass: &'p mut IntrinsicPass<'a>,
    pub(super) run: ChildRun,
    /// What the widget itself is asked for: `req`, and the others that have a run of their own.
    pub(super) query: IntrinsicQuery,
    pub(super) req: LenReq,
    pub(super) offer: Size,
}

impl IntrinsicChildren<'_, '_> {
    fn node(&self, idx: usize) -> NodeId {
        self.pass.placing().child(self.run, idx)
    }

    /// Asked along with the other sizes the widget is asked for, so that one walk down the tree
    /// finds them for each of its runs.
    fn content(&mut self, node: NodeId, axis: Axis, req: LenReq) -> f32 {
        let asked = self.query;
        let query = if asked.includes(axis, req) {
            asked
        } else if asked.across().includes(axis, req) {
            asked.across()
        } else {
            IntrinsicQuery::single(axis, req)
        };
        self.pass.query(node, query).get(axis, req)
    }
}

impl MeasureChild for IntrinsicChildren<'_, '_> {
    fn settings(&self, idx: usize) -> ChildSettings<'_> {
        self.pass.tree().child_settings(self.node(idx))
    }

    fn fits(&mut self, axis: Axis, need: f32) -> bool {
        need <= axis.main(self.offer)
    }

    fn offer(&mut self, axis: Axis) -> f32 {
        axis.main(self.offer)
    }

    fn min_content(&mut self, idx: usize, axis: Axis) -> f32 {
        self.content(self.node(idx), axis, LenReq::MinContent)
    }

    fn max_content(&mut self, idx: usize, axis: Axis) -> f32 {
        self.content(self.node(idx), axis, LenReq::MaxContent)
    }

    fn measure(&mut self, idx: usize, _: Room, _: Room) -> Option<Measured> {
        let node = self.pass.placing_mut().take(self.run, idx)?;
        let size = Size::new(
            self.content(node, Axis::X, self.req),
            self.content(node, Axis::Y, self.req),
        );
        Some(Measured::from(size))
    }

    fn works(&mut self) -> &mut WorkPool {
        &mut self.pass.placing_mut().works
    }
}
