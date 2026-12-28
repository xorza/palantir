//! [`WatchEvent`]: what a platform's watch of the system tells of, its settings as
//! [`SystemReport`]s.

use std::time::Duration;

use crate::host::winit::quit_answer::QuitReply;
use crate::primitives::reduction::Reduction;
use crate::theme::color_scheme::ColorScheme;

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

/// What takes each [`WatchEvent`], from any thread the platform tells on, a copy for each of its
/// watches.
pub(super) trait WatchSink: Fn(WatchEvent) + Clone + Send + Sync + 'static {}

impl<F> WatchSink for F where F: Fn(WatchEvent) + Clone + Send + Sync + 'static {}

/// The settings that changed.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SystemReport {
    Desktop(DesktopSettings),
    PowerSaver(Reduction),
}
