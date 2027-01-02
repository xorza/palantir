//! [`GridLayout`]: the children in the cells of rows and columns.

pub(crate) mod grid_axis;
mod grid_cells;

use crate::domain;
use crate::layouts::axis_share::AxisShare;
use crate::layouts::grid_layout::grid_axis::{GridAxis, TrackRanges, TrackRangesMut};
use crate::layouts::grid_layout::grid_cells::{GridCells, SpanRound, TrackCounts};
use crate::layouts::track::Track;
use bytemuck::NoUninit;
use glam::Vec2;
use palantir_core::widget::{
    Layout, LayoutWith, LenReq, MeasureCtx, Measured, MeasuredChildren, OwnSize, PlaceCtx,
};
use palantir_core::{Align, Axis, HAlign, Rect, Size, Span, VAlign};
use std::num::NonZeroU16;

/// Each child in its cell of the [tracks](Self::tracks), to which it stretches unless it, or
/// [`Self::child_align`], aligns it: the [`GridCell`](crate::GridCell) its panel [records it
/// with](palantir_core::Recording::with_child_data), the first one for a child with none. A cell past the tracks is held to them, as their lists change at run time: the row and
/// column to the last track, each span to the tracks left.
///
/// **Width in, height out**, as WPF's grid: the columns share the width by what their cells need,
/// each cell measures at the columns it crosses, and the rows take what the cells came to. A cell
/// is offered its rows only where each is Fixed.
///
/// It keeps the content range of each track, not its size, which holds for one size of the grid.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, NoUninit)]
#[must_use = "a layout does nothing until a widget records by it"]
pub struct GridLayout {
    /// Between the columns.
    gap: f32,
    /// Between the rows.
    line_gap: f32,
    child_align: Align,
    _pad: [u8; 3],
}

/// A [`GridLayout`] with how many of the [`Track`]s in its list are rows, which lead it. A type of
/// its own, so that none is a layout before it has its tracks.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct TrackedGrid {
    grid: GridLayout,
    rows: u32,
}

#[derive(Debug, Default)]
struct GridWork {
    cells: GridCells,
    cols: AxisWork,
    rows: AxisWork,
    /// What each child measured to, where a cell of the grid spans tracks.
    measured: Vec<Measured>,
    share: AxisShare,
}

/// One axis's tracks, each by its index.
#[derive(Debug, Default)]
struct AxisWork {
    sizes: Vec<f32>,
    /// What each must hold: a Fill track what its cells came to, any other its size.
    extents: Vec<f32>,
    offsets: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
struct GridAxes<'t> {
    cols: GridAxis<'t>,
    rows: GridAxis<'t>,
}

impl GridAxes<'_> {
    /// `None` for a grid with no track on an axis, which has no cell.
    fn counts(self) -> Option<TrackCounts> {
        // A cell addresses at most `u16::MAX` tracks, so a longer list holds it at that.
        let count = |axis: GridAxis<'_>| {
            NonZeroU16::new(u16::try_from(axis.tracks.len()).unwrap_or(u16::MAX))
        };
        Some(TrackCounts {
            rows: count(self.rows)?,
            cols: count(self.cols)?,
        })
    }
}

/// The two halves of what a grid keeps, for each axis its tracks' least and then their most.
fn ranges_mut(kept: &mut [f32], cols: usize) -> [TrackRangesMut<'_>; 2] {
    let (cols, rows) = kept.split_at_mut(2 * cols);
    [cols, rows].map(|axis| {
        let (least, most) = axis.split_at_mut(axis.len() / 2);
        TrackRangesMut { least, most }
    })
}

/// What [`ranges_mut`] filled.
fn ranges(kept: &[f32], cols: usize) -> [TrackRanges<'_>; 2] {
    let (cols, rows) = kept.split_at(2 * cols);
    [cols, rows].map(|axis| {
        let (least, most) = axis.split_at(axis.len() / 2);
        TrackRanges { least, most }
    })
}

impl GridLayout {
    /// With no gaps.
    pub const fn new() -> Self {
        Self {
            gap: 0.0,
            line_gap: 0.0,
            child_align: Align::new(HAlign::Auto, VAlign::Auto),
            _pad: [0; 3],
        }
    }

