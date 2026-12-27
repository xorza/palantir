//! The per-window, per-frame hook a host calls, in `ui` beside the frame cycle that calls it, as
//! winit's `ApplicationHandler` sits beside its event loop. Refused: a top-level `app` module for
//! the contract alone, which made a cycle with `ui`.

use crate::ui::Ui;
use crate::ui::commands::Commands;
use crate::ui::frame::Frame;
use crate::ui::window::Window;
use std::convert::Infallible;
use std::vec;

/// An app, whose hooks a host runs for each window that records: [`Self::update`] writes the app and
/// reads the window, then [`Self::record`] shows it.
///
/// Every window records from the one app, so the host records each other shown window after one
/// does: a value one window edits shows in all of them, with no wake to send. A hidden window
/// records when it shows again. A frame recorded only to follow another's asks no window to
/// follow it in turn.
pub trait App {
    /// What the rows of its records give, as [`Ui`] names it.
    type Action: 'static;

    /// Take what the person did in `window` since its last frame, each edge as the action its
    /// [row](crate::Response#impl-Response<E>) gave for it, in the order it came, and change the
    /// app by it. The window reads as its last frame left it, with what its widgets made of their
    /// own input; what is wanted of it is asked for with `commands`.
    ///
    /// Runs ahead of the record in each frame that may have one, with an empty list too: a worker's
    /// result, or what the host handed over, is taken here, and an app sets up here ahead of its
    /// first record. Runs again in the same frame over what its commands brought back, 8 times at
    /// most. As iced's `update(&mut State, Message) -> Task`
    /// ([`application.rs`](https://github.com/iced-rs/iced/blob/master/src/application.rs)).
    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Self::Action>,
        commands: &mut Commands<Self::Action>,
    );

    /// Build the UI of the window `frame` is for ([`Window::token`](crate::Window::token)), whose
    /// settings [open](Frame::begin) it. Runs once per [`RecordPass`](crate::RecordPass); work that
    /// must not replay reads [`Recorder::record_pass`](crate::widget::Recorder::record_pass) first.
    fn record(&mut self, frame: Frame<'_, Self::Action>);

    /// Whether work the app waits on runs off the frame and will [wake](crate::Waker) the window
    /// when it lands: true until a frame has taken the work's result in, not until the work ends,
    /// or a settle may end on a frame that lacks it. A settle waits it out, and an app that asks for
    /// each frame meanwhile has no idle loop ([`LoopPolicy`](crate::LoopPolicy)). Read after a
    /// frame. Default `false`.
    fn is_busy(&self) -> bool {
        false
    }
}

/// A closure is the app of a host with one window: it records every window it is asked for, under
/// the settings the window holds: the stock ones, or what a [`Harness`](crate::Harness) or an
/// [`OffscreenHost`](crate::OffscreenHost) [edits](crate::Harness::edit_settings).
impl<F: FnMut(&mut Ui<Infallible>)> App for F {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Self::Action>) {
        self(frame.keep());
    }
}

/// A closure as the app of a window whose rows give an `A`, for the hosts that step one frame of it.
/// Its `update` keeps the actions for the caller.
pub(crate) struct Recorded<F, A> {
    record: F,
    pub(crate) actions: Vec<A>,
}

impl<A, F: FnMut(&mut Ui<A>)> Recorded<F, A> {
    pub(crate) const fn new(record: F, actions: Vec<A>) -> Self {
        Self { record, actions }
    }
}

impl<A: 'static, F: FnMut(&mut Ui<A>)> App for Recorded<F, A> {
    type Action = A;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, A>, _: &mut Commands<A>) {
        self.actions.extend(actions);
    }

    fn record(&mut self, frame: Frame<'_, A>) {
        (self.record)(frame.keep());
    }
}
