//! Which backdrops the frame's damage reaches from below, so their captures go stale.
//!
//! # Decisions
//!
//! - **Damage takes a backdrop's rect, not its footprint.** Each raw damage rect has a place in
//!   paint order; a row that left takes the earliest place it could
//!   have had, a cost of one capture at worst. One forward walk over the backdrops in paint order
//!   is the fixed point: damage before a backdrop that touches its footprint adds the backdrop's
//!   rect, which counts as damage at the backdrop's place for the backdrops above it. The encode
//!   filter adds the footprint of each backdrop the damage reaches. Refused: Chromium's
//!   whole-surface rule, which repaints the surface for one backdrop.
//! - **A backdrop the last frame did not hold is stale.** Its rect joins the damage and its
//!   footprint the encode filter, so the capture it takes reads every draw under it.
//! - **A node holds no capture from the first of its rows that shifted on.** A backdrop's key is
//!   its row among its owner's, so a row that comes or goes before it gives it a new key, or that of
//!   another backdrop, whose capture shows what lay under that one; the row matcher sees the same
//!   row and damages nothing. Cost: a capture more for each backdrop past the shift on that frame.
//!   Refused: a key by content, as two panes alike on one canvas share it; the widget's own id, as
//!   one canvas draws many.
//! - **A frame that reordered recaptures each backdrop its damage touches.** A place says what is
//!   under a backdrop now, and paint that left from under it, by a swap or a move to another
//!   parent, has one above it. Refused: a floor on the places inside each reordered subtree, which
//!   saves a little and adds a range to carry through the walk.
//! - **A swap damages what one side's blur reads of the other**, not their overlap alone
//!   ([`BackdropWalk::reach`]).

use crate::cascade::Cascade;
use crate::cascade::plane_backdrop::PlaneBackdrop;
use crate::damage::dirty_backdrops::DirtyBackdrops;
use crate::damage::raw_damage::{PaintPos, RawDamage};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::backdrop_keys::BackdropKeys;
use crate::primitives::identity::widget_id::WidgetId;
use crate::scene::forest::Forest;
use std::mem;
use std::ops::Range;

/// The raw rects of one place, as the walk reads them: in paint order, with their bounds, so a
/// footprint far from a run skips its rects.
#[derive(Clone, Debug)]
struct RawRun {
    pos: PaintPos,
    rects: Range<usize>,
    bounds: Rect,
    /// The bounds of this run and every run before it in paint order.
    prefix_bounds: Rect,
}

/// The forward walk over a frame's backdrops, and the keys it holds between frames.
#[derive(Debug, Default)]
pub struct BackdropWalk {
    /// Walk scratch: the raw rects' runs in paint order.
    runs: Vec<RawRun>,
    held: BackdropKeys,
    keys: BackdropKeys,
    /// The backdrops this frame's damage left stale.
    dirty: DirtyBackdrops,
    reach: f32,
}

impl BackdropWalk {
    /// Start a frame: hold the last frame's backdrop keys, take `cascade`'s, and drop the last
    /// frame's stale backdrops. A whole frame starts here too and reports no stale
    /// backdrop.
    pub(super) fn start_frame(&mut self, cascade: &Cascade) {
        self.next_keys(&cascade.backdrop_keys);
        self.reach = cascade
            .planes
            .iter_paint_order()
            .flat_map(|(_, plane)| &plane.backdrops)
            .map(|backdrop| {
                let before = backdrop.rect.min - backdrop.footprint.min;
                let after = backdrop.footprint.max() - backdrop.rect.max();
                before.max(after).max_element()
            })
            .fold(0.0, f32::max);
    }

    fn next_keys(&mut self, keys: &BackdropKeys) {
        self.dirty.clear();
        self.reach = 0.0;
        mem::swap(&mut self.held, &mut self.keys);
        self.keys.clone_from(keys);
    }

    pub(super) const fn is_on(&self) -> bool {
        !self.keys.is_empty()
    }

    /// Hold no capture under a key of `owner`'s at row `from` or later, as its rows shifted there.
    pub(super) fn drop_held(&mut self, owner: WidgetId, from: u32) {
        if self.is_on() {
            self.held.drop_rows(owner, from);
        }
    }

    /// How far past its rect a backdrop of this frame reads at most, in the raw rects' px; 0 with
    /// none.
    pub(super) const fn reach(&self) -> f32 {
        self.reach
    }

    pub const fn dirty(&self) -> &DirtyBackdrops {
        &self.dirty
    }

