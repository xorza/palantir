//! The frame's damage before it is merged into a region.

use crate::cascade::paint::PaintRow;
use crate::common::span::Span;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::backdrop_keys::BackdropKeys;
use std::ops::Range;

/// A place in the paint order of a frame, across its planes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PaintPos(u64);

impl PaintPos {
    /// Before every row, as the removed-widget tail's rects, whose rows have no place this frame.
    pub(super) const BEFORE_EVERY: Self = Self(0);

    /// The place of row `row` of the plane at `order` in paint order. Each row sits at an even
    /// place from 2, so the odd ones beside it are free for what stands just before or after it.
    /// `2 * row + 2` for any `u32` row stays below `1 << 34`.
    pub const fn of_row(order: usize, row: u32) -> Self {
        Self(((order as u64) << 34) | (2 * row as u64 + 2))
    }

    /// The place of a node that paints the rows `span`: its first row's, or, for a node painting no
    /// row, just before the row its empty span starts at, which the next node's paint takes.
    pub(super) const fn of_node(order: usize, span: Span) -> Self {
        let first = Self::of_row(order, span.start);
        if span.len == 0 { first.before() } else { first }
    }

    /// Just before this row.
    pub(super) const fn before(self) -> Self {
        Self(self.0 - 1)
    }

    /// Just after this row.
    pub(super) const fn after(self) -> Self {
        Self(self.0 + 1)
    }
}

/// The rects from `start` up to the next mark's are damage at `pos`.
#[derive(Clone, Copy, Debug)]
struct RawMark {
    start: u32,
    pos: PaintPos,
}

/// The screen rects every damage source pushes, unmerged, each with the place in paint order it
/// came from or an earlier one. The places are kept only on a frame with backdrops, whose walk
/// alone reads them.
#[derive(Debug, Default)]
pub struct RawDamage {
    rects: Vec<Rect>,
    /// The places, one mark per run of rects that share one.
    marks: Vec<RawMark>,
    keeps_places: bool,
    /// Paint changed its order or its parent this frame, so no place says what stood under a
    /// backdrop in the last one.
    reordered: bool,
}

impl RawDamage {
    /// Drop the last frame's damage, and keep places for a frame that paints `backdrops`.
    pub fn start_frame(&mut self, backdrops: &BackdropKeys) {
        self.rects.clear();
        self.marks.clear();
        self.keeps_places = !backdrops.is_empty();
        self.reordered = false;
    }

    /// Damage `screen`, which paint at `pos` or later covers or covered. A rect that holds no
    /// pixel, as a child marker's or a fully clipped shape's, is dropped.
    #[inline]
    pub fn push(&mut self, pos: PaintPos, screen: Rect) {
        if screen.is_paint_empty() {
            return;
        }
        if self.keeps_places && self.marks.last().is_none_or(|last| last.pos != pos) {
            self.marks.push(RawMark {
                start: self.rects.len() as u32,
                pos,
            });
        }
        self.rects.push(screen);
    }

    /// [`Self::push`] of each of `rows`.
    pub(super) fn push_rows(&mut self, pos: PaintPos, rows: &[PaintRow]) {
        for row in rows {
            self.push(pos, row.screen);
        }
    }

    /// Note that paint left its place for one no rect tells: two rows or two roots swapped, or a
    /// node changed its parent or plane.
    pub(super) const fn note_reorder(&mut self) {
        self.reordered = true;
    }

    pub(super) const fn keeps_places(&self) -> bool {
        self.keeps_places
    }

    pub(super) fn rects(&self) -> &[Rect] {
        &self.rects
    }

    /// The runs of rects that share a place, as they were pushed. On a frame that reordered each
    /// stands before every row.
    pub(super) fn runs(&self) -> impl Iterator<Item = (PaintPos, Range<usize>)> {
        self.marks.iter().enumerate().map(|(i, mark)| {
            let end = self
                .marks
                .get(i + 1)
                .map_or(self.rects.len(), |next| next.start as usize);
            let pos = if self.reordered {
                PaintPos::BEFORE_EVERY
            } else {
                mark.pos
            };
            (pos, mark.start as usize..end)
        })
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::damage::raw_damage::RawDamage;
    use crate::internals::heap;

    impl RawDamage {
        pub const fn scratch_bytes(&self) -> usize {
            heap::vec_bytes(&self.rects) + heap::vec_bytes(&self.marks)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::common::span::Span;
    use crate::damage::raw_damage::{PaintPos, RawDamage};
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::identity::backdrop_key::BackdropKey;
    use crate::primitives::identity::backdrop_keys::BackdropKeys;
    use crate::primitives::identity::widget_id::WidgetId;

    /// The places at the first row of the lowest plane: before every row (0), an empty node's just
    /// before the row (1), the row (2), just after it (3). The largest row stays inside its plane.
    #[test]
    fn the_first_row_stands_after_every_place_before_it() {
        let first = PaintPos::of_row(0, 0);
        assert_eq!(
            [
                PaintPos::BEFORE_EVERY,
                first.before(),
                PaintPos::of_node(0, Span::new(0, 0)),
                PaintPos::of_node(0, Span::new(0, 1)),
                first,
                first.after(),
            ]
            .map(|pos| pos.0),
            [0, 1, 1, 2, 2, 3]
        );
        assert_eq!(PaintPos::of_row(1, u32::MAX).0, (1 << 34) | (1 << 33));
    }

    /// Rects at one place share a run, an empty one is dropped with its place, and a place that
    /// comes back starts a run of its own. A reordered frame stands each before every row, and the
    /// next frame starts with none; one without a backdrop keeps the rects alone.
    #[test]
    fn a_rect_keeps_the_place_it_was_pushed_at() {
        let at = |row| PaintPos::of_row(0, row);
        let rect = |x| Rect::new(x, 0.0, 4.0, 4.0);
        let push = |raw: &mut RawDamage| {
            for (row, screen) in [
                (3, rect(0.0)),
                (3, rect(10.0)),
                (4, Rect::ZERO),
                (1, rect(20.0)),
                (3, rect(30.0)),
            ] {
                raw.push(at(row), screen);
            }
        };
        let mut keys = BackdropKeys::default();
        keys.refill([BackdropKey {
            owner: WidgetId::from_hash("pane"),
            shape: 0,
        }]);
        let mut raw = RawDamage::default();
        let rects = [rect(0.0), rect(10.0), rect(20.0), rect(30.0)];

        raw.start_frame(&keys);
        push(&mut raw);
        assert_eq!(raw.rects(), rects);
        assert_eq!(
            raw.runs().collect::<Vec<_>>(),
            [(at(3), 0..2), (at(1), 2..3), (at(3), 3..4)]
        );
        raw.note_reorder();
        assert_eq!(
            raw.runs().collect::<Vec<_>>(),
            [0..2, 2..3, 3..4].map(|range| (PaintPos::BEFORE_EVERY, range))
        );

        raw.start_frame(&keys);
        raw.push(at(5), rect(0.0));
        assert_eq!(raw.runs().collect::<Vec<_>>(), [(at(5), 0..1)]);

        raw.start_frame(&BackdropKeys::default());
        push(&mut raw);
        assert_eq!(raw.rects(), rects);
        assert_eq!(raw.runs().count(), 0);
    }
}
