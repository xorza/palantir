//! The handlers a widget makes on its [`Response`]: what it does with its input, that of its parts,
//! and the events they make, ahead of the record.

use crate::primitives::input::interaction::response::Response;
use crate::ui::recorder::Recorder;
use crate::ui::routing::handler::{EventHandler, Handler};
use crate::ui::routing::on::On;
use crate::ui::routing::route::{Awaited, EventSource, Taker};

/// A widget's handlers, kept until the next record. Each works on the state and the events of this
/// widget, whichever part of it the input reaches:
///
/// ```
/// # use palantir_core::{PointerButton, Response};
/// # use palantir_core::widget::{HandlerCtx, On, Recorder, WidgetInput};
/// /// A counter whose `minus` part takes one off.
/// fn count(counter: Response, ui: &mut Recorder, minus: &Response) -> Response<i32> {
///     counter
///         .making()
///         .handle(ui, On::Input(counter.id), 1, step)
///         .handle(ui, On::Input(minus.id), -1, step)
/// }
///
/// fn step(by: &mut i32, count: &mut i32, input: WidgetInput<'_>, ctx: &mut HandlerCtx<'_, i32>) {
///     if let WidgetInput::Click(PointerButton::Left, _) = input {
///         *count += *by;
///         ctx.events.push(*count);
///     }
/// }
/// ```
#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the handler, whatever becomes of the response"
)]
impl<E: 'static, R> Response<E, R> {
    /// Have `handler` take what `on` waits for, with `props`, what the widget was shown with.
    pub fn handle<P: 'static, S: Default + 'static>(
        self,
        ui: &mut Recorder,
        on: On,
        props: P,
        handler: Handler<P, S, E>,
    ) -> Self {
        let at = ui.parts.routes.handlers.hold_input(self.id, props, handler);
        ui.route(on.into(), Taker::Handler(at));
        self
    }

    /// Have `handler` take each event `part` makes, after the part's own handler and ahead of the
    /// record too, as a color picker takes a move of its hue bar. [`Self::pass_events`] gives an
    /// event on as it came.
    ///
    /// # Panics
    ///
    /// The frame of the event, where a widget takes its own events or two take each other's, as
    /// they would go around without end.
    pub fn handle_events<P: 'static, S: Default + 'static, V: 'static, Q>(
        self,
        ui: &mut Recorder,
        part: &Response<V, Q>,
        props: P,
        handler: EventHandler<P, S, V, E>,
    ) -> Self {
        let at = ui
            .parts
            .routes
            .handlers
            .hold_events(self.id, props, handler);
        ui.route(
            Awaited::Event(EventSource::of::<V>(part.id)),
            Taker::Handler(at),
        );
        self
    }

    /// Have each event `part` makes be one this widget makes, as a tabbed view gives what its strip
    /// does.
    ///
    /// # Panics
    ///
    /// As [`Self::handle_events`] does.
    pub fn pass_events<Q>(self, ui: &mut Recorder, part: &Response<E, Q>) -> Self {
        ui.route(
            Awaited::Event(EventSource::of::<E>(part.id)),
            Taker::Whole(self.id),
        );
        self
    }
}
