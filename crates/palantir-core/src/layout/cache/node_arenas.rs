//! The per-node columns one measure snapshot holds.

use crate::common::span::Span;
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
    /// re-running drivers when a subtree's slot is unchanged or translated.
    pub(super) rect: Vec<Rect>,
    /// Slot origin in the parent's inner box; a translated replay rebuilds `rect` from it.
    pub(super) local: Vec<Vec2>,
    /// By row, not by node: nothing in one was arranged.
    pub(super) nowhere: Nowhere,
    pub scroll_content: Vec<Size>,
    pub text_spans: Vec<Span>,
    /// What each node keeps in the snapshot's kept words.
    pub(super) kept: Vec<Span>,
    /// Each container's paint-only runs in the snapshot's text shapes, shaped after arrange at
    /// its arranged width; `None` where the runs were not shaped, as under a hidden ancestor.
    /// Apart from `text_spans`, which a hit restores whole: these replay one container at a
    /// time, by width.
    pub(super) container_spans: Vec<Option<Span>>,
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
            text_spans,
            kept,
            container_spans,
        } = self;
        measure.clear();
        rect.clear();
        local.clear();
        nowhere.clear();
        scroll_content.clear();
        text_spans.clear();
        kept.clear();
        container_spans.clear();
    }
}
