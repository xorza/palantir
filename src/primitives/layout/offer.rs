//! What a measure's answer holds under: the offers the measure cache can serve it at.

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

#[cfg(test)]
mod tests {
    use crate::primitives::layout::offer::{AT_OFFER_ONLY, held_at};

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
}
