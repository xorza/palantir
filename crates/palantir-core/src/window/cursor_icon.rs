//! The pointer shape a widget asks the host to show.

/// The mouse cursor a widget wants shown this frame, requested via
/// [`Recorder::request_cursor`](crate::widget::Recorder::request_cursor). A backend-agnostic subset that grows as
/// widgets need.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorIcon {
    /// The platform arrow; every frame resets to it.
    #[default]
    Default,
    /// Hand.
    Pointer,
    /// I-beam.
    Text,
    /// Open hand.
    Grab,
    /// Closed hand.
    Grabbing,
    /// Move the thing under the pointer, on both axes.
    Move,
    /// Precise aim — a picker, a canvas tool.
    Crosshair,
    /// Horizontal resize (a vertical divider).
    EwResize,
    /// Vertical resize (a horizontal divider).
    NsResize,
    /// The gesture under way cannot land here.
    NotAllowed,
}
