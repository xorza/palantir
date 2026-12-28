//! The damage pass: the cross-frame snapshots it diffs against, and the walk that turns this
//! frame's changes into a region.

use crate::cascade::Cascade;
use crate::cascade::paint::{self, PaintBlocks};
use crate::common::tracy;
use crate::damage::backdrop_walk::BackdropWalk;
use crate::damage::counters::DamageCounters;
use crate::damage::dirty_backdrops::DirtyBackdrops;
use crate::damage::frame_baseline::FrameBaseline;
use crate::damage::inverted_overlaps::InvertedOverlaps;
use crate::damage::node_snapshot::NodeSnapshot;
use crate::damage::plane_frame::PlaneFrame;
use crate::damage::plane_walk::PlaneWalk;
use crate::damage::region::{DamageRegion, MergePolicy};
use crate::damage::root_order::RootOrder;
use crate::damage::row_matcher::RowMatcher;
use crate::damage::{Damage, DamageBase};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::{WidgetIdMap, WidgetIdSet};
use crate::scene::forest::Forest;
use crate::shape::paint_animation::paint_mod::PaintMod;
use std::time::Duration;

/// Output of one frame's damage pass plus the cross-frame state it reads; `prev` is mutated in
/// place so steady-state frames don't allocate.
#[derive(Debug, Default)]
pub(crate) struct DamageEngine {
    /// Last frame's snapshot, only for widgets with paint rows. `WidgetId` is unique across planes
    /// (`SeenIds::resolve`), so the bare key is safe.
    prev: WidgetIdMap<NodeSnapshot>,
    paints: PaintBlocks,
    /// What the last presented frame was painted under, or `None`: the frame-wide half of the
    /// baseline [`Self::prev`] holds per widget.
    presented: Option<FrameBaseline>,
    matcher: RowMatcher,
    raw_rects: Vec<Rect>,

    inversions: InvertedOverlaps,

    root_order: RootOrder,

    /// Where the raw rects stand in paint order, the backdrop walk, and the backdrops left stale.
    backdrops: BackdropWalk,

    counters: DamageCounters,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DamageInput<'a> {
    pub(crate) forest: &'a Forest,
    pub(crate) cascade: &'a Cascade,
    /// The surface rect for this frame. Zero area is a caller logic error (hosts clamp to >= 1 px).
    pub(crate) surface: Rect,
    /// The frame-wide paint inputs this frame presents under; a change escalates to
    /// [`Damage::Full`].
    pub(crate) baseline: FrameBaseline,
    pub(crate) prev_time: Option<Duration>,
    pub(crate) now: Duration,
}

impl DamageEngine {
    fn invalidate_prev(&mut self) {
        self.prev.clear();
        self.paints.clear();
    }

