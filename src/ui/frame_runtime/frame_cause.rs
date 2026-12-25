//! [`FrameCause`]: why a frame was asked for.

/// What asks for a frame, the weaker first. No ask is the `None` of an `Option`, which orders below
/// both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FrameCause {
    /// The frame before it left a relayout or a hover unsettled. A loop asks by nothing else.
    Carried,
    /// Anything else: input, a wake, a resize, an animation, the app.
    Driven,
}
