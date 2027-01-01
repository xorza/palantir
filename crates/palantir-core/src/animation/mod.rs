//! Per-`(WidgetId, AnimationSlot)` animation rows, generic over [`Animatable`]. Storage is
//! type-erased: [`AnimationMap`] holds one boxed [`AnimationMapTyped<T>`] per `TypeId` used.

pub(crate) mod animated;
pub(crate) mod animation_key;
pub(crate) mod animation_map_typed;
pub(crate) mod animation_request;
pub(crate) mod animation_row;
pub(crate) mod animation_slot;
pub(crate) mod animation_spec;
mod duration;
pub(crate) mod easing;
pub(crate) mod motion_role;
pub(crate) mod paint_curve;
pub(crate) mod pass_stamp;
pub(crate) mod phase;
pub(crate) mod spring;

use crate::animation::animation_map_typed::{AnimationClock, AnimationMapTyped, AnimationRows};
use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_spec::AnimationSpec;
use crate::animation::pass_stamp::PassStamp;
use crate::common::type_slots::TypeSlots;
use crate::primitives::math::animatable::Animatable;

/// Central animation table on [`crate::Ui`]; typed maps are allocated on demand by `TypeId`.
#[derive(Debug, Default)]
pub struct AnimationMap {
    stores: TypeSlots<dyn AnimationRows>,
}

impl AnimationMap {
    /// Resolve one call site's animated value for this frame into `request.target`, and whether
    /// it is settled. An instant spec ([`AnimationSpec::is_instant`]) is the target, with no
    /// probe, and leaves a stale row unticked for the end-of-frame sweep to drop.
    ///
    /// The caller owes the repaint when the result is unsettled.
    ///
    /// # Panics
    ///
    /// For a target that is not finite, as [`AnimationMapTyped::tick`] says.
    #[track_caller]
    pub fn animate<T: Animatable>(
        &mut self,
        request: &mut AnimationRequest<T>,
        spec: AnimationSpec,
        clock: AnimationClock,
    ) -> bool {
        if spec.is_instant() {
            return true;
        }
        self.typed_mut::<T>().tick(request, spec, clock)
    }

    fn typed_mut<T: Animatable>(&mut self) -> &mut AnimationMapTyped<T> {
        self.stores.store_of::<AnimationMapTyped<T>>(|map| map).1
    }

    /// Drop every row that `last`, the frame's last record pass, did not tick: a removed widget's, a
    /// slot its caller stopped asking for, and one that pass snapped. An earlier pass of the frame
    /// keeps none, as what it recorded was never shown. Once per recorded frame, from
    /// `WindowFrames::record_frame`.
    ///
    /// A store that drains stays: an empty one costs a walk of no rows. Refused: dropping it, as an
    /// animated widget that comes and goes then allocates on each return.
    pub fn sweep(&mut self, last: PassStamp) {
        for rows in self.stores.iter_mut() {
            rows.sweep(last);
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::animation::AnimationMap;
    use crate::animation::animation_map_typed::AnimationMapTyped;
    use crate::animation::animation_row::AnimationRow;
    use crate::animation::animation_slot::AnimationSlot;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::math::animatable::Animatable;

    impl AnimationMap {
        pub fn row_count<T: Animatable>(&self) -> usize {
            self.stores
                .find::<AnimationMapTyped<T>>()
                .map_or(0, AnimationMapTyped::len)
        }

        /// What the row at `slot` of `id` shows, `None` for one at rest that never moved.
        pub fn shown<T: Animatable>(&self, id: WidgetId, slot: AnimationSlot) -> Option<T> {
            let map = self.stores.find::<AnimationMapTyped<T>>()?;
            map.rows.get(&(id, slot)).map(AnimationRow::cur)
        }
    }
}

#[cfg(test)]
mod tests;