    /// Diffs against the just-finished frame and returns a [`Damage`]:
    ///
    /// - `None`: nothing changed.
    /// - [`Damage::Partial`]: coverage below [`FULL_REPAINT_THRESHOLD`](crate::damage::FULL_REPAINT_THRESHOLD).
    /// - [`Damage::Full`]: coverage above it, a [`DamageBase::Discarded`] base, or a moved [`FrameBaseline`].
    ///
    /// `self.prev` is rolled forward in the same pass; entries in `removed` are dropped afterwards.
    /// Rects are in **screen space** (`Paint.screen`), matching where the GPU paints.
    pub(crate) fn compute(
        &mut self,
        input: DamageInput<'_>,
        removed: &WidgetIdSet,
        base: DamageBase,
    ) -> Option<Damage> {
        tracy::zone!();
        let DamageInput {
            forest,
            cascade,
            surface,
            baseline,
            ..
        } = input;
        let force_full = base == DamageBase::Discarded
            || self.presented != Some(baseline)
            || baseline.collision_overlay;
        // Dropping the map here keeps a caller from passing `force_full` without invalidating.
        if force_full {
            self.invalidate_prev();
        }
        self.counters.begin_pass();

        // Pass 1: every damage source pushes into `raw_rects` unmerged.
        self.raw_rects.clear();
        self.backdrops.start_frame(cascade);

        for (order, (plane, tree)) in forest.trees.iter_paint_order().enumerate() {
            let frame = PlaneFrame {
                plane,
                tree,
                cascade: &cascade.planes[plane],
            };
            PlaneWalk {
                prev: &mut self.prev,
                paints: &mut self.paints,
                matcher: &mut self.matcher,
                raw_rects: &mut self.raw_rects,
                backdrops: &mut self.backdrops,
                order,
                inversions: &mut self.inversions,
                counters: &mut self.counters,
                surface,
                force_full,
                frame,
            }
            .run();
            if force_full {
                self.root_order.remember(frame);
            } else {
                self.backdrops
                    .mark(self.raw_rects.len(), BackdropWalk::pos(order, 0));
                let reach = self.backdrops.reach();
                if self
                    .root_order
                    .diff(frame, &mut self.inversions, &mut self.raw_rects, reach)
                {
                    self.backdrops.note_reorder();
                }
            }
        }

        // `self.prev` is populated for the next frame; on `force_full` the rest is moot.
        if force_full {
            return self.note_presented(baseline, Some(Damage::Full));
        }

        // Predamaged anim rects: the structural diff is content-only and misses phase flips, and
        // bumping `node_hash` would invalidate MeasureCache for no layout change.
        self.extend_predamaged(&input);

        // Removed-widget eviction tail: every remaining `prev` entry painted last frame, pushed
        // decomposed (chrome plus per-shape) so a multi-shape owner doesn't push the gaps. Its rows
        // have no place this frame, so they stand before every backdrop.
        self.backdrops
            .mark(self.raw_rects.len(), BackdropWalk::BEFORE_EVERY);
        #[expect(
            clippy::iter_over_hash_type,
            reason = "a fixed hasher, so the eviction rects repeat from run to run"
        )]
        for widget_id in removed {
            if let Some(snap) = self.prev.remove(widget_id) {
                self.raw_rects
                    .extend(paint::screens(&self.paints.slots[snap.paint_span.range()]));
                self.paints.release(snap.paint_span);
            }
        }

        if !self.backdrops.walk(cascade, forest, &mut self.raw_rects) {
            return self.note_presented(baseline, Some(Damage::Full));
        }
        let damage = self.finish_region(surface);
        self.note_presented(baseline, damage)
    }

    pub(crate) const fn dirty_backdrops(&self) -> &DirtyBackdrops {
        self.backdrops.dirty()
    }

    /// Stamps the baseline a frame presents under and hands its damage back; a skipped frame is
    /// not stamped.
    const fn note_presented(
        &mut self,
        baseline: FrameBaseline,
        damage: Option<Damage>,
    ) -> Option<Damage> {
        if damage.is_some() {
            self.presented = Some(baseline);
        }
        damage
    }

    fn finish_region(&self, surface: Rect) -> Option<Damage> {
        Damage::new(DamageRegion::collapse_from(
            &self.raw_rects,
            MergePolicy::DEFAULT,
            surface,
        ))
    }

    /// PaintOnly fast path: the tree wasn't rebuilt, so Pass 1 is skipped and only predamaged anim
    /// rects remain. The baseline it presents under is the last one, since the frame plan records
    /// again on any move of what the tree was built under.
    pub(crate) fn compute_paint_only(&mut self, input: DamageInput<'_>) -> Option<Damage> {
        tracy::zone!();
        self.counters.begin_pass();
        debug_assert_eq!(
            self.presented,
            Some(input.baseline),
            "a paint-only frame under a moved baseline: the frame plan must have recorded",
        );
        self.raw_rects.clear();
        self.backdrops.start_frame(input.cascade);
        self.extend_predamaged(&input);
        if !self
            .backdrops
            .walk(input.cascade, input.forest, &mut self.raw_rects)
        {
            return self.note_presented(input.baseline, Some(Damage::Full));
        }
        let damage = self.finish_region(input.surface);
        self.note_presented(input.baseline, damage)
    }

    /// Push the rect of every paint animation on the surface whose sample changed.
    fn extend_predamaged(&mut self, input: &DamageInput<'_>) {
        let Some(prev) = input.prev_time else { return };
        let DamageInput {
            forest,
            cascade,
            surface,
            now,
            ..
        } = *input;
        for (order, (plane, tree)) in forest.trees.iter_paint_order().enumerate() {
            let arena = &cascade.planes[plane].paint_arena;
            for e in &tree.paint_animations.entries {
                if e.animation.next_wake(prev).is_none_or(|wake| wake > now) {
                    continue;
                }
                let reads_time = tree.shapes.records[e.shape_idx as usize].reads_time();
                let shown = |at| {
                    let sample = e.animation.sample(at);
                    PaintMod {
                        time: if reads_time { sample.time } else { 0.0 },
                        ..sample
                    }
                };
                if shown(prev) == shown(now) {
                    continue;
                }
                let Some(row) = arena.shown_animation_row(e, surface) else {
                    continue;
                };
                self.backdrops
                    .mark(self.raw_rects.len(), BackdropWalk::pos(order, row));
                self.raw_rects.push(arena.rows[row as usize].screen);
            }
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::cascade::paint::PaintBlocks;
    use crate::damage::counters::DamageCounters;
    use crate::damage::engine::DamageEngine;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::identity::backdrop_key::BackdropKey;

    impl DamageEngine {
        pub(crate) fn raw_rects(&self) -> &[Rect] {
            &self.raw_rects
        }

        pub(crate) fn force_stale_backdrop(&mut self, key: BackdropKey) {
            self.backdrops.force_stale(key);
        }

        pub(crate) const fn counters(&self) -> &DamageCounters {
            &self.counters
        }

        pub(crate) const fn paints(&self) -> &PaintBlocks {
            &self.paints
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::cascade::paint::{self, Paint};
    use crate::damage::engine::DamageEngine;
    use crate::damage::node_snapshot::NodeSnapshot;
    use crate::internals::scratch_report;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap};

    impl DamageEngine {
        pub(crate) const fn prev(&self) -> &WidgetIdMap<NodeSnapshot> {
            &self.prev
        }

        pub(crate) const fn prev_mut(&mut self) -> &mut WidgetIdMap<NodeSnapshot> {
            &mut self.prev
        }

        /// The buffers no frame reads from an earlier one; `root_order` holds both kinds.
        pub(crate) fn scratch_bytes(&self) -> usize {
            let Self {
                prev: _,
                paints: _,
                presented: _,
                matcher,
                raw_rects,
                inversions,
                root_order,
                backdrops,
                counters: _,
            } = self;
            matcher.scratch_bytes()
                + backdrops.scratch_bytes()
                + scratch_report::vec_bytes(raw_rects)
                + inversions.scratch_bytes()
                + root_order.scratch_bytes()
        }

        /// Union of the paint screens retained for `widget_id` last frame; `None` if it didn't
        /// paint, [`Rect::ZERO`] if its rows painted nothing.
        pub(crate) fn prev_paint_rect(&self, widget_id: WidgetId) -> Option<Rect> {
            let snap = self.prev.get(&widget_id)?;
            Some(paint::union_screens(
                &self.paints.slots[snap.paint_span.range()],
            ))
        }

        /// The paint rows retained for `widget_id` last frame, in row order.
        pub(crate) fn prev_paint_rows(&self, widget_id: WidgetId) -> &[Paint] {
            let snap = self
                .prev
                .get(&widget_id)
                .expect("the widget painted last frame");
            &self.paints.slots[snap.paint_span.range()]
        }
    }
}
