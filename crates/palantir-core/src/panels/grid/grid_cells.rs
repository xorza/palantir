//! [`GridCells`]: the cell of each child of a grid, for a run that reads them more than once.

use crate::common::span::Span;
use crate::panels::grid::grid_axis::GridAxis;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::grid_cell::GridCell;
use std::num::NonZeroU16;

/// How many tracks a grid has that places cells: one on each axis at least.
#[derive(Clone, Copy, Debug)]
pub(super) struct TrackCounts {
    pub(super) rows: NonZeroU16,
    pub(super) cols: NonZeroU16,
}

impl TrackCounts {
    /// `cell` held inside the tracks.
    #[inline]
    pub(super) fn hold(self, cell: GridCell) -> GridCell {
        cell.clamped_to(self.rows, self.cols)
    }
}

/// The two rounds CSS Grid §12.5 grows spanning cells in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpanRound {
    /// Step 3: the spans that cross no Fill track.
    Rigid,
    /// Step 4: the spans that cross a Fill track.
    Flexible,
}

/// Each child's cell held inside the tracks, by its index.
#[derive(Debug, Default)]
pub(super) struct GridCells {
    cells: Vec<GridCell>,
    /// Whether a cell spans two columns or more, so a grid of none looks for none.
    spans_cols: bool,
    /// Whether a cell spans two rows or more.
    spans_rows: bool,
}

impl GridCells {
    pub(super) fn clear(&mut self) {
        self.cells.clear();
        self.spans_cols = false;
        self.spans_rows = false;
    }

    /// Takes the `cell` of the next child, held inside the tracks, and answers it.
    #[inline]
    pub(super) fn push(&mut self, cell: GridCell) -> GridCell {
        self.spans_cols |= cell.col_span() != NonZeroU16::MIN;
        self.spans_rows |= cell.row_span() != NonZeroU16::MIN;
        self.cells.push(cell);
        cell
    }

    /// Each child with its cell.
    pub(super) fn iter(&self) -> impl Iterator<Item = (usize, GridCell)> {
        self.cells.iter().copied().enumerate()
    }

    pub(super) const fn has_spans(&self, axis: Axis) -> bool {
        match axis {
            Axis::X => self.spans_cols,
            Axis::Y => self.spans_rows,
        }
    }

    /// Each child that spans two tracks or more along `axis`, whose tracks `grid_axis` holds, in
    /// the order CSS Grid §12.5 grows them: [`SpanRound::Rigid`], then [`SpanRound::Flexible`].
    pub(super) fn spans(
        &self,
        axis: Axis,
        grid_axis: GridAxis<'_>,
    ) -> impl Iterator<Item = (usize, Span)> {
        [SpanRound::Rigid, SpanRound::Flexible]
            .into_iter()
            .flat_map(move |round| self.spans_in(axis, grid_axis, round))
    }

    /// The children of `round` alone, in child order.
    pub(super) fn spans_in(
        &self,
        axis: Axis,
        grid_axis: GridAxis<'_>,
        round: SpanRound,
    ) -> impl Iterator<Item = (usize, Span)> {
        let flexible = round == SpanRound::Flexible;
        let cells: &[GridCell] = if self.has_spans(axis) {
            &self.cells
        } else {
            &[]
        };
        cells.iter().enumerate().filter_map(move |(idx, cell)| {
            let span = cell.track_span(axis);
            (span.len >= 2 && grid_axis.crosses_fill(span) == flexible).then_some((idx, span))
        })
    }
}
