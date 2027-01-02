//! [`WidgetInput`]: what a widget's handler takes, ahead of the record.

use crate::input::frame_edges::PointerInput;
use crate::primitives::input::interaction::click::Click;
use crate::primitives::input::interaction::drag::Drag;
use crate::primitives::input::interaction::scroll_input::ScrollInput;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use crate::ui::edit_end::EditEnd;
use crate::ui::overlay_close::OverlayClose;

/// One edge that reached a widget. A disabled widget gets none but the end of what it had begun:
/// [`Hover`](Self::Hover) and [`Focus`](Self::Focus) of `false`, the end of a [`Drag`](Self::Drag),
/// a [`Release`](Self::Release) and the [`Close`](Self::Close) of an overlay.
#[derive(Clone, Copy, Debug)]
pub enum WidgetInput<'a> {
    /// A button went down on it.
    Press(PointerButton, Click),
    /// A press ended on it with no drag, or a key of its
    /// [`Activation`](crate::widget::Activation) acted on it.
    Click(PointerButton, Click),
    /// A press on it ended with no click and no drag: let go off it, taken back, or let go on a
    /// widget disabled since, which takes no click. So each press ends in exactly one of this,
    /// [`Click`](Self::Click) and a drag's last step.
    Release(PointerButton),
    /// A step of a drag that began on it.
    Drag(PointerButton, Drag),
    /// The frame's scroll and pinch over it.
    Scroll(ScrollInput),
    /// The pointer came over it or left.
    Hover(bool),
    /// It took the focus or lost it.
    Focus(bool),
    /// A key its [input scope](crate::Configure::input_scope) is granted while the focus is in it, or
    /// while it is an open overlay.
    Key(&'a KeyPress),
    /// Text an input method committed, whole, where a typed key would be granted. What a key types
    /// is in its [`KeyPress::text`].
    Typed(&'a str),
    /// An input method began to compose, where a typed key would be granted: what it shows meanwhile
    /// is [`Recorder::ime_preedit`](crate::widget::Recorder::ime_preedit).
    Compose,
    /// The text [`UiCommands::paste_into`](crate::UiCommands::paste_into) read for it.
    Pasted(&'a str),
    /// Hand over what is being typed; the edit goes on.
    Commit,
    /// End what is being typed, as a call such as
    /// `EditableLabel::stop_editing` asked.
    End(EditEnd),
    /// A pointer event the widget watches, wherever it lands.
    Pointer(PointerEvent),
    /// The overlay the widget is closes, unless whoever keeps it open shows it on.
    Close(OverlayClose),
}

impl From<PointerInput> for WidgetInput<'_> {
    fn from(input: PointerInput) -> Self {
        match input {
            PointerInput::Press(button, click) => Self::Press(button, click),
            PointerInput::Click(button, click) => Self::Click(button, click),
            PointerInput::Release(button) => Self::Release(button),
            PointerInput::Drag(button, drag) => Self::Drag(button, drag),
            PointerInput::Scroll(scroll) => Self::Scroll(scroll),
        }
    }
}

impl WidgetInput<'_> {
    /// Whether a disabled widget still gets it, as it ends what the widget began while it was not.
    pub(crate) const fn ends(&self) -> bool {
        match self {
            Self::Hover(on) | Self::Focus(on) => !*on,
            Self::Drag(_, drag) => drag.is_ended(),
            Self::Release(_) | Self::Close(_) => true,
            _ => false,
        }
    }
}
