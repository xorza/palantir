//! Pairing one node's paint rows against last frame's, and turning the unpaired into damage.

use crate::cascade::paint::{Paint, PaintBlocks};
use crate::common::content_hash::ContentHash;
use crate::common::non_max::NonMaxU32;
use crate::common::span::Span;
use crate::damage;
use crate::damage::backdrop_walk::BackdropWalk;
use crate::damage::inverted_overlaps;
use crate::primitives::geometry::rect::Rect;
use std::cmp::Ordering;

/// Where a node's rows stand in paint order, for marking the rects the matcher pushes.
#[derive(Clone, Copy, Debug)]
pub(super) struct NodeRows {
    pub(super) order: usize,
    /// The node's current span in the plane's rows.
    pub(super) span: Span,
}

impl NodeRows {
    const fn row(self, row: u32) -> u64 {
        BackdropWalk::pos(self.order, self.span.start + row)
    }

    const fn gone(self) -> u64 {
        BackdropWalk::gone_pos(self.order, self.span)
    }
}

/// The backdrops' walk the matcher marks into, the node it diffs, and the plane's backdrops.
#[derive(Debug)]
pub(super) struct RowPlaces<'a> {
    pub(super) backdrops: &'a mut BackdropWalk,
    pub(super) of: NodeRows,
    /// The rows of the plane's backdrops, sorted.
    pub(super) backdrop_rows: &'a [u32],
}

/// Result of [`RowMatcher::diff_changed_leg`].
#[derive(Debug)]
pub(super) struct ChangedLeg {
    /// Span covering this frame's paints: `prev_span` reused when the row count is stable, a fresh
    /// block otherwise.
    pub(super) span: Span,
    /// True when some pair of matched rows swapped relative order. Answered here because
    /// [`RowMatcher::matched_poss`] is retained scratch and on the fast path still holds an earlier
    /// node's answer.
    pub(super) order_inverted: bool,
    /// The first row of the node, by its index in either frame, whose matched twin has another
    /// index in the other. Below it every matched row kept its place; from it on, a key that names a
    /// row by its index may name another one, or stand over other rows.
    pub(super) shifted_from: Option<u32>,
}

/// Scratch for the content-keyed row matcher, and the phases that fill it; every column keeps its
/// capacity across frames.
#[derive(Debug, Default)]
pub(super) struct RowMatcher {
    /// Prev rows claimed by some phase.
    prev_matched: Vec<bool>,
    /// For each curr row, the prev row it paired with, `None` with no exact match in the prev span.
    /// Survives the call for the caller's order-inversion work.
    matched_pos: Vec<Option<NonMaxU32>>,
    /// `(key, row)` for each side's unclaimed rows, sorted: sort-and-merge keeps the all-rows-shifted case at O(n log n).
    prev_keyed: Vec<(PaintKey, u32)>,
    cur_keyed: Vec<(PaintKey, u32)>,
    /// For each prev row `t`, and one past the last, the last curr row matched exactly to a prev
    /// row before `t`: [`Self::gone_place`]'s answer, built once per node while backdrops are on.
    last_matched_before: Vec<Option<NonMaxU32>>,
}

/// One node's paint rows across the frame boundary: the arena block holding last frame's, and this
/// frame's.
#[derive(Clone, Copy, Debug)]
pub(super) struct PaintsChange<'a> {
    pub(super) prev: Span,
    pub(super) cur: &'a [Paint],
}

impl RowMatcher {
    /// Prev row each curr row paired with on the last [`Self::diff_changed_leg`], else `None`.
    /// Only read under [`ChangedLeg::order_inverted`], which no fast-path call sets.
    #[inline]
    pub(super) fn matched_poss(&self) -> &[Option<NonMaxU32>] {
        &self.matched_pos
    }

