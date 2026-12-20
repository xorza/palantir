//! Where one pass stands in a main pass broken at its backdrops' barriers.

/// One pass of a main pass the backdrops that capture break at their barriers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MainSegment {
    Whole,
    First,
    Inner,
    Last,
}

impl MainSegment {
    pub(crate) const fn opens(self) -> bool {
        matches!(self, Self::Whole | Self::First)
    }

    pub(crate) const fn closes(self) -> bool {
        matches!(self, Self::Whole | Self::Last)
    }
}
