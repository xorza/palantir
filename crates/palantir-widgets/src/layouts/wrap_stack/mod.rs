//! [`WrapStack`]: the children in lines, broken where the room ends.

use crate::axis;
use crate::axis::AxisExtent;
use crate::domain;
use crate::layouts::justify::Justify;
use crate::layouts::justify_offsets::{JustifyOffsets, JustifyRow};
use crate::layouts::{content, gaps};
use bytemuck::NoUninit;
use palantir_core::widget::{Layout, LenReq, MeasureCtx, Measured, OwnSize, PlaceCtx, Room};
use palantir_core::{Align, Axis, HAlign, VAlign};
use std::ops::Range;

/// The children in lines along one axis, a new one where the next child would not fit, each line as
/// thick as its thickest child.
///
/// A child that fills along the lines takes what it measured to, as one that hugs: nothing says how
/// the rest of a line is shared. One that fills across them takes the thickness of its line.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
#[must_use = "a layout does nothing until a widget records by it"]
pub struct WrapStack {
    gap: f32,
    line_gap: f32,
    axis: Axis,
    justify: Justify,
    child_align: Align,
    _pad: u8,
}

impl WrapStack {
    /// Rows, filled left to right, one below another.
    pub const fn row() -> Self {
        Self::along(Axis::X)
    }

    /// Columns, filled top to bottom, one beside another.
    pub const fn col() -> Self {
        Self::along(Axis::Y)
    }

    /// Lines filled along `axis`, for a direction picked at run time.
    pub const fn along(axis: Axis) -> Self {
        Self {
            gap: 0.0,
            line_gap: 0.0,
            axis,
            justify: Justify::Start,
            child_align: Align::new(HAlign::Auto, VAlign::Auto),
            _pad: 0,
        }
    }

    /// Space between siblings in a line.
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

    /// Space between the lines.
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

    /// Where the room goes that the children of a line leave.
    pub const fn justify(self, justify: Justify) -> Self {
        Self { justify, ..self }
    }

    /// Where a child stands in its line on an axis its own [`align`](palantir_core::Configure::align) leaves
    /// `Auto`: an [`Align`] for both, or an [`HAlign`] or a
    /// [`VAlign`] for one.
    pub fn child_align(self, align: impl Into<Align>) -> Self {
        Self {
            child_align: align.into(),
            ..self
        }
    }

    /// How long the box may grow to hold a child longer than its room: under every length for one
    /// of a fixed size, which grows to nothing.
    fn grows_to(self, own: OwnSize<'_>) -> f32 {
        if self.axis.main_sizing(own.size()).fixed_value().is_some() {
            f32::NEG_INFINITY
        } else {
            self.axis.main(own.max())
        }
    }

    /// The lines of `children` in a box of `room` along them. They break against the longest child
    /// where that is more, as the box grows to it, so that `measure`, which has the offer, and
    /// `place`, which has the box that came of it, break alike.
    fn lines<'c>(self, own: OwnSize<'_>, children: &'c [Measured], room: f32) -> Lines<'c> {
        let axis = self.axis;
        let longest = children
            .iter()
            .map(|child| axis.main(child.size))
            .fold(0.0, f32::max);
        Lines {
            children,
            axis,
            gap: self.gap,
            room: room.max(longest.min(self.grows_to(own))),
            next: 0,
        }
    }
}

impl Layout for WrapStack {
    type List = ();
    type Kept = ();
    /// What each child measured to.
    type Work = Vec<Measured>;

    /// Gives way to nothing: in a smaller box the lines would break elsewhere.
    #[inline]
    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            own,
            work,
            children,
            ..
        } = ctx;
        let axis = self.axis;
        work.clear();
        // Each in all the room, as WPF's `WrapPanel` measures them: a child takes a line of its own
        // at most, so a text wider than that wraps or cuts there.
        for idx in 0..children.count() {
            work.push(children.measure(idx, Room::ALL, Room::ALL));
        }
        // One line stays one in any room it fits in, so it is tried ahead of reading the room.
        let whole = self.lines(own, work, f32::INFINITY).next();
        let length = whole.map_or(0.0, |line| line.peak);
        let room = if children.fits(axis, length) {
            f32::INFINITY
        } else {
            children.offer(axis)
        };
        let (mut main, mut cross, mut count) = (0.0_f32, 0.0_f32, 0);
        for line in self.lines(own, work, room) {
            main = main.max(line.peak);
            cross += line.cross;
            count += 1;
        }
        let gaps = gaps::between(self.line_gap, count);
        axis.compose_size(main, cross + gaps).into()
    }

    /// Across the lines, what the one line takes that there is with no bound on its length. Along
    /// them it is left to the measure: a margin under zero can leave the lines shorter than the
    /// longest child.
    #[inline]
    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        if axis == self.axis {
            return None;
        }
        Some(content::largest(ctx.children, axis, req))
    }

    #[inline]
    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            own,
            work: measured,
            children,
            ..
        } = ctx;
        let axis = self.axis;
        let room = axis.main(size);
        measured.clear();
        measured.extend((0..children.count()).map(|idx| children.measured(idx)));
        let mut cross = 0.0_f32;
        for line in self.lines(own, measured, room) {
            let JustifyOffsets { start, gap } = JustifyOffsets::new(
                self.justify,
                JustifyRow {
                    leftover: (room - line.main).max(0.0),
                    gap: self.gap,
                    count: line.children.len(),
                },
            );
            let mut at = start;
            for idx in line.children {
                let extent = axis.main(measured[idx].size);
                let slot = axis::compose_rect(
                    axis,
                    AxisExtent::new(at, extent),
                    AxisExtent::new(cross, line.cross),
                );
                children.place(idx, children.fit(idx, slot, self.child_align));
                at += extent + gap;
            }
            cross += line.cross + self.line_gap;
        }
    }
}

/// How far a line may pass its room, logical px: a stack that hugs is placed at its own longest
/// line, which comes back through its padding a rounding step short.
const FIT_TOLERANCE: f32 = 1.0 / 64.0;

/// Children broken into [`Line`]s, of which each holds at least one.
///
/// Compared exactly but for [`FIT_TOLERANCE`], as Flexbox breaks a line
/// ([9.3](https://www.w3.org/TR/css-flexbox-1/#algo-line-break)). Refused: both extents on the
/// whole-pixel grid, which lets a line run 63/64 px past its box and only moves where a sub-pixel
/// offer flips it.
#[derive(Clone, Debug)]
struct Lines<'a> {
    children: &'a [Measured],
    axis: Axis,
    gap: f32,
    room: f32,
    next: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    children: Range<usize>,
    main: f32,
    /// The longest it was as it filled: a child pulled back by a negative margin shortens a line
    /// after others had to fit it, so this is what keeps the line whole.
    peak: f32,
    /// Not under zero where margins pull every child out past its size, as a stack's.
    cross: f32,
}

impl Iterator for Lines<'_> {
    type Item = Line;

    fn next(&mut self) -> Option<Line> {
        let axis = self.axis;
        let start = self.next;
        let first = self.children.get(start)?.size;
        let mut main = axis.main(first);
        let mut peak = main;
        let mut cross = axis.cross(first).max(0.0);
        let mut end = start + 1;
        for child in &self.children[end..] {
            let longer = main + self.gap + axis.main(child.size);
            if longer - FIT_TOLERANCE > self.room {
                break;
            }
            main = longer;
            peak = peak.max(longer);
            cross = cross.max(axis.cross(child.size));
            end += 1;
        }
        self.next = end;
        Some(Line {
            children: start..end,
            main,
            peak,
            cross,
        })
    }
}

#[cfg(test)]
mod tests;