    /// Per-paint diff leg for the changed-paints arm, from the block `change.prev` names to
    /// `change.cur`.
    ///
    /// Fast path: a bit-identical positional match emits no damage and reuses the span.
    ///
    /// Slow path: exact `(screen, hash)` pairs first (no damage), then a same-`hash` unclaimed prev
    /// row means a move (both rects damaged), else an add. Unclaimed prev rows are removals.
    /// Hash-only matching exists because sub-pixel wobble on `Paint.screen` breaks strict `==`.
    ///
    /// Order check: swapped exact pairs still flip their overlap. This leg only reports it; the
    /// caller emits the overlap, which needs tree context.
    pub(super) fn diff_changed_leg(
        &mut self,
        paints: &mut PaintBlocks,
        out: &mut Vec<Rect>,
        change: PaintsChange<'_>,
        places: &mut RowPlaces<'_>,
    ) -> ChangedLeg {
        let PaintsChange {
            prev: prev_span,
            cur: cur_paints,
        } = change;
        let prev_len = prev_span.len as usize;
        let prev = &paints.slots[prev_span.range()];

        if prev_len == cur_paints.len() && prev.iter().zip(cur_paints).all(|(p, c)| p == c) {
            return ChangedLeg {
                span: prev_span,
                order_inverted: false,
                shifted_from: None,
            };
        }

        self.reset_for(prev, cur_paints);
        self.claim_exact(prev, cur_paints);
        if places.backdrops.is_on() {
            self.index_exact_matches(prev_len);
        }
        let moved_from = self.emit_moves_and_adds(out, prev, cur_paints, places);
        self.emit_removals(out, prev, places);
        let exact_shifted_from = self
            .matched_pos
            .iter()
            .enumerate()
            .filter_map(|(row, matched)| shifted_from(matched.as_ref()?.get(), row as u32))
            .min();

        let span = if prev_len == cur_paints.len() {
            paints.slots[prev_span.range()].copy_from_slice(cur_paints);
            prev_span
        } else {
            // Release before take so a count that moved within its size class reclaims its own
            // block and a toggling shape never grows the arena. `cur_paints` is the cascade's
            // buffer, so no aliasing.
            paints.release(prev_span);
            paints.store(cur_paints)
        };
        ChangedLeg {
            span,
            order_inverted: inverted_overlaps::is_inverted(&self.matched_pos),
            shifted_from: exact_shifted_from.into_iter().chain(moved_from).min(),
        }
    }

    /// Phase 1: reset, claim every same-index bit-identical pair, and key the rest.
    ///
    /// Leaves both keyed lists sorted by `(key, row)`: ascending rows claim ascending indices, and
    /// hash-major `PaintKey` lets [`Self::emit_moves_and_adds`] re-merge on hash alone.
    fn reset_for(&mut self, prev: &[Paint], cur: &[Paint]) {
        self.prev_matched.clear();
        self.prev_matched.resize(prev.len(), false);
        self.matched_pos.clear();
        self.matched_pos.resize(cur.len(), None);
        self.prev_keyed.clear();
        self.cur_keyed.clear();

        let shared = prev.len().min(cur.len());
        for row in 0..shared {
            let (p, c) = (prev[row], cur[row]);
            if p == c {
                self.prev_matched[row] = true;
                self.matched_pos[row] = Some(NonMaxU32::from_idx(row));
            } else {
                self.prev_keyed.push((PaintKey::of(&p), row as u32));
                self.cur_keyed.push((PaintKey::of(&c), row as u32));
            }
        }
        for (offset, p) in prev[shared..].iter().enumerate() {
            self.prev_keyed
                .push((PaintKey::of(p), (shared + offset) as u32));
        }
        for (offset, c) in cur[shared..].iter().enumerate() {
            self.cur_keyed
                .push((PaintKey::of(c), (shared + offset) as u32));
        }
        self.prev_keyed.sort_unstable();
        self.cur_keyed.sort_unstable();
    }