    /// Space between the columns.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn gap(self, gap: f32) -> Self {
        Self {
            gap: domain::length(gap),
            ..self
        }
    }

    /// Space between the rows.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn line_gap(self, gap: f32) -> Self {
        Self {
            line_gap: domain::length(gap),
            ..self
        }
    }

    /// Where a child stands in its cell on an axis its own
    /// [`align`](palantir_core::Configure::align) leaves `Auto`, which it else stretches over: an
    /// [`Align`] for both, or an [`HAlign`] or a
    /// [`VAlign`] for one.
    pub fn child_align(self, align: impl Into<Align>) -> Self {
        Self {
            child_align: align.into(),
            ..self
        }
    }

    /// The grid of `rows` and `cols`, which a widget records by.
    pub fn tracks<'t>(
        self,
        rows: &'t [Track],
        cols: &'t [Track],
    ) -> LayoutWith<impl Layout<List = [Track]> + use<>, impl Iterator<Item = Track> + use<'t>>
    {
        let layout = TrackedGrid {
            grid: self,
            rows: u32::try_from(rows.len()).expect("the rows of a grid end within u32"),
        };
        layout.with_list(rows.iter().chain(cols).copied())
    }
}

impl TrackedGrid {
    const fn axes(self, tracks: &[Track]) -> GridAxes<'_> {
        let (rows, cols) = tracks.split_at(self.rows as usize);
        GridAxes {
            cols: GridAxis {
                tracks: cols,
                gap: self.grid.gap,
            },
            rows: GridAxis {
                tracks: rows,
                gap: self.grid.line_gap,
            },
        }
    }

    /// What the Fill tracks of `grid_axis` add to the grid: what holds each one's cells at a shared
    /// fraction ([`GridAxis::fill_extent`]), as CSS Grid §12.7.1 sizes a flexible track in
    /// indefinite space and WPF's Grid sums a star track's `MinSize`. Where the grid does not hug a
    /// finite offer, at most what the tracks come to in it: a track at its `min` would raise the
    /// shared fraction past the offer.
    fn fill_share(
        own: OwnSize<'_>,
        axis: Axis,
        grid_axis: GridAxis<'_>,
        ranges: TrackRanges<'_>,
        work: &mut AxisWork,
        share: &mut AxisShare,
        children: &mut MeasuredChildren<'_>,
    ) -> f32 {
        let held = grid_axis.fill_extent(&work.extents);
        if axis.main_sizing(own.size()).is_hug() {
            return held;
        }
        let rest = grid_axis.sum_non_fill(&work.sizes) + grid_axis.gaps();
        if held <= grid_axis.fill_cap() && children.fits(axis, rest + held) {
            return held;
        }
        let offer = children.offer(axis);
        if offer.is_infinite() {
            return held;
        }
        grid_axis.solve(ranges, offer, &mut work.sizes, share);
        held.min(grid_axis.sum_fill(&work.sizes))
    }
}

/// The line the tracks of `grid_axis` are shared in: no bound where none gives way.
fn line(
    axis: Axis,
    grid_axis: GridAxis<'_>,
    ranges: TrackRanges<'_>,
    children: &mut MeasuredChildren<'_>,
) -> f32 {
    if !grid_axis.gives_way() || children.fits(axis, grid_axis.wants(ranges)) {
        f32::INFINITY
    } else {
        children.offer(axis)
    }
}

impl Layout for TrackedGrid {
    type List = [Track];
    type Kept = Vec<f32>;
    type Work = GridWork;

