//! [`Came`]: what a route hands its taker.

use std::any::Any;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::click::Click;
use crate::primitives::input::interaction::drag::Drag;
use crate::primitives::input::interaction::scroll_input::ScrollInput;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::PointerEvent;
use crate::ui::routing::handler_store::EventAt;
use crate::ui::routing::route::EventSource;
use crate::ui::routing::widget_input::WidgetInput;

/// What a taker reads.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Came<'a> {
    Input(WidgetInput<'a>),
    /// A key came up, a close was asked: no more than that.
    Bare,
    /// What a widget made: the one value here whose type palantir cannot name, as an app picks the
    /// `T` of an [`Edit`](crate::Edit) and the event of a widget of its own.
    Event(&'a dyn Any),
}

/// A [`Came`] on its way. An event stays in the store of the handler that made it, which the next
/// handler has to borrow to run.
#[derive(Clone, Copy, Debug)]
pub(super) enum Given<'a> {
    Input(WidgetInput<'a>),
    Bare,
    Event(EventAt),
}

/// What came, as the kind the taker's route waits for.
///
/// # Panics
///
/// Each, where it is of another kind: the route and its taker disagree.
impl<'a> Came<'a> {
    pub(super) fn input(self) -> WidgetInput<'a> {
        match self {
            Self::Input(input) => input,
            Self::Bare | Self::Event(_) => self.is_not("input"),
        }
    }

    /// Of a press or a click.
    pub(crate) fn click(self) -> Click {
        match self {
            Self::Input(WidgetInput::Press(_, click) | WidgetInput::Click(_, click)) => click,
            _ => self.is_not("a click"),
        }
    }

    pub(crate) fn drag(self) -> Drag {
        match self {
            Self::Input(WidgetInput::Drag(_, drag)) => drag,
            _ => self.is_not("a drag"),
        }
    }

    pub(crate) fn scroll(self) -> ScrollInput {
        match self {
            Self::Input(WidgetInput::Scroll(scroll)) => scroll,
            _ => self.is_not("a scroll"),
        }
    }

    /// Whether the hover or the focus came, or went.
    pub(crate) fn is_on(self) -> bool {
        match self {
            Self::Input(WidgetInput::Hover(on) | WidgetInput::Focus(on)) => on,
            _ => self.is_not("a hover or a focus"),
        }
    }

    pub(crate) fn key(self) -> KeyPress {
        match self {
            Self::Input(WidgetInput::Key(press)) => *press,
            _ => self.is_not("a key"),
        }
    }

    pub(crate) fn pointer(self) -> PointerEvent {
        match self {
            Self::Input(WidgetInput::Pointer(event)) => event,
            _ => self.is_not("a pointer event"),
        }
    }

    pub(crate) fn event<E: 'static>(self) -> &'a E {
        match self {
            Self::Event(event) => event
                .downcast_ref()
                .expect("a route hands over the type it waits for"),
            Self::Input(_) | Self::Bare => self.is_not("an event"),
        }
    }

    /// The routes that wait for the event as one `widget` makes.
    pub(super) fn source(self, widget: WidgetId) -> EventSource {
        match self {
            Self::Event(event) => EventSource {
                widget,
                event: event.type_id(),
            },
            Self::Input(_) | Self::Bare => self.is_not("an event"),
        }
    }

    #[cold]
    fn is_not(self, wanted: &str) -> ! {
        panic!("a route hands over what it waits for, {wanted}, not {self:?}")
    }
}
