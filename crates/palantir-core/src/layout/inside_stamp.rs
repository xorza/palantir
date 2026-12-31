//! [`InsideStamp`]: what the inside of a node stands on past the node's own rect.

use std::hash::{Hash as _, Hasher as _};

use crate::common::hash::Hasher;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::offer::AT_OFFER_ONLY;
use crate::primitives::math::float_hash::FloatHash;

/// What the rects and the text inside a node follow from beside its authoring and its own rect, as
/// one value: the offers its measure answers alike under, and the content of the viewport beside it
/// where its layout reads one.
///
/// Of the offer it holds, on each axis, the bound the measure holds from, or the offer itself where
/// it holds at that alone or is unbounded, as no finite offer stands for an unbounded one. Compared
/// by its bits, as an unmeasured node's is NaN.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct InsideStamp(u64);

impl InsideStamp {
    /// Of a measure at `offer` which holds from `stable_from`, by a layout that read nothing outside.
    #[inline]
    pub(super) fn new(stable_from: Size, offer: Size) -> Self {
        let axis = |stable_from: f32, offer: f32| {
            let held = if stable_from == AT_OFFER_ONLY || !offer.is_finite() {
                offer
            } else {
                stable_from
            };
            u64::from(held.to_bits())
        };
        Self((axis(stable_from.w, offer.w) << 32) | axis(stable_from.h, offer.h))
    }

    /// The layout read the extent `outside` of another node, too.
    pub(super) fn add_read(&mut self, outside: Size) {
        let mut hasher = Hasher::new();
        self.0.hash(&mut hasher);
        outside.hash_visual(&mut hasher);
        self.0 = hasher.finish();
    }
}

#[cfg(test)]
mod tests {
    use crate::layout::inside_stamp::InsideStamp;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::layout::offer::AT_OFFER_ONLY;

    #[test]
    fn an_offer_stands_as_its_bound_or_itself() {
        let class = |stable_from, offer| InsideStamp::new(stable_from, offer);
        let square = |extent| Size::new(extent, extent);
        let held = class(square(120.0), square(300.0));
        assert_eq!(held, class(square(120.0), square(120.0)), "past the bound");
        let only = square(AT_OFFER_ONLY);
        assert_eq!(class(only, square(120.0)), held, "at the bound itself");
        assert_ne!(class(only, square(300.0)), class(only, square(270.0)));
        // An unbounded offer is apart, and each axis counts.
        let unbounded = square(f32::INFINITY);
        assert_eq!(class(square(120.0), unbounded), class(only, unbounded));
        assert_ne!(class(square(120.0), unbounded), held);
        assert_ne!(class(Size::new(120.0, 0.0), square(300.0)), held);
        assert_ne!(class(Size::new(0.0, 120.0), square(300.0)), held);
        // An unmeasured node's, the same each frame.
        let unmeasured = square(f32::NAN);
        assert_eq!(class(only, unmeasured), class(only, unmeasured));
    }

    /// What a layout read outside its node counts beside the offer, and beside having read nothing.
    #[test]
    fn what_a_layout_read_outside_counts() {
        let at = |offer: f32, outside: Option<f32>| {
            let mut stamp =
                InsideStamp::new(Size::new(AT_OFFER_ONLY, 0.0), Size::new(offer, offer));
            if let Some(extent) = outside {
                stamp.add_read(Size::new(0.0, extent));
            }
            stamp
        };
        assert_eq!(at(100.0, Some(70.0)), at(100.0, Some(70.0)));
        let stamps = [
            at(100.0, None),
            at(100.0, Some(0.0)),
            at(100.0, Some(70.0)),
            at(120.0, Some(70.0)),
        ];
        for (idx, stamp) in stamps.iter().enumerate() {
            assert!(!stamps[..idx].contains(stamp), "{idx}: {stamps:?}");
        }
    }
}
