//! Which of a node's content sizes one intrinsic query asks for.

use std::iter;

use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::{LenReq, SLOT_COUNT};
use glam::BVec2;

/// The content sizes one walk down the tree finds, of the four a node has: a bit for each
/// [`LenReq::slot`], and never none, as a query that would ask for none is not made
/// ([`Self::retain`]). A measure asks for the least on both axes, and one walk finds both.
///
/// **A runtime value on purpose.** The recursion compiled once a kind of query was tried: a query
/// tree asks for the same all the way, so its branches predict, and the copies cost more than that
/// spares.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct IntrinsicQuery(u8);

/// The size of each [`LenReq::slot`].
const SIZES: [(Axis, LenReq); SLOT_COUNT] = [
    (Axis::X, LenReq::MinContent),
    (Axis::X, LenReq::MaxContent),
    (Axis::Y, LenReq::MinContent),
    (Axis::Y, LenReq::MaxContent),
];

impl IntrinsicQuery {
    pub(crate) const ALL: Self = Self((1 << SLOT_COUNT) - 1);

    #[inline]
    pub(crate) const fn single(axis: Axis, req: LenReq) -> Self {
        Self(1 << req.slot(axis))
    }

    /// Both sizes along `axis`.
    #[inline]
    pub(crate) const fn range(axis: Axis) -> Self {
        Self::single(axis, LenReq::MinContent).with(Self::single(axis, LenReq::MaxContent))
    }

    /// The least on each of `axes`, or `None` where it holds none.
    #[inline]
    pub(crate) fn min_content(axes: BVec2) -> Option<Self> {
        let [x, y] = [Axis::X, Axis::Y].map(|axis| Self::single(axis, LenReq::MinContent));
        match (axes.x, axes.y) {
            (true, true) => Some(x.with(y)),
            (true, false) => Some(x),
            (false, true) => Some(y),
            (false, false) => None,
        }
    }

    const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether it asks for `req` on either axis.
    #[inline]
    pub(crate) const fn includes_any(self, req: LenReq) -> bool {
        self.includes(Axis::X, req) || self.includes(Axis::Y, req)
    }

    #[inline]
    pub(crate) const fn includes(self, axis: Axis, req: LenReq) -> bool {
        self.0 & Self::single(axis, req).0 != 0
    }

    /// The sizes it asks for, each by its axis: the least ahead of the most.
    #[inline]
    pub(crate) fn sizes(self) -> impl Iterator<Item = (Axis, LenReq)> {
        let mut rest = self.0;
        iter::from_fn(move || {
            let slot = rest.trailing_zeros() as usize;
            let size = SIZES.get(slot).copied()?;
            rest &= rest - 1;
            Some(size)
        })
    }

    /// The part of it along `axis`.
    #[inline]
    pub(crate) const fn along(self, axis: Axis) -> Option<Self> {
        Self::of(self.0 & Self::range(axis).0)
    }

    /// The part of it not along the `axes` that are set.
    #[inline]
    pub(crate) const fn off(self, axes: BVec2) -> Option<Self> {
        let mut left = self.0;
        if axes.x {
            left &= !Self::range(Axis::X).0;
        }
        if axes.y {
            left &= !Self::range(Axis::Y).0;
        }
        Self::of(left)
    }

    const fn of(slots: u8) -> Option<Self> {
        if slots == 0 { None } else { Some(Self(slots)) }
    }

    /// The same sizes, each on the other axis.
    #[inline]
    pub(crate) const fn across(self) -> Self {
        Self(((self.0 & Self::range(Axis::X).0) << 2) | (self.0 >> 2))
    }

    /// The same sizes on both axes.
    #[inline]
    pub(crate) const fn on_both_axes(self) -> Self {
        self.with(self.across())
    }

    /// The sizes of this query that `known` has no answer for, or `None` where it has all.
    #[inline]
    pub(crate) const fn missing_in(self, known: &IntrinsicSizes) -> Option<Self> {
        Self::of(self.0 & known.unknown_slots())
    }

