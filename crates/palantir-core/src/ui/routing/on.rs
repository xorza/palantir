//! [`On`]: what a handler of a widget waits for.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::routing::route::{Awaited, KeyMatch, OpenEdit};

/// What a [handler](crate::Response::handle) of a widget waits for. A key and the pointer are heard
/// where the record stands: from the layer it is on, and a key for the scope around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// Whatever input reaches this widget, the one the handler is of or a part of it.
    Input(WidgetId),
    /// The focus came to this widget or to one in it from anywhere, as a
    /// [`WidgetInput::Focus`](crate::widget::WidgetInput::Focus) of `true`: the
    /// [`focusin`](https://w3c.github.io/uievents/#event-type-focusin) of the web.
    FocusIn(WidgetId),
    /// The chord, its modifiers exactly; the open edit first does as it says.
    Shortcut(Shortcut, OpenEdit),
    /// A press of a class while the focus is in this widget, which no scope between them takes.
    Within(KeyFilter, WidgetId),
    /// The chord, whoever it is granted to.
    Overheard(Shortcut),
    /// The pointer events of a set, wherever they land.
    Pointer(PointerWake),
}

impl From<On> for Awaited {
    fn from(on: On) -> Self {
        match on {
            On::Input(id) => Self::Input(id),
            On::FocusIn(id) => Self::FocusIn(id),
            On::Shortcut(shortcut, edit) => Self::Key(KeyMatch::Shortcut(shortcut, edit)),
            On::Within(keys, id) => Self::Key(KeyMatch::Within(keys, id)),
            On::Overheard(shortcut) => Self::Key(KeyMatch::Overheard(shortcut)),
            On::Pointer(wake) => Self::Pointer(wake),
        }
    }
}
