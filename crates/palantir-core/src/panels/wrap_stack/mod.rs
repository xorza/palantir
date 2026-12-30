//! [`WrapStack`]: how a [`Widget::wrap_hstack`](crate::widget::Widget::wrap_hstack) and a
//! [`Widget::wrap_vstack`](crate::widget::Widget::wrap_vstack) put their children.

use crate::panels::justify_offsets::{JustifyOffsets, JustifyRow};
use crate::panels::layers::Layers;
use crate::panels::layout::Layout;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::placed_children::PlacedChildren;
use crate::primitives::layout::axis::{Axis, AxisExtent};
use crate::primitives::layout::gaps::Gaps;
use crate::primitives::layout::justify::Justify;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use crate::primitives::math::num::F32Px;
use bytemuck::{Pod, Zeroable};
use std::ops::Range;

/// The children in lines along one axis, a new one where the next child would not fit, each line as
/// thick as its thickest child.
///
/// A child that fills along the lines takes what it measured to, as one that hugs: nothing says how
/// the rest of a line is shared. One that fills across them takes the thickness of its line.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct WrapStack {
    gap: f32,
    line_gap: f32,
    /// How long the box may grow to hold a child longer than its room, less its padding.
    grows_to: f32,
    /// [`Axis::bit`], as no enum is `Pod`.
    axis: u16,
    /// The place in [`Justify::ALL`].
    justify: u16,
}

impl WrapStack {
    /// The layout of a box that grows along `axis` to `grows_to`, less its padding: under zero for
    /// one of a fixed size, which grows to nothing.
    pub(crate) fn new(axis: Axis, gaps: Gaps, justify: Justify, grows_to: f32) -> Self {
        Self {
            gap: gaps.gap(),
            line_gap: gaps.line_gap(),
            grows_to,
            axis: axis.bit(),
            justify: justify as u16,
        }
    }

    fn axis(self) -> Axis {
        Axis::from_bit(self.axis)
    }

    /// The lines of `children` in a box of `room` along them. They break against the longest child
    /// where that is more, as the box grows to it, so that `measure`, which has the offer, and
    /// `place`, which has the box that came of it, break alike.
    fn lines(self, children: &[Measured], room: f32) -> Lines<'_> {
        let axis = self.axis();
        let longest = children
            .iter()
            .map(|child| axis.main(child.size))
            .fold(0.0, f32::max);
        Lines {
            children,
            axis,
            gap: self.gap,
            room: room.max(longest.min(self.grows_to)),
            next: 0,
        }
    }
}

impl Layout for WrapStack {
    /// What each child measured to.
    type Work = Vec<Measured>;

    /// Gives way to nothing: in a smaller box the lines would break elsewhere.
    fn measure(&self, work: &mut Vec<Measured>, children: &mut MeasuredChildren<'_>) -> Measured {
        let axis = self.axis();
        work.clear();
        // Each in all the room, as WPF's `WrapPanel` measures them: a child takes a line of its own
        // at most, so a text wider than that wraps or cuts there.
        for idx in 0..children.count() {
            work.push(children.measure(idx, Room::ALL, Room::ALL));
        }
        // One line stays one in any room it fits in, so it is tried ahead of reading the room.
        let whole = self.lines(work, f32::INFINITY).next();
        let length = whole.map_or(0.0, |line| line.peak);
        let room = if children.fits(axis, length) {
            f32::INFINITY
        } else {
            children.offer(axis)
        };
        let (mut main, mut cross, mut count) = (0.0_f32, 0.0_f32, 0);
        for line in self.lines(work, room) {
            main = main.max(line.peak);
            cross += line.cross;
            count += 1;
        }
        let gaps = self.line_gap.gaps_between(count);
        axis.compose_size(main, cross + gaps).into()
    }

    /// Across the lines, what the one line takes that there is with no bound on its length. Along
    /// them it is left to the measure: a margin under zero can leave the lines shorter than the
    /// longest child.
    fn content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        if axis == self.axis() {
            return None;
        }
        Layers.content_size(children, axis, req)
    }

    fn place(&self, measured: &mut Vec<Measured>, children: &mut PlacedChildren<'_>) {
        let axis = self.axis();
        let room = axis.main(children.size);
        measured.clear();
        measured.extend((0..children.count()).map(|idx| children.measured(idx)));
        let mut cross = 0.0_f32;
        for line in self.lines(measured, room) {
            let JustifyOffsets { start, gap } = JustifyOffsets::new(
                Justify::ALL[usize::from(self.justify)],
                JustifyRow {
                    leftover: (room - line.main).max(0.0),
                    gap: self.gap,
                    count: line.children.len(),
                },
            );
            let mut at = start;
            for idx in line.children {
                let extent = axis.main(measured[idx].size);
                let slot = axis.compose_rect(
                    AxisExtent::new(at, extent),
                    AxisExtent::new(cross, line.cross),
                );
                children.place(idx, children.fit(idx, slot));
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
