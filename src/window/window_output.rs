//! The per-window settings the host applies after a frame.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::window::cursor_icon::CursorIcon;
use crate::window::vsync::Vsync;

/// Per-window levels a recorder re-reads every frame and a host applies, unlike the one-shot
/// edges in [`WindowCommands`](crate::window::window_commands::WindowCommands).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct WindowOutput {
    pub(crate) cursor: CursorIcon,
    pub(crate) vsync: Vsync,
    /// `None` for off; a pass nobody asks in turns it off.
    pub(crate) ime_area: Option<ImeArea>,
}

/// Where the input method shows its candidates, and the widget it composes for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ImeArea {
    /// The widget focused as the area was asked for; a new one ends the composition of the last.
    pub(crate) owner: Option<WidgetId>,
    /// The caret, in logical px.
    pub(crate) rect: Rect,
}