    /// Walk the backdrops in paint order: a backdrop the last frame did not hold, or whose
    /// footprint a rect painted before it touches, has a stale capture, so its rect joins the
    /// damage and its key joins [`Self::dirty`]. Returns `false` when more backdrops went stale
    /// than it holds.
    pub(super) fn walk(&mut self, cascade: &Cascade, forest: &Forest, raw: &mut RawDamage) -> bool {
        if !self.is_on() {
            return true;
        }
        let backdrops =
            forest
                .trees
                .iter_paint_order()
                .enumerate()
                .flat_map(|(order, (plane, _))| {
                    cascade.planes[plane].backdrops.iter().map(move |backdrop| {
                        (PaintPos::of_row(order, backdrop.paint_row), backdrop)
                    })
                });
        self.walk_backdrops(backdrops, raw)
    }

    /// [`Self::walk`] over `backdrops`, each at its place, in paint order.
    ///
    /// A place only approximates paint order: a row its node paints after a backdrop can stand
    /// below it, and the rects come in any order. The runs before the walk are sorted by place
    /// once, with the bounds of each prefix, so the runs before a backdrop are the prefix a binary
    /// search finds, and that prefix's bounds reject a footprint far from all of it. The rects the
    /// walk pushes, at most [`DirtyBackdrops::CAP`], each stand before every backdrop still to
    /// come, as the backdrops do come in paint order. Cost: each backdrop reads the bounds of each
    /// run before it whose prefix its footprint touches, and the rects of a run whose own bounds it
    /// touches.
    fn walk_backdrops<'a>(
        &mut self,
        backdrops: impl Iterator<Item = (PaintPos, &'a PlaneBackdrop)>,
        raw: &mut RawDamage,
    ) -> bool {
        self.sort_runs(raw);
        let walked = raw.rects().len();
        for (pos, backdrop) in backdrops {
            let footprint = backdrop.footprint;
            let touches = |rects: &[Rect]| rects.iter().any(|r| r.intersects(footprint));
            let ready = self.runs.partition_point(|run| run.pos < pos);
            let before = ready
                .checked_sub(1)
                .is_some_and(|last| self.runs[last].prefix_bounds.intersects(footprint))
                && self.runs[..ready].iter().any(|run| {
                    run.bounds.intersects(footprint) && touches(&raw.rects()[run.rects.clone()])
                });
            if self.held.contains(backdrop.key) && !before && !touches(&raw.rects()[walked..]) {
                continue;
            }
            if !self.dirty.push(backdrop.key) {
                return false;
            }
            raw.push(pos, backdrop.rect);
        }
        true
    }

