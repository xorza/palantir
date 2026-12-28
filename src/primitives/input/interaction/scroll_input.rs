//! [`ScrollInput`]: a frame's scroll and pinch of a widget, as its row hands them over.

use glam::Vec2;

use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::keyboard::modifiers::Modifiers;

/// What the wheel, the touchpad and a pinch turned over a widget in one frame, summed, with the
/// input around the last of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollInput {
    /// The frame's sum.
    pub delta: ScrollDelta,
    /// Where the pointer is, in the window's logical pixels.
    pub at: Vec2,
    /// [`Self::at`] in the widget's own space, from its corner.
    pub local: Vec2,
    /// The modifiers held.
    pub mods: Modifiers,
}
