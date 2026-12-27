//! [`Click`]: one press or click of a widget, as its row hands it over.

use glam::Vec2;

use crate::primitives::input::keyboard::modifiers::Modifiers;

/// A press on a widget, or the release that completed it with no drag, with the input around it as
/// it came. A key that acts on the focused widget makes one at its center.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    /// Place in the run of presses: 2 for a double click. A key's is 1.
    pub count: u8,
    /// Where the pointer was, in the window's logical pixels.
    pub at: Vec2,
    /// [`Self::at`] in the widget's own space, from its corner.
    pub local: Vec2,
    /// The modifiers held.
    pub mods: Modifiers,
}