    /// The runs of `raw` in paint order, each with the bounds of the runs up to it.
    fn sort_runs(&mut self, raw: &RawDamage) {
        self.runs.clear();
        self.runs.extend(raw.runs().map(|(pos, rects)| {
            RawRun {
                pos,
                bounds: raw.rects()[rects.clone()]
                    .iter()
                    .fold(Rect::ZERO, |bounds, r| bounds.union(*r)),
                rects,
                prefix_bounds: Rect::ZERO,
            }
        }));
        self.runs.sort_unstable_by_key(|run| run.pos);
        let mut prefix = Rect::ZERO;
        for run in &mut self.runs {
            prefix = prefix.union(run.bounds);
            run.prefix_bounds = prefix;
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::cascade::plane_backdrop::PlaneBackdrop;
    use crate::damage::backdrop_walk::BackdropWalk;
    use crate::damage::raw_damage::{PaintPos, RawDamage};
    use crate::internals::heap;
    use crate::primitives::identity::backdrop_key::BackdropKey;
    use crate::primitives::identity::backdrop_keys::BackdropKeys;

    impl BackdropWalk {
        /// Mark backdrop `key` stale, as a walk that found damage under it does.
        /// # Panics
        ///
        /// Panics past
        /// [`DirtyBackdrops::CAP`](crate::damage::dirty_backdrops::DirtyBackdrops::CAP), which a
        /// real walk answers by painting whole.
        pub(crate) fn force_stale(&mut self, key: BackdropKey) {
            assert!(
                self.dirty.push(key),
                "more stale backdrops than a frame holds"
            );
        }

        /// `Self::start_frame` over `keys`, for a bench without a cascade.
        pub fn start_over(&mut self, keys: &BackdropKeys) {
            self.next_keys(keys);
        }

        /// `Self::walk` over `backdrops` at their places, for a bench without a cascade.
        pub fn walk_over(
            &mut self,
            backdrops: &[(PaintPos, PlaneBackdrop)],
            raw: &mut RawDamage,
        ) -> bool {
            self.walk_backdrops(backdrops.iter().map(|(at, backdrop)| (*at, backdrop)), raw)
        }

        pub const fn scratch_bytes(&self) -> usize {
            heap::vec_bytes(&self.runs) + self.held.scratch_bytes() + self.keys.scratch_bytes()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::cascade::plane_backdrop::PlaneBackdrop;
    use crate::damage::backdrop_walk::BackdropWalk;
    use crate::damage::dirty_backdrops::DirtyBackdrops;
    use crate::damage::raw_damage::{PaintPos, RawDamage};
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::identity::backdrop_key::BackdropKey;
    use crate::primitives::identity::backdrop_keys::BackdropKeys;
    use crate::primitives::identity::widget_id::WidgetId;

    /// Backdrops `a`, `b` and `c` at rows 10, 20 and 30, each a 10 px square 100 px from the
    /// next.
    fn backdrops() -> Vec<(PaintPos, PlaneBackdrop)> {
        (0..3u32)
            .map(|i| {
                let rect = Rect::new(i as f32 * 100.0, 0.0, 10.0, 10.0);
                let key = BackdropKey {
                    owner: WidgetId::from_hash(u64::from(i)),
                    shape: 0,
                };
                let row = 10 * (i + 1);
                (
                    PaintPos::of_row(0, row),
                    PlaneBackdrop::fixture(key, row, rect),
                )
            })
            .collect()
    }

    /// The backdrops `painted` leaves stale on a frame that holds all three, where each `(pos, x)`
    /// damages a 4 px rect at `x` painted at `pos`.
    fn stale(painted: &[(PaintPos, f32)]) -> DirtyBackdrops {
        let backdrops = backdrops();
        let mut keys = BackdropKeys::default();
        keys.refill(backdrops.iter().map(|(_, backdrop)| backdrop.key));
        let mut walk = BackdropWalk::default();
        walk.start_over(&keys);
        walk.start_over(&keys);
        let mut raw = RawDamage::default();
        raw.start_frame(&keys);
        for &(pos, x) in painted {
            raw.push(pos, Rect::new(x, 2.0, 4.0, 4.0));
        }
        assert!(walk.walk_over(&backdrops, &mut raw));
        *walk.dirty()
    }

    /// A rect stales the backdrop under it only when painted before it, whatever order the rects
    /// came in: at row 25 over `a` (at 10) it is after `a`, at 5 over `b` (at 20) before `b`, at 15
    /// over `c` (at 30) before `c`. At the backdrop's own row it paints after the capture, and just
    /// before that row, before it.
    #[test]
    fn a_rect_stales_only_the_backdrops_painted_after_it() {
        let key = |i: usize| backdrops()[i].1.key;
        let at = |row| PaintPos::of_row(0, row);
        for (painted, expected) in [
            (vec![], vec![]),
            (vec![(at(25), 2.0)], vec![]),
            (
                vec![(at(25), 2.0), (at(5), 102.0), (at(15), 202.0)],
                vec![key(1), key(2)],
            ),
            (vec![(at(10), 2.0)], vec![]),
            (vec![(at(10).before(), 2.0)], vec![key(0)]),
            (
                vec![(PaintPos::BEFORE_EVERY, 2.0), (at(25), 102.0)],
                vec![key(0)],
            ),
        ] {
            assert_eq!(
                stale(&painted),
                DirtyBackdrops::from_iter(expected),
                "{painted:?}"
            );
        }
    }

    /// A backdrop the last frame did not hold is stale, and its rect stands before every later
    /// backdrop: `a`, new, grown to reach `b`'s footprint, stales `b` too.
    #[test]
    fn a_new_backdrops_rect_stales_the_backdrops_above_it() {
        let mut backdrops = backdrops();
        backdrops[0].1.rect = Rect::new(0.0, 0.0, 105.0, 10.0);
        let mut held = BackdropKeys::default();
        held.refill(backdrops[1..].iter().map(|(_, backdrop)| backdrop.key));
        let mut keys = BackdropKeys::default();
        keys.refill(backdrops.iter().map(|(_, backdrop)| backdrop.key));
        let mut walk = BackdropWalk::default();
        walk.start_over(&held);
        walk.start_over(&keys);
        let mut raw = RawDamage::default();
        raw.start_frame(&keys);
        assert!(walk.walk_over(&backdrops, &mut raw));
        assert_eq!(
            *walk.dirty(),
            DirtyBackdrops::from_iter([backdrops[0].1.key, backdrops[1].1.key])
        );
        assert_eq!(raw.rects(), [backdrops[0].1.rect, backdrops[1].1.rect]);
    }
}
