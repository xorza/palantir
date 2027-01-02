//! [`UserEvent`]: what a [`HostHandle`](crate::HostHandle) sends a running
//! [`WinitHost`](crate::WinitHost)'s event loop, and the tasks it carries.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;

use crate::driver::error::PlayError;
use crate::host::winit::owned_input_event::OwnedInputEvent;
use crate::host::winit::system_report::WatchEvent;
use crate::host::winit::wake_latch::WakeLatch;
use palantir_core::{Rect, Screenshot, ShownFrame, UiCommands, Window, WindowToken};

/// A main-thread closure scheduled via [`HostHandle::run_on_main`](crate::HostHandle::run_on_main).
pub(super) type MainTask<T> = Box<dyn FnOnce(&mut T) + Send>;

/// Events delivered through [`HostHandle`](crate::HostHandle) to the event loop. Generic over `T`
/// so [`Self::RunOnMain`] carries a typed closure. A window opens and closes by a frame's update
/// ([`UiCommands::open_window`](palantir_core::UiCommands::open_window)), so a background thread
/// wanting a window pokes a `Repaint`.
pub(crate) enum UserEvent<T> {
    /// Wakes the loop for one redraw of the named window; one in flight a window, which the
    /// latch holds.
    Repaint(WindowToken, WakeLatch),
    /// An event a [`Remote`](crate::Remote) waits for a frame after, under its number in the order
    /// sent; dropped when the window is gone.
    Counted(WindowToken, u64, CountedEvent<T>),
    /// Runs a closure on the main thread with `&mut` the app, then every window follows what it
    /// changed.
    RunOnMain(MainTask<T>),
    /// Runs a closure with the app and the named window's `Ui` between two of its frames, and runs
    /// no frame; dropped unrun when the window is gone.
    Read(WindowToken, ReadTask<T>),
    /// Asks the named window for a screenshot, which its frame hands back when it lands.
    Shot(WindowToken, ShotAsk),
    /// The watch of the system, whole. Refused: a variant for each of its events, a second list of
    /// them to keep in step.
    Watch(WatchEvent),
    /// The app quits: every window closes, unasked.
    Quit,
}

/// What [`UserEvent::Counted`] has its window do.
pub(crate) enum CountedEvent<T> {
    /// Input, delivered as the window's OS input is.
    Input(OwnedInputEvent),
    /// Runs a closure as an update of the app between two frames, then runs a frame.
    Query(QueryTask<T>),
    /// Loses the host's device between two frames, then runs a frame, which opens a new one.
    LoseDevice(Asked<()>),
}

impl<T> fmt::Debug for CountedEvent<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(event) => f.debug_tuple("Input").field(event).finish(),
            Self::Query(_) => f.write_str("Query(..)"),
            Self::LoseDevice(_) => f.write_str("LoseDevice(..)"),
        }
    }
}

impl<T> fmt::Debug for UserEvent<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repaint(token, _) => f
                .debug_tuple("Repaint")
                .field(token)
                .finish_non_exhaustive(),
            Self::Counted(token, number, event) => f
                .debug_tuple("Counted")
                .field(token)
                .field(number)
                .field(event)
                .finish(),
            Self::RunOnMain(_) => f.write_str("RunOnMain(..)"),
            Self::Read(token, _) => f.debug_tuple("Read").field(token).finish_non_exhaustive(),
            Self::Shot(token, ask) => f.debug_tuple("Shot").field(token).field(ask).finish(),
            Self::Watch(event) => f.debug_tuple("Watch").field(event).finish(),
            Self::Quit => f.write_str("Quit"),
        }
    }
}

/// A closure the event loop runs between two frames of one window, as an update of the app.
pub(crate) type QueryTask<T> = Box<dyn FnOnce(&mut T, &Window, &mut UiCommands) + Send>;

/// A closure the event loop runs between two frames of one window, which changes nothing and asks no
/// frame.
pub(crate) type ReadTask<T> = Box<dyn FnOnce(&T, ShownFrame<'_>) + Send>;

/// A screenshot a remote asked of a window, and where its image goes.
#[derive(Debug)]
pub(crate) struct ShotAsk {
    pub(super) region: Option<Rect>,
    pub(super) asked: Asked<Result<Screenshot, PlayError>>,
}

/// An answer a task owes the remote that sent it, unless that remote gave up waiting.
#[derive(Debug)]
pub(crate) struct Asked<R> {
    pub(super) reply: SyncSender<R>,
    /// Read before `f` runs: a channel tells its sender the receiver left only through a send,
    /// which comes after `f`.
    pub(super) given_up: Arc<AtomicBool>,
}

impl<R> Asked<R> {
    pub(super) fn answer(self, f: impl FnOnce() -> R) {
        if !self.is_given_up() {
            self.reply.send(f()).ok();
        }
    }

    pub(super) fn is_given_up(&self) -> bool {
        self.given_up.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use crate::host::winit::quit_answer::QuitReply;
    use crate::host::winit::system_report::WatchEvent;
    use crate::host::winit::user_event::{CountedEvent, UserEvent};
    use crate::host::winit::wake_latch::WakeLatch;
    use palantir_core::{InputEvent, WindowToken};

    #[test]
    fn user_event_debug_formats_every_variant_without_an_app_bound() {
        let repaint: UserEvent<()> = UserEvent::Repaint(WindowToken(7), WakeLatch::default());
        let task = UserEvent::RunOnMain(Box::new(|(): &mut ()| {}));
        let asked: UserEvent<()> = UserEvent::Watch(WatchEvent::QuitAsked(QuitReply::new(|_| {})));
        let quit: UserEvent<()> = UserEvent::Quit;
        let typed = CountedEvent::Input(InputEvent::ImeCommit("ok").into());
        let input: UserEvent<()> = UserEvent::Counted(WindowToken(2), 5, typed);

        assert_eq!(format!("{repaint:?}"), "Repaint(WindowToken(7), ..)");
        assert_eq!(format!("{task:?}"), "RunOnMain(..)");
        assert_eq!(format!("{asked:?}"), "Watch(QuitAsked(QuitReply { .. }))");
        assert_eq!(format!("{quit:?}"), "Quit");
        assert_eq!(
            format!("{input:?}"),
            r#"Counted(WindowToken(2), 5, Input(OwnedInputEvent { event: ImeCommit(""), text: "ok" }))"#
        );
    }
}
