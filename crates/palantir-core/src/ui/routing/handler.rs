//! [`Handler`]: what a widget does with its input, ahead of the record.

use crate::ui::commands::UiCommands;
use crate::ui::routing::widget_input::WidgetInput;
use crate::ui::window::Window;

/// What takes a widget's input: a fn, most often a method of `P`, what the widget was shown with,
/// as a slider's range, step and value. It works on the widget's state `S` and answers with events
/// `E`, and moves `P` on, so two keys in one frame add up.
pub type Handler<P, S, E> = fn(&mut P, &mut S, WidgetInput<'_>, &mut HandlerCtx<'_, E>);

/// [`Handler`] of the events `V` a part of the widget makes, in place of input
/// ([`Response::handle_events`](crate::Response::handle_events)).
pub type EventHandler<P, S, V, E> = fn(&mut P, &mut S, &V, &mut HandlerCtx<'_, E>);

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