    /// The sizes of this query `keep` accepts, or `None` when it accepts none; lets a caller that
    /// discards some narrow the recursion.
    #[inline]
    pub(crate) fn retain(self, mut keep: impl FnMut(Axis, LenReq) -> bool) -> Option<Self> {
        let mut kept = 0;
        for (axis, req) in self.sizes() {
            if keep(axis, req) {
                kept |= Self::single(axis, req).0;
            }
        }
        Self::of(kept)
    }
}

#[cfg(test)]
mod tests {
    use crate::layout::intrinsic::intrinsic_query::{IntrinsicQuery, SIZES};
    use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
    use crate::primitives::layout::axis::Axis::{self, X, Y};
    use crate::primitives::layout::len_req::LenReq::{self, MaxContent, MinContent};
    use glam::BVec2;

    fn sizes(query: IntrinsicQuery) -> Vec<(Axis, LenReq)> {
        query.sizes().collect()
    }

    /// Each way to make a query asks for exactly the sizes it names, `includes` says the same, and
    /// what is left of one that keeps none is no query.
    #[test]
    fn a_query_asks_for_exactly_the_sizes_named() {
        let min = IntrinsicQuery::single(X, MinContent);
        let range = IntrinsicQuery::range(Y);
        let least = IntrinsicQuery::min_content(BVec2::TRUE).unwrap();
        for (query, want) in [
            (min, vec![(X, MinContent)]),
            (range, vec![(Y, MinContent), (Y, MaxContent)]),
            (least, vec![(X, MinContent), (Y, MinContent)]),
            (min.across(), vec![(Y, MinContent)]),
            (range.across(), vec![(X, MinContent), (X, MaxContent)]),
            (least.across(), vec![(X, MinContent), (Y, MinContent)]),
            (min.on_both_axes(), vec![(X, MinContent), (Y, MinContent)]),
            (least.along(Y).unwrap(), vec![(Y, MinContent)]),
            (
                range.retain(|_, req| req == MaxContent).unwrap(),
                vec![(Y, MaxContent)],
            ),
        ] {
            assert_eq!(sizes(query), want);
            for axis in [X, Y] {
                for req in [MinContent, MaxContent] {
                    let asked = want.contains(&(axis, req));
                    assert_eq!(
                        query.includes(axis, req),
                        asked,
                        "{query:?} {axis:?} {req:?}"
                    );
                }
            }
        }
        assert_eq!(
            IntrinsicQuery::min_content(BVec2::new(true, false)),
            Some(min)
        );
        assert_eq!(
            IntrinsicQuery::min_content(BVec2::new(false, true)),
            Some(min.across())
        );
        assert_eq!(IntrinsicQuery::min_content(BVec2::FALSE), None);
        assert_eq!(least.off(BVec2::new(true, false)), least.along(Y));
        assert_eq!(least.off(BVec2::FALSE), Some(least));
        assert_eq!(least.off(BVec2::TRUE), None);
        assert!(range.includes_any(MaxContent));
        assert!(!least.includes_any(MaxContent));
        assert_eq!(min.along(Y), None);
        assert_eq!(range.retain(|_, _| false), None);
    }

    /// The table a query reads its sizes from is in the order of the slots.
    #[test]
    fn each_size_stands_at_its_slot() {
        let slots = SIZES.map(|(axis, req)| req.slot(axis));
        assert_eq!(slots, [0, 1, 2, 3]);
    }

    /// Of a range along X and the least along Y, with the most along X known, the two leasts are
    /// missing; with all known, none is.
    #[test]
    fn a_query_goes_on_with_what_is_not_known() {
        let least = IntrinsicQuery::min_content(BVec2::TRUE).unwrap();
        let mut known = IntrinsicSizes::UNKNOWN;
        assert_eq!(least.missing_in(&known), Some(least));
        known.set(X, MaxContent, 9.0);
        assert_eq!(least.missing_in(&known), Some(least));
        known.set(X, MinContent, 3.0);
        assert_eq!(least.missing_in(&known), least.along(Y));
        known.set(Y, MinContent, 0.0);
        assert_eq!(least.missing_in(&known), None);
    }
}
