//! [`Behavior`]: what a widget does with its input, ahead of the record.

use crate::primitives::input::interaction::click::Click;
use crate::primitives::input::interaction::drag::Drag;
use crate::primitives::input::interaction::scroll_input::ScrollInput;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use crate::ui::commands::UiCommands;
use crate::ui::edit_end::EditEnd;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::window::Window;

/// What a widget does with its input, ahead of the record that shows it. It holds what the widget
/// was shown with, as a slider's range, step and value, and moves the value on, so two keys in one
/// frame add up. A widget hands one to [`Widget::respond`](crate::widget::Widget::respond) at each
/// record.
///
/// A window runs it once for each edge that reaches the widget, in the order they came, each as one
/// [`WidgetInput`], after the app's rows for the edge and ahead of those for each event it made. As
/// iced's `Widget::update`, with the widget's state in the tree and its messages in the shell
/// ([`button.rs`](https://github.com/iced-rs/iced/blob/master/widget/src/button.rs)). Refused: one
/// run a frame with all its input, a struct whose fields mostly hold nothing and say no order.
pub trait Behavior: 'static {
    /// What the widget keeps from frame to frame, under the id it was recorded by. While `update`
    /// holds it, a read of it by [`Window::state`] panics.
    type State: Default + 'static;

    /// What it hands the app, as a slider its new number.
    type Event: 'static;

    /// Take one edge.
    fn update(
        &mut self,
        state: &mut Self::State,
        input: WidgetInput<'_>,
        ctx: &mut BehaviorCtx<'_, Self::Event>,
    );
}

/// What a [`Behavior`] works with beside its state and the edge. The fields are public so a behavior
/// borrows them apart.
#[derive(Debug)]
pub struct BehaviorCtx<'a, E> {
    /// The layout of the last frame, and the input up to this edge.
    pub window: &'a Window,
    /// What the behavior asks for, carried out in order once the app's rows for the edge and the
    /// events ran, ahead of the next edge.
    pub commands: &'a mut UiCommands,
    /// What it hands the app, in order.
    pub events: &'a mut Vec<E>,
}

/// What a widget made of other widgets does with what one of them made, as a color picker with a
/// move of its hue bar, ahead of the record too: its part's behavior ran, this runs for each event it
/// gave.
pub(crate) trait Hears: 'static {
    /// What the part makes.
    type Heard: 'static;
    /// The whole's, as a [`Behavior::State`].
    type State: Default + 'static;
    /// What the whole makes.
    type Event: 'static;

    fn hear(
        &mut self,
        state: &mut Self::State,
        heard: &Self::Heard,
        ctx: &mut BehaviorCtx<'_, Self::Event>,
    );
}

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
    /// The text [`UiCommands::paste_into`] read for it.
    Pasted(&'a str),
    /// Hand over what is being typed; the edit goes on.
    Commit,
    /// End what is being typed, as a call such as
    /// [`EditableLabel::stop_editing`](crate::EditableLabel::stop_editing) asked.
    End(EditEnd),
    /// A pointer event the widget watches, wherever it lands.
    Pointer(PointerEvent),
    /// The overlay the widget is closes, unless whoever keeps it open shows it on.
    Close(OverlayClose),
}

impl WidgetInput<'_> {
    /// Whether a disabled widget still gets it, as it ends what the widget began while it was not.
    pub(crate) const fn ends(&self) -> bool {
        match self {
            Self::Hover(on) | Self::Focus(on) => !*on,
            Self::Drag(_, drag) => drag.ended(),
            Self::Release(_) | Self::Close(_) => true,
            _ => false,
        }
    }
}
