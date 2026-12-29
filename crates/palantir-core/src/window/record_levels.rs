//! [`RecordLevels`]: what a record pass says of its window's cursor and input method.

use crate::window::cursor_icon::CursorIcon;
use crate::window::ime_area::ImeRequest;

/// What each record pass says afresh, from its default, so a pass that does not ask leaves that. A
/// frame that records nothing keeps the last, and the cursor does not flicker.
#[derive(Debug, Default)]
pub(crate) struct RecordLevels {
    pub(crate) cursor: CursorIcon,
    /// `None` for off: kept as asked, so whoever reads it places it by the newest layout
    /// ([`WindowParts::placed_ime_area`](crate::parts::WindowParts::placed_ime_area)).
    pub(crate) ime: Option<ImeRequest>,
}
