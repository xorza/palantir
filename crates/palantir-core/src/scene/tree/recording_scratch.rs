//! Per-plane recording-only state, kept off [`Tree`](crate::scene::tree::Tree) so downstream
//! passes holding `&Tree` cannot reach it. Cleared by `Forest::pre_record`.

use crate::common::non_max::NonMaxU32;
use crate::primitives::layout::placement::Placement;
use crate::scene::layer::Layer;
use crate::scene::node::inherited::Inherited;
use crate::scene::tree::node_id::NodeId;

/// One entry on the recording ancestor stack: the open node's `NodeId` plus what it inherits.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OpenFrame {
    pub(crate) node: NodeId,
    pub(crate) inherited: Inherited,
    /// Paint-arena rows this node's span holds so far: the chrome row (seeded to 1 at open) plus
    /// one per direct shape or child, mirroring `cascade::compute_paint_rect`, so an animated
    /// shape records its row at add time.
    pub(crate) paint_rows: u32,
    /// What the children it opens now are recorded with, a row of
    /// [`ChildData`](crate::panels::child_data::ChildData).
    pub(crate) child_data: Option<NonMaxU32>,
}

/// What the active `Forest::push_layer` scope gives each root it opens; roots read it without
/// consuming it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingRoot {
    /// Where its roots sit on the surface.
    pub(crate) placement: Placement,
    /// The layer the scope asked for, which its roots keep, though one nested in a higher layer
    /// records there.
    pub(crate) layer: Layer,
    /// What the scope it was raised from hands down. A side plane is a tree of its own, so a popup
    /// raised in a disabled or hidden panel would otherwise be live.
    pub(crate) inherited: Inherited,
}

/// The ancestor stack, drained at every top-level `close_node`, and the pending overlay root, which
/// `Forest::pop_layer` clears.
#[derive(Debug, Default)]
pub(crate) struct RecordingScratch {
    /// Ancestor stack for the open scope; empty outside the `pre_record` to root `close_node`
    /// window.
    pub(crate) open_frames: Vec<OpenFrame>,

    /// The active `Forest::push_layer` scope's roots; `None` outside every scope, where a root is
    /// main content filling the surface.
    pub(crate) pending: Option<PendingRoot>,
}

impl RecordingScratch {
    pub(crate) fn clear(&mut self) {
        self.open_frames.clear();
        self.pending = None;
    }

    /// What the next node inherits; the cascade's answer is one frame stale, so without this a
    /// child of a disabled panel paints alive on its first frame.
    #[inline]
    pub(crate) fn inherited(&self) -> Inherited {
        self.open_frames.last().map_or_else(
            || {
                self.pending
                    .map_or(Inherited::ROOT, |pending| pending.inherited)
            },
            |frame| frame.inherited,
        )
    }
}
