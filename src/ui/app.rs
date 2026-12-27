//! The per-window, per-frame hook a host calls, in `ui` beside the frame cycle that calls it, as
//! winit's `ApplicationHandler` sits beside its event loop. Refused: a top-level `app` module for
//! the contract alone, which made a cycle with `ui`.

use crate::ui::Ui;
use crate::ui::frame::Frame;
use std::convert::Infallible;
use std::marker::PhantomData;

/// Application lifecycle driven by a host for each window that records.
///
/// Refused: retained handlers (`on_click` closures or messages, as in iced, GPUI and Flutter):
/// they allocate per frame and add a second way for each widget. An id and [`crate::widget::Recorder::response_for`]
/// give the same order, as egui's `read_response` does.
///
/// Every window records from the one app, so the host records each other shown window after one
/// does: a value one window edits shows in all of them, with no wake to send. A hidden window
/// records when it shows again. A frame recorded only to follow another's asks no window to
/// follow it in turn.
pub trait App {
    /// What the rows of its records give, as [`Ui`] names it.
    type Action: 'static;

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

    fn record(&mut self, frame: Frame<'_, Self::Action>) {
        self(frame.keep());
    }
}

/// A closure as the app of a window whose rows give an `A`, for the hosts that step one frame of it.
pub(crate) struct Recorded<F, A> {
    record: F,
    actions: PhantomData<fn() -> A>,
}

impl<A, F: FnMut(&mut Ui<A>)> Recorded<F, A> {
    pub(crate) const fn new(record: F) -> Self {
        Self {
            record,
            actions: PhantomData,
        }
    }
}

impl<A: 'static, F: FnMut(&mut Ui<A>)> App for Recorded<F, A> {
    type Action = A;

    fn record(&mut self, frame: Frame<'_, A>) {
        (self.record)(frame.keep());
    }
}
