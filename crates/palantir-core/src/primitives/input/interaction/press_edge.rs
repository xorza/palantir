//! [`PressEdge`]: what a widget's press effect follows.

use glam::Vec2;

/// What the primary button does on a widget this frame, as its press effect follows it, points in
/// logical px from the widget's top-left.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PressEdge {
    /// No press is on the widget: one still held ends here, as when the widget was disabled under
    /// it, which empties its button state.
    #[default]
    Idle,
    /// A press landed at `point`.
    Pressed { point: Vec2 },
    /// The press goes on.
    Held,
    /// A press ended: the held one, or, with none held, one that pressed and released in this
    /// frame at `center`, as a focused widget's activation key gives it.
    Released { center: Vec2 },
}

impl PressEdge {
    /// Whether this starts a press where none is live.
    pub(crate) const fn starts(self) -> bool {
        matches!(self, Self::Pressed { .. } | Self::Released { .. })
    }
}
