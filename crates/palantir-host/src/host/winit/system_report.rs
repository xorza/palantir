//! [`WatchEvent`]: what a platform's watch of the system tells of, its settings as
//! [`SystemReport`]s.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::host::winit::quit_answer::QuitReply;
use palantir_core::{ColorScheme, Reduction};

/// The settings a platform's desktop holds, every one palantir follows but the power-saver mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DesktopSettings {
    /// `None` where the desktop states no preference, or its read failed.
    pub(crate) color_scheme: Option<ColorScheme>,
    pub(crate) double_click: Option<Duration>,
    pub(crate) motion: Reduction,
    pub(crate) transparency: Reduction,
    /// The lines one wheel notch scrolls; `None` where the desktop states none or the platform reads
    /// its setting at each wheel event.
    pub(crate) wheel_lines: Option<u16>,
}

/// What the platform's watch tells of, on the thread it comes on.
#[derive(Debug)]
pub(crate) enum WatchEvent {
    Settings(SystemReport),
    /// The system warns of low memory.
    LowMemory,
    /// The system asks the app to quit, as a sign-out does: every window gets a close request,
    /// which the app may veto, and the reply takes the answer.
    QuitAsked(QuitReply),
}

/// Takes each [`WatchEvent`], from any thread the platform tells on. Shared, as on macOS the system
/// frees what each watch holds in its own time, past `SystemWatch` too; a platform whose watches run
/// in one thread lends them one. Cost: a watch could send another's event. Refused: a closure for
/// each kind of event, which an Objective-C class, never generic, has to box.
#[derive(Clone)]
pub(super) struct WatchSink(Arc<dyn Fn(WatchEvent) + Send + Sync>);

impl WatchSink {
    pub(super) fn new(send: impl Fn(WatchEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(send))
    }

    pub(super) fn send(&self, event: WatchEvent) {
        (self.0)(event);
    }
}

impl fmt::Debug for WatchSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WatchSink").finish_non_exhaustive()
    }
}

/// The settings that changed.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SystemReport {
    Desktop(DesktopSettings),
    PowerSaver(Reduction),
}
