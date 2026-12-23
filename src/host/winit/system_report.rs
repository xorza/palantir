//! [`SystemReport`]: what a platform's watch of the system's settings reports.

use std::time::Duration;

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
}

/// What the platform's watch reports, on the thread a change comes on.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SystemReport {
    Desktop(DesktopSettings),
    PowerSaver(Reduction),
}
