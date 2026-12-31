//! [`Drag`]: one step of a widget's drag, as its row hands it over.

use glam::Vec2;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::modifiers::Modifiers;

/// One step of a drag, with the input around it as it came. A frame's moves are one step. Only a
/// widget that senses [`Sense::DRAG`](crate::Sense::DRAG) drags, as a row of its drags has it do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    /// Where in the drag this step stands.
    pub phase: DragPhase,
    /// The pointer's way since the press, in the widget's own space; the last of it as the drag
    /// ends.
    pub travel: Vec2,
    /// Where the pointer is, in the window's logical pixels.
    pub at: Vec2,
    /// [`Self::at`] in the widget's own space, from its corner.
    pub local: Vec2,
    /// The topmost widget under the pointer, which a drop would land on.
    pub over: Option<WidgetId>,
    /// The modifiers held.
    pub mods: Modifiers,
}

/// The steps of a drag, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    /// The travel passed the threshold, which latched the drag.
    Started,
    /// It moved on, or it stands still and another of its fields changed: the layout moved what lies
    /// under the pointer, or a modifier went down or up.
    Moved,
    /// The button came up.
    Stopped,
    /// It ended with no release: the window lost the keyboard, the widget left the tree or shows no
    /// more, the system took the press back, or the release was lost. A gesture whose value shows as
    /// it runs, as a slider's, commits here too; one whose effect waits for the release, as a
    /// stroke's, drops it, as at a web page's
    /// [`pointercancel`](https://www.w3.org/TR/pointerevents3/#the-pointercancel-event).
    Cut,
}

impl Drag {
    /// Whether this step is the drag's last, by a release or cut off.
    pub const fn is_ended(self) -> bool {
        matches!(self.phase, DragPhase::Stopped | DragPhase::Cut)
    }
}
