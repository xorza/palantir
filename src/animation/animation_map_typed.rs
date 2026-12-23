//! The per-`T` animation table, and the one tick that advances a row in it.

use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_row::{self, AnimationRow, MotionRow, Retarget};
use crate::animation::animation_slot::AnimationSlot;
use crate::animation::animation_spec::AnimationSpec;
use crate::common::typed_stores::TypedStore;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::math::animatable::Animatable;
use rustc_hash::FxHashMap;
use std::collections::hash_map::Entry;

/// Per-`T` animation table inside [`AnimationMap`](crate::animation::AnimationMap), a boxed
/// trait object keyed by `TypeId`, allocated on first `Ui::animate::<T>`.
#[derive(Debug)]
pub(crate) struct AnimationMapTyped<T: Animatable> {
    pub(super) rows: FxHashMap<(WidgetId, AnimationSlot), AnimationRow<T>>,
}

impl<T: Animatable> Default for AnimationMapTyped<T> {
    fn default() -> Self {
        Self {
            rows: FxHashMap::default(),
        }
    }
}

/// The frame's animation step: the seconds a row advances by, and the render frame spending
/// them, so a second record pass of one frame does not spend them again.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnimationClock {
    pub(crate) dt: f32,
    pub(crate) render_frame_idx: u64,
}

impl<T: Animatable> AnimationMapTyped<T> {
    /// Insert-or-advance. First touch snaps to the target and returns settled: no animation on
    /// appearance, nor on a target a later pass of that same frame moves, as no frame showed the
    /// first. Later calls advance by `clock.dt` seconds.
    ///
    /// **A new target under the request's key is followed, not animated toward**: the row's offset
    /// and clock carry on, so a look rides a theme transition with no delay while its own state
    /// fade runs. A new key, or no key, retargets.
    ///
    /// **`spec` is read only at a retarget**: a run in flight keeps the spec it started under.
    ///
    /// **A motion starting from rest spends nothing on its first frame**, as a CSS transition
    /// shows its start value: after an idle window, spending `dt` would use up most of
    /// `AnimationSpec::FAST` before anything painted.
    ///
    /// Assumes a real motion spec; `AnimationMap::animate` filters instant ones first.
    ///
    /// The value to show lands in `request.target`, left as passed for a settled row so a row at
    /// rest copies no look (`.notes/PERF.md`, "A look animates in place"). Returns whether the
    /// row is settled.
    ///
    /// # Panics
    ///
    /// For a target that is not finite. The steady path checks nothing, as a row holds only
    /// targets that passed.
    #[track_caller]
    pub(crate) fn tick(
        &mut self,
        request: &mut AnimationRequest<T>,
        spec: AnimationSpec,
        clock: AnimationClock,
    ) -> bool {
        let id = request.id;
        let slot = request.slot;
        let key = request.key;
        let target = &mut request.target;
        let AnimationClock {
            dt,
            render_frame_idx,
        } = clock;
        let row = match self.rows.entry((id, slot)) {
            Entry::Vacant(v) => {
                assert_finite(id, slot, target);
                v.insert(AnimationRow {
                    target: target.clone(),
                    key,
                    motion: None,
                    ticked_at: render_frame_idx,
                    shown: false,
                });
                return true;
            }
            Entry::Occupied(o) => o.into_mut(),
        };
        let already_advanced = row.ticked_at == render_frame_idx;
        row.ticked_at = render_frame_idx;
        row.shown |= !already_advanced;

        // Steady-state fast path: a resting row with the same target is a no-op, the caller's
        // target the value. Retarget detection still runs so a new target starts a motion.
        if row.motion.is_none() && row.target == *target {
            row.key = key;
            return true;
        }
        assert_finite(id, slot, target);
        if !row.shown {
            row.target = target.clone();
            row.key = key;
            return true;
        }

        if key.is_some() && key == row.key && row.target != *target {
            let Some(motion) = &row.motion else {
                row.target = target.clone();
                return true;
            };
            let cur = motion.cur(target);
            row.target = target.clone();
            let step = row.advance_once(cur, already_advanced, dt);
            *target = step.value;
            return step.settled;
        }

        let old_key = row.key;
        row.key = key;
        let mut cur = row.cur();
        if row.target != *target {
            let from_rest = row.motion.is_none();
            // On the stack until it proves to run, so a target that drifts under the floor each
            // frame allocates nothing.
            let mut fresh = None;
            let motion = match &mut row.motion {
                Some(motion) => &mut **motion,
                None => fresh.insert(MotionRow::new(spec.motion, &cur, target)),
            };
            motion.retarget(
                &mut Retarget {
                    cur: &mut cur,
                    old_target: &row.target,
                    target,
                    old_key,
                    key,
                    at_rest: from_rest,
                },
                spec.motion,
            );
            // Snap-if-close, on the retarget alone: a change too small to see settles at
            // once. A running motion ends by its own rule; checked mid-curve this floor cut
            // `OutBack` short where it crosses the target toward the overshoot.
            let close = motion.close_enough(&animation_row::offset(&cur, target));
            row.target = target.clone();
            if close {
                row.motion = None;
                return true;
            }
            if let Some(motion) = fresh {
                row.motion = Some(Box::new(motion));
                *target = cur;
                return false;
            }
        }

        let step = row.advance_once(cur, already_advanced, dt);
        *target = step.value;
        step.settled
    }
}

/// Panics for a target that never settles: NaN differs from itself, so it would retarget and
/// repaint every frame. Checked through `sub`, which catches an infinity too, as `inf - inf` is
/// NaN.
#[track_caller]
fn assert_finite<T: Animatable>(id: WidgetId, slot: AnimationSlot, target: &T) {
    assert!(
        target.sub(target).magnitude_squared().is_finite(),
        "animation target of {id:?} {slot:?} is not finite",
    );
}

impl<T: Animatable> TypedStore<u64> for AnimationMapTyped<T> {
    fn sweep(&mut self, render_frame_idx: &u64) {
        self.rows
            .retain(|_, row| row.ticked_at == *render_frame_idx);
    }
    fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// Reach-ins for the animation tests. `cfg(test)` alone, since benches compile under `internals`
/// without the harness that reads the row count.
#[cfg(test)]
pub(crate) mod internals {
    use crate::animation::animated::Animated;
    use crate::animation::animation_map_typed::{AnimationClock, AnimationMapTyped};
    use crate::animation::animation_request::AnimationRequest;
    use crate::animation::animation_spec::AnimationSpec;
    use crate::primitives::math::animatable::Animatable;

    impl<T: Animatable> AnimationMapTyped<T> {
        pub(crate) fn len(&self) -> usize {
            self.rows.len()
        }

        /// [`Self::tick`] on a render frame after every row's last tick.
        pub(crate) fn step(
            &mut self,
            request: AnimationRequest<T>,
            spec: AnimationSpec,
            dt: f32,
        ) -> Animated<T> {
            let render_frame_idx = self
                .rows
                .values()
                .map(|row| row.ticked_at)
                .max()
                .unwrap_or(0)
                + 1;
            self.ticked(
                request,
                spec,
                AnimationClock {
                    dt,
                    render_frame_idx,
                },
            )
        }

        pub(crate) fn ticked(
            &mut self,
            mut request: AnimationRequest<T>,
            spec: AnimationSpec,
            clock: AnimationClock,
        ) -> Animated<T> {
            let settled = self.tick(&mut request, spec, clock);
            Animated {
                value: request.target,
                settled,
            }
        }
    }
}
