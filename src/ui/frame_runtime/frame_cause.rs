//! [`FrameCause`]: why a frame was asked for.

use std::panic::Location;

/// What asks for a frame, the weaker first. No ask is the `None` of an `Option`, which orders below
/// all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FrameCause {
    /// The frame before it left a relayout or a hover unsettled. A loop asks by nothing else.
    Carried,
    /// A record asked for the next frame, from here: an app that does so in every frame, for
    /// nothing, is an idle loop.
    Asked(&'static Location<'static>),
    /// Anything else: input, a wake, a resize, an animation, a setting.
    Driven,
}

impl FrameCause {
    /// Whether frames come of it past the one that settles, so what a frame carries is no loop.
    pub(crate) const fn drives(self) -> bool {
        !matches!(self, Self::Carried)
    }

    /// The place of a record's ask, `None` where anything else asked.
    pub(crate) const fn asked_from(self) -> Option<&'static Location<'static>> {
        match self {
            Self::Asked(from) => Some(from),
            Self::Carried | Self::Driven => None,
        }
    }

    /// What another window follows a frame of this cause for: an ask here is none of its own.
    pub(crate) const fn followed(self) -> Self {
        match self {
            Self::Carried => Self::Carried,
            Self::Asked(_) | Self::Driven => Self::Driven,
        }
    }
}
