//! The per-window, per-frame hook a host calls, in `ui` beside the frame cycle that calls it, as
//! winit's `ApplicationHandler` sits beside its event loop. Refused: a top-level `app` module for
//! the contract alone, which made a cycle with `ui`.

use std::vec;

use crate::ui::commands::Commands;
use crate::ui::frame::Frame;
use crate::ui::window::Window;

/// An app, whose hooks a host runs for each window that records: [`Self::update`] writes the app and
/// reads the window, then [`Self::record`] shows it.
///
/// Every window records from the one app, so the host records each other shown window after one
/// does: a value one window edits shows in all of them, with no wake to send. A hidden window
/// records when it shows again. A frame recorded only to follow another's asks no window to
/// follow it in turn.
pub trait App {
    /// What the rows of its records give, as [`Ui`](crate::Ui) names it.
    type Action: 'static;

    /// Take what the person did in `window` since its last frame, each edge as the action its
    /// [row](crate::Response#impl-Response<E,+R>) gave for it, in the order it came, and change the
    /// app by it. The window reads as its last frame left it, with what its widgets made of their
    /// own input; what is wanted of it is asked for with `commands`.
    ///
    /// Runs ahead of the record in each frame that may have one, with an empty list too: a worker's
    /// result, or what the host handed over, is taken here, and an app sets up here ahead of its
    /// first record. Work off the frame brings its result here by a [wake](crate::Waker): the
    /// window sleeps until then, and asks nothing of the app. Runs again in the same frame over
    /// what its commands brought back, 8 times at most. As iced's `update(&mut State, Message) ->
    /// Task` ([`application.rs`](https://github.com/iced-rs/iced/blob/master/src/application.rs)).
    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Self::Action>,
        commands: &mut Commands<Self::Action>,
    );

    /// Show the app in the window `frame` is for ([`Window::token`](crate::Window::token)), whose
    /// settings [open](Frame::begin) it. It reads the app and writes the window: a frame whose
    /// layout left a read of this one untrue runs it once more, and a cold window's first frame
    /// ahead of its own, so nothing but the frame may come of it. As iced's `view(&State)`
    /// ([`application.rs`](https://github.com/iced-rs/iced/blob/master/src/application.rs)).
    /// Refused: `&mut self`, as GPUI's `render`, with which a second record changes the app twice.
    fn record(&self, frame: Frame<'_, Self::Action>);
}
