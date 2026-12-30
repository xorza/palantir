//! [`LenReq`]: which of the two content sizes is asked for.

use crate::primitives::layout::axis::Axis;

/// Which size of its content a widget is asked for along an axis, as CSS names the two.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum LenReq {
    /// The least it takes without breaking: the longest word of a text.
    MinContent,
    /// What it takes with no bound: a text on one line.
    MaxContent,
}

/// How many content sizes a node has: one for each [`LenReq`] on each [`Axis`].
pub(crate) const SLOT_COUNT: usize = 4;

impl LenReq {
    #[inline]
    pub(crate) const fn slot(self, axis: Axis) -> usize {
        let a = match axis {
            Axis::X => 0,
            Axis::Y => 1,
        };
        let r = match self {
            Self::MinContent => 0,
            Self::MaxContent => 1,
        };
        a * 2 + r
    }
}

const _: () = {
    assert!(LenReq::MinContent.slot(Axis::X) < SLOT_COUNT);
    assert!(LenReq::MinContent.slot(Axis::Y) < SLOT_COUNT);
    assert!(LenReq::MaxContent.slot(Axis::X) < SLOT_COUNT);
    assert!(LenReq::MaxContent.slot(Axis::Y) < SLOT_COUNT);
};