    /// Phase 2: exact `(screen, hash)` pairs anywhere in the span. Emits no damage. Needs the
    /// sorted lists from [`Self::reset_for`].
    fn claim_exact(&mut self, prev: &[Paint], cur: &[Paint]) {
        let (mut prev_idx, mut cur_idx) = (0, 0);
        while prev_idx < self.prev_keyed.len() && cur_idx < self.cur_keyed.len() {
            let (prev_key, prev_row) = self.prev_keyed[prev_idx];
            let (cur_key, cur_row) = self.cur_keyed[cur_idx];
            match prev_key.cmp(&cur_key) {
                Ordering::Less => prev_idx += 1,
                Ordering::Greater => cur_idx += 1,
                Ordering::Equal => {
                    // Key-equal means bit-equal (modulo -0.0), but NaN screens are never `==`.
                    if prev[prev_row as usize] == cur[cur_row as usize] {
                        self.prev_matched[prev_row as usize] = true;
                        self.matched_pos[cur_row as usize] =
                            Some(NonMaxU32::from_idx(prev_row as usize));
                        cur_idx += 1;
                    }
                    prev_idx += 1;
                }
            }
        }
    }

    /// Phase 3: a curr row sharing a prev row's `hash` is the same shape moved, so both rects are
    /// damaged; one with no partner is an add and damages only its own rect. Returns
    /// [`ChangedLeg::shifted_from`] over the moves, which [`Self::matched_poss`] does not hold.
    ///
    /// Requires `cur_keyed` sorted hash-major, so one never-reset forward cursor over `prev_keyed`
    /// serves every curr row. Child markers have zero screens and are dropped by
    /// [`damage::push_screen`]. Each rect is marked with its place for the backdrops' walk: a
    /// current row at its own, a prev row before every current one.
    fn emit_moves_and_adds(
        &mut self,
        out: &mut Vec<Rect>,
        prev: &[Paint],
        cur: &[Paint],
        places: &mut RowPlaces<'_>,
    ) -> Option<u32> {
        let of = places.of;
        let mut prev_idx = 0;
        let mut moved_from: Option<u32> = None;
        for &(cur_key, cur_row) in &self.cur_keyed {
            if self.matched_pos[cur_row as usize].is_some() {
                continue;
            }
            while prev_idx < self.prev_keyed.len() {
                let (prev_key, prev_row) = self.prev_keyed[prev_idx];
                if self.prev_matched[prev_row as usize] || prev_key.hash < cur_key.hash {
                    prev_idx += 1;
                } else {
                    break;
                }
            }
            match self.prev_keyed.get(prev_idx) {
                Some(&(prev_key, prev_row)) if prev_key.hash == cur_key.hash => {
                    if places.backdrops.is_on() {
                        let gone = self.gone_place(prev_row, places);
                        places.backdrops.mark(out.len(), gone);
                    }
                    damage::push_screen(out, prev[prev_row as usize].screen);
                    places.backdrops.mark(out.len(), of.row(cur_row));
                    damage::push_screen(out, cur[cur_row as usize].screen);
                    self.prev_matched[prev_row as usize] = true;
                    moved_from = moved_from
                        .into_iter()
                        .chain(shifted_from(prev_row, cur_row))
                        .min();
                    prev_idx += 1;
                }
                _ => {
                    places.backdrops.mark(out.len(), of.row(cur_row));
                    damage::push_screen(out, cur[cur_row as usize].screen);
                }
            }
        }
        moved_from
    }

    fn emit_removals(&self, out: &mut Vec<Rect>, prev: &[Paint], places: &mut RowPlaces<'_>) {
        for (row, p) in prev.iter().enumerate() {
            if !self.prev_matched[row] {
                if places.backdrops.is_on() {
                    let gone = self.gone_place(row as u32, places);
                    places.backdrops.mark(out.len(), gone);
                }
                damage::push_screen(out, p.screen);
            }
        }
    }

    /// Fill [`Self::last_matched_before`] from the exact matches: each prev row is claimed once, so
    /// its curr row lands one slot past it, and a running max carries it to every later slot.
    fn index_exact_matches(&mut self, prev_len: usize) {
        let before = &mut self.last_matched_before;
        before.clear();
        before.resize(prev_len + 1, None);
        for (cur_row, matched) in self.matched_pos.iter().enumerate() {
            if let Some(prev_row) = matched {
                before[prev_row.idx() + 1] = Some(NonMaxU32::from_idx(cur_row));
            }
        }
        for t in 1..before.len() {
            let carried = before[t - 1];
            if carried.map(NonMaxU32::get) > before[t].map(NonMaxU32::get) {
                before[t] = carried;
            }
        }
    }

