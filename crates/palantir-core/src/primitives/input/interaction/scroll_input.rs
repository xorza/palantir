//! [`ScrollInput`]: a frame's scroll and pinch of a widget, as its row hands them over.

use glam::Vec2;

use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::zoom_factor::ZoomFactor;

/// What the wheel, the touchpad and a pinch turned over a widget in one frame, summed, with the
/// input around the last of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollInput {
    /// The travel of the wheel and the touchpad, on a widget with
    /// [`Sense::SCROLL`](crate::Sense::SCROLL).
    pub wheel: WheelDelta,
    /// The pinch as a factor, whatever modifier is held, on a widget with
    /// [`Sense::PINCH`](crate::Sense::PINCH); [`ZoomFactor::ONE`] for none. Fold it into a held zoom
    /// with [`ZoomFactor::compose`], which keeps that in range.
    pub zoom: ZoomFactor,
    /// Where the pointer is, in the window's logical pixels.
    pub at: Vec2,
    /// [`Self::at`] in the widget's own space, from its corner.
    pub local: Vec2,
    /// The modifiers held.
    pub mods: Modifiers,
}
