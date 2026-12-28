//! [`Handler`]: what a widget does with its input, ahead of the record.

use crate::ui::commands::UiCommands;
use crate::ui::widget_input::WidgetInput;
use crate::ui::window::Window;

/// What takes a widget's input: a name for each closure or fn over the widget's state `S`, the
/// input, and what to answer with, events `E` among it. Nothing implements it by hand.
pub trait Handler<S, E>: FnMut(&mut S, WidgetInput<'_>, &mut HandlerCtx<'_, E>) + 'static {}

impl<S, E, F> Handler<S, E> for F where
    F: FnMut(&mut S, WidgetInput<'_>, &mut HandlerCtx<'_, E>) + 'static
{
}

/// [`Handler`] of the events `P` a part of the widget makes, in place of input.
pub(crate) trait EventHandler<S, P, E>:
    FnMut(&mut S, &P, &mut HandlerCtx<'_, E>) + 'static
{
}

impl<S, P, E, F> EventHandler<S, P, E> for F where
    F: FnMut(&mut S, &P, &mut HandlerCtx<'_, E>) + 'static
{
}

/// What a handler of a widget works with beside the widget's state and the edge. The fields are
/// public so a handler borrows them apart.
#[derive(Debug)]
pub struct HandlerCtx<'a, E> {
    /// The layout of the last frame, and the input up to this edge.
    pub window: &'a Window,
    /// What the handler asks for, carried out in order once the app's rows for the edge and the
    /// events ran, ahead of the next edge.
    pub commands: &'a mut UiCommands,
    /// What it hands the app, in order.
    pub events: &'a mut Vec<E>,
}