    #[inline]
    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            own,
            list,
            kept,
            work,
            children,
        } = ctx;
        let axes = self.axes(list);
        let Some(counts) = axes.counts() else {
            return Measured::ZERO;
        };
        let GridAxes { cols, rows } = axes;
        let GridWork {
            cells,
            cols: col_work,
            rows: row_work,
            measured,
            share,
        } = work;
        kept.resize(2 * list.len(), 0.0);
        let [mut col_ranges, mut row_ranges] = ranges_mut(kept, cols.tracks.len());
        cols.seed(&mut col_ranges);
        rows.seed(&mut row_ranges);

        // Asked for ahead of the measure, so that a cell has its width before its text breaks.
        let reads_content = cols.reads_content();
        cells.clear();
        for idx in 0..children.count() {
            let cell = cells.push(counts.hold(children.data(idx).unwrap_or_default()));
            if !reads_content || cell.col_span() != NonZeroU16::MIN {
                continue;
            }
            let col = cell.col() as usize;
            let sizing = cols.tracks[col].sizing();
            if sizing.is_hug() {
                // The most first, as the walk for it finds the least too.
                let most = children.max_content(idx, Axis::X);
                cols.raise(col, most, col_ranges.most);
            }
            if sizing.fixed_value().is_none() {
                let least = children.min_content(idx, Axis::X);
                cols.raise(col, least, col_ranges.least);
            }
        }
        if reads_content {
            // After every cell in one column, so that a span grows only what they leave short.
            for (idx, span) in cells.spans(Axis::X, cols) {
                let most = children.max_content(idx, Axis::X);
                let least = children.min_content(idx, Axis::X);
                cols.distribute_span(span, least, col_ranges.least, &mut share.fills);
                cols.distribute_span(span, most, col_ranges.most, &mut share.fills);
            }
            GridAxis::settle(col_ranges.least, col_ranges.most);
        }
        let col_ranges = col_ranges.read();
        // A cell in a Fill column measures at its share of the offer.
        let width = if cols.has_fill() {
            children.offer(Axis::X)
        } else {
            line(Axis::X, cols, col_ranges, children)
        };
        cols.solve(col_ranges, width, &mut col_work.sizes, share);

        rows.known_sizes(&mut row_work.sizes);
        for (grid_axis, work) in [(cols, &mut *col_work), (rows, &mut *row_work)] {
            work.extents.clear();
            work.extents.resize(grid_axis.tracks.len(), 0.0);
        }
        measured.clear();
        let has_spans = cells.has_spans(Axis::X) || cells.has_spans(Axis::Y);
        for (idx, cell) in cells.iter() {
            let (across, down) = (cell.track_span(Axis::X), cell.track_span(Axis::Y));
            let child = children.measure(
                idx,
                cols.span_size(across, &col_work.sizes),
                rows.span_size(down, &row_work.sizes),
            );
            if has_spans {
                measured.push(child);
            }
            if across.len == 1 {
                cols.raise(across.start as usize, child.size.w, &mut col_work.extents);
            }
            if down.len == 1 {
                let row = down.start as usize;
                rows.raise(row, child.size.h, &mut row_work.extents);
                // The floor, not the height: a scroll wants more than it needs.
                rows.raise(row, child.floor.h, row_ranges.least);
                rows.raise(row, child.size.h, row_ranges.most);
            }
        }
        for (idx, span) in cells.spans(Axis::Y, rows) {
            let Measured { size, floor } = measured[idx];
            rows.distribute_span(span, floor.h, row_ranges.least, &mut share.fills);
            rows.distribute_span(span, size.h, row_ranges.most, &mut share.fills);
        }
        GridAxis::settle(row_ranges.least, row_ranges.most);
        let row_ranges = row_ranges.read();
        let height = line(Axis::Y, rows, row_ranges, children);
        rows.solve(row_ranges, height, &mut row_work.sizes, share);

        let mut extents = [0.0; 2];
        let mut floors = [0.0; 2];
        let along = [
            (Axis::X, cols, col_ranges, col_work),
            (Axis::Y, rows, row_ranges, row_work),
        ];
        for (at, (axis, grid_axis, ranges, work)) in along.into_iter().enumerate() {
            let mut extent = grid_axis.sum_non_fill(&work.sizes);
            if grid_axis.has_fill() {
                grid_axis.hold(&work.sizes, &mut work.extents);
                for (idx, span) in cells.spans_in(axis, grid_axis, SpanRound::Flexible) {
                    let need = axis.main(measured[idx].size);
                    let extents = &mut work.extents;
                    grid_axis.distribute_span(span, need, extents, &mut share.fills);
                }
                // No less than their least, by which `place` shares: a grid that held less would
                // take the rest from the Hug tracks its cells were measured at.
                GridAxis::settle(ranges.least, &mut work.extents);
                extent += Self::fill_share(own, axis, grid_axis, ranges, work, share, children);
            }
            extent += grid_axis.gaps();
            // Held to the size, as a span over Fill tracks, and the rounding of a fraction times
            // its weights, can put the floors above what the shared fraction gives.
            let least = grid_axis.floor(ranges.least, &work.sizes) + grid_axis.gaps();
            extents[at] = extent;
            floors[at] = least.min(extent);
        }
        Measured {
            size: Size::new(extents[0], extents[1]),
            floor: Size::new(floors[0], floors[1]),
        }
    }

    /// Each track's content along `axis`, summed: at its least, or at its most with the Fill tracks
    /// at one fraction.
    #[inline]
    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        let MeasureCtx {
            list,
            kept,
            work,
            children,
            ..
        } = ctx;
        let axes = self.axes(list);
        let Some(counts) = axes.counts() else {
            return Some(0.0);
        };
        let grid_axis = match axis {
            Axis::X => axes.cols,
            Axis::Y => axes.rows,
        };
        let GridWork { cells, share, .. } = work;
        let asks_most = req == LenReq::MaxContent;
        kept.resize(2 * grid_axis.tracks.len(), 0.0);
        let (least, most) = kept.split_at_mut(grid_axis.tracks.len());
        let mut ranges = TrackRangesMut { least, most };
        grid_axis.seed(&mut ranges);
        let TrackRangesMut { least, most } = ranges;
        let reads = |track: usize| grid_axis.tracks[track].sizing().fixed_value().is_none();
        let mut has_spans = false;
        for idx in 0..children.count() {
            let cell = counts.hold(children.data(idx).unwrap_or_default());
            let Span { start, len: 1 } = cell.track_span(axis) else {
                has_spans = true;
                continue;
            };
            let track = start as usize;
            if !reads(track) {
                continue;
            }
            if asks_most {
                grid_axis.raise(track, children.max_content(idx, axis), most);
            } else {
                grid_axis.raise(track, children.min_content(idx, axis), least);
            }
        }
        if has_spans {
            cells.clear();
            for idx in 0..children.count() {
                let cell = cells.push(counts.hold(children.data(idx).unwrap_or_default()));
                let Span { start, len } = cell.track_span(axis);
                // A span can grow a track's least past its most, which then follows it.
                if asks_most && len == 1 && reads(start as usize) {
                    grid_axis.raise(start as usize, children.min_content(idx, axis), least);
                }
            }
            for (idx, span) in cells.spans(axis, grid_axis) {
                let fills = &mut share.fills;
                if asks_most {
                    grid_axis.distribute_span(span, children.max_content(idx, axis), most, fills);
                }
                grid_axis.distribute_span(span, children.min_content(idx, axis), least, fills);
            }
        }
        let content = if asks_most {
            GridAxis::settle(least, most);
            grid_axis.sum_non_fill(most) + grid_axis.fill_extent(most)
        } else {
            least.iter().sum()
        };
        Some(content + grid_axis.gaps())
    }

    #[inline]
    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            list,
            kept,
            work,
            children,
            ..
        } = ctx;
        let axes = self.axes(list);
        let Some(counts) = axes.counts() else {
            return;
        };
        let child_align = self.grid.child_align.or(Align::STRETCH);
        let GridAxes { cols, rows } = axes;
        let GridWork {
            cols: col_work,
            rows: row_work,
            share,
            ..
        } = work;
        let [col_ranges, row_ranges] = ranges(kept, cols.tracks.len());
        let Size { w, h } = size;
        cols.solve(col_ranges, w, &mut col_work.sizes, share);
        rows.solve(row_ranges, h, &mut row_work.sizes, share);
        cols.offsets(&col_work.sizes, &mut col_work.offsets);
        rows.offsets(&row_work.sizes, &mut row_work.offsets);
        for idx in 0..children.count() {
            let cell = counts.hold(children.data(idx).unwrap_or_default());
            let slot = Rect {
                min: Vec2::new(
                    col_work.offsets[cell.col() as usize],
                    row_work.offsets[cell.row() as usize],
                ),
                size: Size::new(
                    cols.span_size(cell.track_span(Axis::X), &col_work.sizes),
                    rows.span_size(cell.track_span(Axis::Y), &row_work.sizes),
                ),
            };
            children.place(idx, children.fit(idx, slot, child_align));
        }
    }
}

#[cfg(test)]
mod tests;
