//! [`HostHandle`]: the cross-thread channel into a running [`WinitHost`](super::WinitHost), which
//! sends it [`UserEvent`]s.

use std::fmt;
use std::sync::Arc;
#[cfg(test)]
use std::sync::mpsc;

use winit::event_loop::EventLoopProxy;

use crate::host::winit::error::HostHandleError;
use crate::host::winit::frame_log::{FrameLog, LoggedFrame, SentEvent};
use crate::host::winit::remote::Remote;
use crate::host::winit::remote::log_entry::LogEntry;
use crate::host::winit::remote::remote_end::RemoteEnd;
use crate::host::winit::user_event::{CountedEvent, UserEvent};
use crate::host::winit::wake_latch::WakeLatch;
use palantir_core::parts::waker;
use palantir_core::{Waker, WindowToken};

/// Thread-safe, cheaply `Clone` handle to a running [`WinitHost<T>`](super::WinitHost); obtain
/// one via [`WinitHost::handle`](super::WinitHost::handle) before `run`.
pub struct HostHandle<T: 'static> {
    pub(super) sender: EventSender<T>,
    pub(super) frame_log: Arc<FrameLog>,
}

/// Where a handle's events go: the event loop, or in this crate's tests a channel a loop of
/// their own serves.
pub(super) enum EventSender<T: 'static> {
    Proxy(EventLoopProxy<UserEvent<T>>),
    #[cfg(test)]
    Channel(mpsc::Sender<UserEvent<T>>),
}

impl<T: 'static> EventSender<T> {
    pub(super) fn send(&self, event: UserEvent<T>) -> Result<(), HostHandleError> {
        match self {
            Self::Proxy(proxy) => proxy.send_event(event).map_err(|_| HostHandleError),
            #[cfg(test)]
            Self::Channel(sender) => sender.send(event).map_err(|_| HostHandleError),
        }
    }
}

// Hand-written to avoid a spurious `T: Clone`/`T: Debug` bound; the handle stores no `T`.
impl<T: 'static> Clone for HostHandle<T> {
    fn clone(&self) -> Self {
        let sender = match &self.sender {
            EventSender::Proxy(proxy) => EventSender::Proxy(proxy.clone()),
            #[cfg(test)]
            EventSender::Channel(sender) => EventSender::Channel(sender.clone()),
        };
        Self {
            sender,
            frame_log: Arc::clone(&self.frame_log),
        }
    }
}

impl<T: 'static> fmt::Debug for HostHandle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostHandle").finish_non_exhaustive()
    }
}

impl<T: 'static> HostHandle<T> {
    /// Requests one frame of `window`, behind the window's [`Waker`], unless `latch` holds one
    /// in flight. Lock-free; dropped silently if the loop or window is gone.
    pub(crate) fn request_repaint(&self, window: WindowToken, latch: &WakeLatch) {
        if latch.raise() {
            self.send(UserEvent::Repaint(window, latch.clone())).ok();
        }
    }

    /// Have `window` run `event` before its next frame, whose summary names it as
    /// [`last_sent`](crate::host::winit::frame_summary::FrameSummary::last_sent); dropped silently
    /// where the window is gone. `None` for a window that is not open.
    pub(super) fn send_counted(
        &self,
        window: WindowToken,
        event: CountedEvent<T>,
    ) -> Result<Option<SentEvent>, HostHandleError> {
        self.frame_log.send_counted(window, &self.sender, event)
    }

    /// The window side of the remotes of `window`, which opens now and reads as open while this lives.
    pub(super) fn open_remote_end(&self, window: WindowToken) -> RemoteEnd {
        RemoteEnd::new(LogEntry::open(Arc::clone(&self.frame_log), window))
    }

    /// The last frame `window` ran,
    /// [`FrameSummary::AT_OPEN`](crate::host::winit::frame_summary::FrameSummary::AT_OPEN) until it
    /// runs one, with the opening that ran it; `None` when it is not open. A window skips its
    /// frames while hidden, so its summary holds still.
    pub(crate) fn last_frame(&self, window: WindowToken) -> Option<LoggedFrame> {
        self.frame_log.get(window)
    }

    /// Whether `window` opened and has not closed, its first frame still to come included; `false`
    /// once the loop ends.
    pub fn is_open(&self, window: WindowToken) -> bool {
        self.last_frame(window).is_some()
    }

    /// Whether `window` is minimized or occluded, which holds its frames until it shows; `false`
    /// once it closes and once the loop ends.
    pub fn is_hidden(&self, window: WindowToken) -> bool {
        self.frame_log.is_hidden(window)
    }

    /// A handle that asks `window` for a frame from any thread, as
    /// [`Window::waker`](palantir_core::Window::waker) gives one.
    pub fn waker(&self, window: WindowToken) -> Waker {
        let handle = self.clone();
        let latch = WakeLatch::default();
        waker::new(move || handle.request_repaint(window, &latch))
    }

    /// Schedules `f` on the main thread with `&mut` the app before the next frame, and repaints
    /// every window after it.
    ///
    /// # Errors
    ///
    /// [`HostHandleError`] when the event loop has exited; `f` is dropped unrun. This is the only
    /// method that reports delivery, as the only one whose loss discards a state mutation.
    pub fn run_on_main(
        &self,
        f: impl FnOnce(&mut T) + Send + 'static,
    ) -> Result<(), HostHandleError> {
        self.send(UserEvent::RunOnMain(Box::new(f)))
    }

    /// Asks the host to close every window and then end the event loop; the current frame
    /// finishes. The windows leave the screen before the app drops.
    pub fn quit(&self) {
        self.send(UserEvent::Quit).ok();
    }

    /// The window `window` of this host, played and read from this thread.
    pub fn remote(&self, window: WindowToken) -> Remote<T> {
        Remote::new(self.clone(), window)
    }

    pub(crate) fn send(&self, event: UserEvent<T>) -> Result<(), HostHandleError> {
        self.sender.send(event)
    }
}