    /// The place of prev row `prev_row`, gone this frame, for the backdrops' walk: its earliest
    /// possible one, just after the last current row matched exactly to a prev row before it, else
    /// before every current row. A backdrop it could have been under counts it as before. It holds
    /// where the matched rows kept their order: a frame where they did not reads no place
    /// ([`BackdropWalk::note_reorder`]).
    ///
    /// A backdrop now at `prev_row` is the exception: it takes the gone row's own place, so a
    /// backdrop that changed in place is not under itself.
    fn gone_place(&self, prev_row: u32, places: &RowPlaces<'_>) -> u64 {
        let of = places.of;
        let row = of.span.start + prev_row;
        if prev_row < of.span.len && places.backdrop_rows.binary_search(&row).is_ok() {
            return of.row(prev_row);
        }
        self.last_matched_before[prev_row as usize]
            .map_or_else(|| of.gone(), |cur_row| of.row(cur_row.get()) + 1)
    }
}

/// The lower of the two indices of a matched row that has another one now.
fn shifted_from(prev_row: u32, cur_row: u32) -> Option<u32> {
    (prev_row != cur_row).then(|| prev_row.min(cur_row))
}

/// Sort key: hash-major (one order serves both the exact and move passes), then the screen rect's
/// bits with `-0.0` normalized. Key-equal rows are confirmed with `Paint ==` so NaN screens cannot
/// false-pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PaintKey {
    hash: ContentHash,
    screen_bits: [u32; 4],
}

impl PaintKey {
    fn of(p: &Paint) -> Self {
        // `f + 0.0` folds -0.0 onto +0.0 and leaves every other bit pattern, NaN included, unchanged.
        let n = |f: f32| (f + 0.0).to_bits();
        Self {
            hash: p.hash,
            screen_bits: [
                n(p.screen.min.x),
                n(p.screen.min.y),
                n(p.screen.size.w),
                n(p.screen.size.h),
            ],
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::damage::row_matcher::RowMatcher;
    use crate::internals::scratch_report;

    impl RowMatcher {
        pub(crate) fn scratch_bytes(&self) -> usize {
            let Self {
                prev_matched,
                matched_pos,
                prev_keyed,
                cur_keyed,
                last_matched_before,
            } = self;
            scratch_report::vec_bytes(prev_matched)
                + scratch_report::vec_bytes(matched_pos)
                + scratch_report::vec_bytes(prev_keyed)
                + scratch_report::vec_bytes(cur_keyed)
                + scratch_report::vec_bytes(last_matched_before)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::common::non_max::NonMaxU32;
    use crate::damage::row_matcher::RowMatcher;

    /// Curr rows 0..6 matched to prev rows 3, none, 0, 5, none and 6 of 7. Slot `t` holds the last
    /// curr row matched below prev row `t`: none at 0; curr 2 (prev 0) from 1, which curr 0 (prev 3)
    /// does not lower at 4; curr 3 (prev 5) at 6; curr 5 (prev 6) at 7.
    #[test]
    fn the_gone_index_holds_the_last_match_below_each_row() {
        let mut matcher = RowMatcher {
            matched_pos: [Some(3), None, Some(0), Some(5), None, Some(6)]
                .map(|prev_row| prev_row.map(NonMaxU32::from_idx))
                .to_vec(),
            ..RowMatcher::default()
        };
        matcher.index_exact_matches(7);
        let index: Vec<Option<u32>> = matcher
            .last_matched_before
            .iter()
            .map(|cur_row| cur_row.map(NonMaxU32::get))
            .collect();
        assert_eq!(
            index,
            [
                None,
                Some(2),
                Some(2),
                Some(2),
                Some(2),
                Some(2),
                Some(3),
                Some(5)
            ]
        );
        for (prev_row, &indexed) in index.iter().enumerate() {
            let scan = matcher
                .matched_pos
                .iter()
                .rposition(|matched| matched.is_some_and(|p| p.idx() < prev_row))
                .map(|cur_row| cur_row as u32);
            assert_eq!(indexed, scan, "prev row {prev_row}");
        }
    }
}
