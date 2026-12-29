//! [`ImeArea`]: where a window shows its input method, and the ask it comes from.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;

/// The ask for IME text of the focused widget, as a record pass makes it: the frame's layout, which
/// runs after, says where the caret stands.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ImeRequest {
    pub(crate) owner: WidgetId,
    /// The owner, or a widget in it that the caret moves with.
    pub(crate) part: WidgetId,
    /// The caret from the origin of the part's layout rect, before the transforms around it.
    pub(crate) caret: Rect,
}

/// Where the input method shows its candidates, and the widget it composes for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImeArea {
    /// The widget that asked; a new one ends the composition of the last.
    pub owner: WidgetId,
    /// The caret on the surface, in logical px.
    pub rect: Rect,
}
