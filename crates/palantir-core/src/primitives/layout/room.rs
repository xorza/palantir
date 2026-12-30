//! [`Room`]: how much of a panel's own room a child is measured in.

use crate::primitives::layout::offer;

/// The room a [`Layout`](crate::widget::Layout) measures a child in along one axis, the margin of
/// the child in it. Room under zero is no room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    /// This much, logical px, whatever the panel has; infinite for no bound.
    Exact(f32),
    /// All the panel has there less this much, logical px and finite. A measure in it holds for as
    /// long as the child's does, so a resize that moves no line of a text measures nothing again.
    AllBut(f32),
}

impl Room {
    /// All the panel has.
    pub const ALL: Self = Self::AllBut(0.0);

    /// Panics on a room that is no length.
    #[inline]
    #[track_caller]
    pub(crate) fn check(self) {
        match self {
            Self::Exact(room) => {
                assert!(!room.is_nan(), "a child is measured in a room of NaN");
            }
            Self::AllBut(taken) => assert!(
                taken.is_finite(),
                "a child is measured in all the room but {taken}, not a finite length",
            ),
        }
    }

    /// What it comes to in a panel offered `offer`, for a child that takes no offer under `least`.
    #[inline]
    pub(crate) const fn within(self, offer: f32, least: f32) -> f32 {
        let room = match self {
            Self::Exact(room) => room,
            Self::AllBut(taken) => offer - taken,
        };
        room.max(least)
    }

    /// The least offer from which a child measured in this room at `offer` answers the same, for a
    /// child that holds from `child_from` and takes no offer under `least`.
    #[inline]
    pub(crate) const fn holds_from(self, child_from: f32, offer: f32, least: f32) -> f32 {
        match self {
            Self::AllBut(taken) if child_from > least => {
                offer::held_at(offer::before(child_from, taken), offer)
            }
            Self::AllBut(_) | Self::Exact(_) => 0.0,
        }
    }
}

impl From<f32> for Room {
    fn from(room: f32) -> Self {
        Self::Exact(room)
    }
}
