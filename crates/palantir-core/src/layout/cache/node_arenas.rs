//! The per-node columns one measure snapshot holds.

use crate::common::bit_set::BitSet;
use crate::layout::kept_pool::KeptPool;
use crate::layout::measure_cols::MeasureCols;
use crate::layout::nowhere::Nowhere;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use glam::Vec2;

/// Every captured tree's per-node columns, appended in pre-order and layer
/// order; an [`SubtreeDesc`](crate::layout::cache::measure_snapshot::SubtreeDesc)
/// names its subtree's rows by span.
#[derive(Debug, Default)]
pub struct NodeArenas {
    pub measure: MeasureCols,
    /// Arranged rect per node; `LayoutPass::arrange` replays it instead of
    /// running its layouts when a subtree's slot is unchanged or translated.
    pub(super) rect: Vec<Rect>,
    /// Slot origin in the parent's inner box; a translated replay rebuilds `rect` from it.
    pub(super) local: Vec<Vec2>,
    /// By row, not by node: nothing in one was arranged.
    pub(super) nowhere: Nowhere,
    pub scroll_content: Vec<Size>,
    /// What the panels keep from their measure for their arrange.
    pub(super) kept: KeptPool,
    /// The containers whose texts were shaped at the width in [`Self::rect`]. One under a hidden
    /// ancestor has a rect and shaped none.
    pub(super) shaped_containers: BitSet,
}

impl NodeArenas {
    /// Destructured so a new column cannot be forgotten: `node_base` comes
    /// from `measure.len()`, and a longer leftover arena would offset every
    /// later slice of that column.
    pub(super) fn clear(&mut self) {
        let Self {
            measure,
            rect,
            local,
            nowhere,
            scroll_content,
            kept,
            shaped_containers,
        } = self;
        measure.clear();
        rect.clear();
        local.clear();
        nowhere.clear();
        scroll_content.clear();
        kept.clear();
        shaped_containers.clear();
    }
}
