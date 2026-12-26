//! What a measure's answer holds under: the offers the measure cache can serve it at.

use crate::primitives::geometry::size::Size;

/// `stable_from` of an axis that read its offer (Fill share, line break, width-bound text); no
/// finite offer reaches it, so the cache serves only the same offer.
pub(crate) const AT_OFFER_ONLY: f32 = f32::INFINITY;

/// `from`, a bound carried back to the space of `offer`, as one that holds there: an answer
/// measured at an offer holds at it, whatever rounding the way back took. Refused: a tolerance
/// where the bound is read, as the error grows with what was added on the way, not with the offer.
pub(crate) const fn held_at(from: f32, offer: f32) -> f32 {
    if from == AT_OFFER_ONLY {
        from
    } else {
        from.min(offer)
    }
}

/// The bound on an offer of which measure takes `taken` off and hands on the rest, for a rest that
/// holds from `rest`: a plain sum can round so low that the subtraction leaves less than `rest`, and
/// the bound then holds an offer that a fresh measure answers otherwise. The next float up is never
/// under the exact sum, so it leaves `rest`.
pub(crate) const fn before(rest: f32, taken: f32) -> f32 {
    let offer = rest + taken;
    if offer - taken < rest {
        offer.next_up()
    } else {
        offer
    }
}

/// The offers one node's measure answers alike under, as one value: on each axis the bound it holds
/// from, or the offer itself where it holds at that alone or is unbounded, as no finite offer
/// stands for an unbounded one. Compared by its bits, as an unmeasured node's is NaN.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct OfferClass(u64);

impl OfferClass {
    /// The class of a measure at `offer` which holds from `stable_from`.
    pub(crate) const fn new(stable_from: Size, offer: Size) -> Self {
        const fn axis(stable_from: f32, offer: f32) -> u64 {
            let class = if stable_from == AT_OFFER_ONLY || !offer.is_finite() {
                offer
            } else {
                stable_from
            };
            class.to_bits() as u64
        }
        Self((axis(stable_from.w, offer.w) << 32) | axis(stable_from.h, offer.h))
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::size::Size;
    use crate::primitives::layout::offer::{AT_OFFER_ONLY, OfferClass, before, held_at};

    #[test]
    fn a_class_is_the_bound_or_the_offer() {
        let class = |stable_from, offer| OfferClass::new(stable_from, offer);
        let square = |extent| Size::new(extent, extent);
        let held = class(square(120.0), square(300.0));
        assert_eq!(held, class(square(120.0), square(120.0)), "past the bound");
        let only = square(AT_OFFER_ONLY);
        assert_eq!(class(only, square(120.0)), held, "at the bound itself");
        assert_ne!(class(only, square(300.0)), class(only, square(270.0)));
        // An unbounded offer is a class of its own, and each axis counts.
        let unbounded = square(f32::INFINITY);
        assert_eq!(class(square(120.0), unbounded), class(only, unbounded));
        assert_ne!(class(square(120.0), unbounded), held);
        assert_ne!(class(Size::new(120.0, 0.0), square(300.0)), held);
        assert_ne!(class(Size::new(0.0, 120.0), square(300.0)), held);
        // An unmeasured node's, the same each frame.
        let unmeasured = square(f32::NAN);
        assert_eq!(class(only, unmeasured), class(only, unmeasured));
    }

    #[test]
    fn a_bound_never_passes_the_offer_it_was_measured_at() {
        // One f32 step past 979.
        let past = 979.000_06_f32;
        assert_eq!(past.to_bits(), 979.0_f32.to_bits() + 1);
        for (from, offer, want) in [
            (0.0, 979.0, 0.0),
            (500.0, 979.0, 500.0),
            (979.0, 979.0, 979.0),
            (past, 979.0, 979.0),
            (AT_OFFER_ONLY, 979.0, AT_OFFER_ONLY),
            (500.0, f32::INFINITY, 500.0),
        ] {
            assert_eq!(held_at(from, offer), want, "{from} at {offer}");
        }
    }

    /// Over sums that are exact, that round, that cancel and that a negative margin turns: what is
    /// left of the bound is never under the rest, and the bound is the sum, or the next float where
    /// the sum leaves less.
    #[test]
    fn a_bound_carried_past_what_is_taken_leaves_the_rest() {
        assert_eq!(before(100.0, 20.0), 120.0);
        assert_eq!(before(100.0, -20.0), 80.0);
        assert_eq!(before(AT_OFFER_ONLY, 20.0), AT_OFFER_ONLY);
        let mut raised = 0;
        for tenths in 1..=2000_u16 {
            let rest = f32::from(tenths) / 10.0;
            for taken in [-150.3, -20.7, -0.1, 0.0, 0.1, 7.3, 33.3, 1000.1] {
                let bound = before(rest, taken);
                assert!(bound - taken >= rest, "{rest} past {taken}: {bound}");
                let sum = rest + taken;
                let low = sum - taken < rest;
                assert_eq!(bound, if low { sum.next_up() } else { sum });
                raised += u32::from(low);
            }
        }
        assert!(raised > 0, "premise: some sums round low");
    }
}
