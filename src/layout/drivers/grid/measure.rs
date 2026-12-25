//! What a grid asks of its children, and the size that falls out.

use crate::primitives::layout::offer;

use crate::layout::drivers::grid::grid_axis::GridAxis;
use crate::layout::drivers::grid::{Grid, SpanRound};
use crate::layout::intrinsic::len_req::LenReq;
use crate::layout::measured::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::math::num::F32Px;
use std::num::NonZeroU16;

/// [`LayoutDriver::measure`](crate::layout::drivers::LayoutDriver::measure) for `grid`.
pub(super) fn run(grid: Grid, pass: &mut LayoutPass<'_>, inner_avail: Size) -> ContentMeasure {
    let tree = pass.tree();
    let node = grid.node;
    let cols = grid.axis(tree, Axis::X);
    let rows = grid.axis(tree, Axis::Y);
    pass.grid_tracks_mut().debug_assert_unmeasured(grid.def);

    if grid.is_empty(tree) {
        // Recurse with `Size::ZERO` so leaves still push `ShapedText` entries: the cascade asserts
        // one per text record even for a zero rect.
        for c in tree.children(node).map(|c| c.id) {
            pass.measure(c, Size::ZERO);
        }
        return ContentMeasure::ZERO;
    }
    for grid_axis in [cols, rows] {
        pass.grid_tracks_mut()
            .seed_ranges(grid_axis.id, grid_axis.tracks);
    }

    // Seed the per-track store from column intrinsics, without measuring children, so cells get a
    // committed width before they shape (else wrap text in Hug cols shapes at INF and never
    // wraps). Skipped when no column is content-floor-sensitive: Hug cols need `min` and `max`,
    // Fill cols only `min`, Fixed neither. Intrinsics are memoized per (node, axis, req).
    let any_content_floor_col = cols
        .tracks
        .iter()
        .any(|t| t.sizing().is_hug() || t.sizing().fill_weight().is_some());
    if any_content_floor_col {
        for c in tree.active_children(node) {
            let cell = grid.cell(tree, c);
            if cell.col_span() != NonZeroU16::MIN {
                continue;
            }
            let i = cell.col() as usize;
            let t = &cols.tracks[i];
            if t.sizing().is_hug() {
                let range = pass.intrinsic_range(c, Axis::X);
                let col_ranges = pass.grid_tracks_mut().ranges_mut(cols.id);
                cols.raise(i, range.min, col_ranges.min);
                cols.raise(i, range.max, col_ranges.max);
            } else if t.sizing().fill_weight().is_some() {
                let min = pass.intrinsic(c, Axis::X, LenReq::MinContent);
                let col_ranges = pass.grid_tracks_mut().ranges_mut(cols.id);
                cols.raise(i, min, col_ranges.min);
            }
        }
        // After every span-1 cell, so a spanning cell grows only what they leave short; spans that
        // cross a Fill column after those that cross none.
        for (c, span) in grid.spans(tree, cols) {
            let range = pass.intrinsic_range(c, Axis::X);
            let col_ranges = pass.grid_tracks_mut().ranges_mut(cols.id);
            cols.distribute_span(span, range.min, col_ranges.min);
            cols.distribute_span(span, range.max, col_ranges.max);
        }
        let col_ranges = pass.grid_tracks_mut().ranges_mut(cols.id);
        GridAxis::settle(col_ranges.min, col_ranges.max);
    }

    // Resolve column widths, giving every cell a committed `available.w`: the widths a Fill or Fixed
    // grid is arranged at, and the most a Hug grid can be. Under an unbounded offer a Fill column with
    // a `max` takes it, and only one with none leaves its cells unbounded.
    let grid_sizing_w = tree.records.layout()[node.idx()].size.w();
    {
        let tracks = pass.grid_tracks_mut();
        tracks.resolve_axis(cols, inner_avail.w);
        tracks.commit_fill(cols.id, cols.tracks);
        tracks.resolve_fixed(rows.id, rows.tracks);
    }

    // Phase 2: measure cells at resolved col widths. Rows are unresolved except Fixed, so cells
    // get INF on the row axis. Collapsed children are skipped: `resize_for` zeroed `desired` and
    // arrange anchors them via `zero_subtree`.
    for c in tree.active_children(node) {
        let cell = grid.cell(tree, c);

        let avail = {
            let tracks = &pass.grid_tracks_mut();
            // INFINITY if a spanned track has no size yet, a row that is not Fixed, or has that as
            // its size, a Fill column under an unbounded offer.
            let avail_w = tracks.known_span_size(cols.id, cell.track_span(Axis::X), cols.gap);
            let avail_h = tracks.known_span_size(rows.id, cell.track_span(Axis::Y), rows.gap);
            Size::new(avail_w, avail_h)
        };

        let d = pass.measure(c, avail);

        {
            let tracks = pass.grid_tracks_mut();
            for (axis, grid_axis) in [(Axis::X, cols), (Axis::Y, rows)] {
                let span = cell.track_span(axis);
                if span.len == 1 {
                    let extents = tracks.extents_mut(grid_axis.id);
                    grid_axis.raise(span.start as usize, axis.main(d.size), extents);
                }
            }
        }

        // A row's content range, read off the measure: min is the child's floor, max what it
        // wants. Both are measured, not Y intrinsics, as the column solve already committed the
        // width. The min is the floor, not `d.size.h`: a scrollable child's desired height is not
        // its minimum, and a cramped Hug row would collapse to `Track.min`. Multi-row spans wait
        // for the loop below.
        let row_span = cell.track_span(Axis::Y);
        if row_span.len == 1 {
            let row = row_span.start as usize;
            let row_ranges = pass.grid_tracks_mut().ranges_mut(rows.id);
            rows.raise(row, d.floor.h, row_ranges.min);
            rows.raise(row, d.size.h, row_ranges.max);
        }
    }

    // A multi-row cell grows the rows it crosses by what the span-1 rows leave short; spans that
    // cross a Fill row after those that cross none.
    for (c, span) in grid.spans(tree, rows) {
        let (size, floor) = (pass.desired(c).h, pass.floor(c).h);
        let row_ranges = pass.grid_tracks_mut().ranges_mut(rows.id);
        rows.distribute_span(span, floor, row_ranges.min);
        rows.distribute_span(span, size, row_ranges.max);
    }
    let row_ranges = pass.grid_tracks_mut().ranges_mut(rows.id);
    GridAxis::settle(row_ranges.min, row_ranges.max);

    // Resolve row heights. Fill rows are left uncommitted: the `resolved` marking is inert here
    // (its reader already ran); only the recorded `sizes` matter.
    pass.grid_tracks_mut().resolve_axis(rows, inner_avail.h);

    // What a Fill track holds: its single-track cells' extent, with the other tracks at their
    // resolved sizes, grown by the spans that cross a Fill track.
    for axis in [Axis::X, Axis::Y] {
        let grid_axis = match axis {
            Axis::X => cols,
            Axis::Y => rows,
        };
        if !grid_axis.has_fill() {
            continue;
        }
        pass.grid_tracks_mut()
            .hold_resolved_extents(grid_axis.id, grid_axis.tracks);
        for (c, span) in grid.spans_in(tree, grid_axis, SpanRound::Flexible) {
            let need = axis.main(pass.desired(c));
            let extents = pass.grid_tracks_mut().extents_mut(grid_axis.id);
            grid_axis.distribute_span(span, need, extents);
        }
        pass.grid_tracks_mut().settle_extents(grid_axis.id);
    }

    // Returned content size: non-Fill track sizes, what the Fill tracks hold
    // ([`GridAxis::fill_extent`]), and gaps. A Fill grid offered a finite width shapes its cells
    // at the Fill widths it commits, and a parent that hugs it must hold them. Fill still claims
    // the leftover at arrange. `AxisSlot::resolve` floors this at the Grid intrinsic, which sums
    // each track at its least: a Fixed track's `min`, another's content floor.
    let tracks = &pass.grid_tracks_mut();
    let col_gaps = cols.gap.gaps_between(cols.tracks.len());
    let row_gaps = rows.gap.gaps_between(rows.tracks.len());
    let grid_sizing_h = tree.records.layout()[node.idx()].size.h();
    let fill_w = cols.fill_share(grid_sizing_w, inner_avail.w, tracks);
    let fill_h = rows.fill_share(grid_sizing_h, inner_avail.h, tracks);
    let total_w = cols.sum_non_fill(tracks.sizes(cols.id)) + fill_w.extent + col_gaps;
    let total_h = rows.sum_non_fill(tracks.sizes(rows.id)) + fill_h.extent + row_gaps;
    // Clamped, as a span that crosses Fill tracks, and the rounding of a fraction times its
    // weights, can put the floors above the extent the shared fraction gives.
    let floor_w =
        (cols.floor(tracks.content_min(cols.id), tracks.sizes(cols.id)) + col_gaps).min(total_w);
    let floor_h =
        (rows.floor(tracks.content_min(rows.id), tracks.sizes(rows.id)) + row_gaps).min(total_h);
    // Cells are offered their column widths and, down, Fixed rows or nothing, so the grid holds
    // while its tracks do ([`FillShare::stable_from`]). A Fill column's cells are offered its size,
    // which every finite offer moves, and an unbounded one offers them no width.
    let stable_from = Size::new(
        if cols.has_fill() {
            offer::AT_OFFER_ONLY
        } else {
            fill_w.stable_from
        },
        fill_h.stable_from,
    );
    ContentMeasure {
        size: Size::new(total_w, total_h),
        floor: Size::new(floor_w, floor_h),
        stable_from,
    }
}
