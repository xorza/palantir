//! [`SystemPreferences`]: what the system's settings say palantir follows, as every host reports
//! them: the winit host reads them from the desktop; a headless host takes the scheme and the
//! reductions from its builder and its setters, and reports no double-click time.

use crate::primitives::reduction::Reductions;
use crate::theme::color_scheme::ColorScheme;
use std::time::Duration;

/// The system's color scheme and double-click time, each `None` where the system gives none,
/// whether it asks for less motion and less transparency, and whether its power-saver mode is on.
/// The one input of the system's settings, which every host reports through
/// [`HostCpu::report`](crate::host::host_cpu::HostCpu::report). Refused: a headless host writing each
/// setting through its own `Ui` door beside the winit host's value, two routes that drifted, the
/// double-click time reaching only one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SystemPreferences {
    pub(crate) color_scheme: Option<ColorScheme>,
    pub(crate) double_click: Option<Duration>,
    pub(crate) reductions: Reductions,
}

impl SystemPreferences {
    /// What a system that reports nothing says: no scheme, so the fallback shows, the default
    /// double-click time, full motion, transparency and power.
    pub(crate) const NONE: Self = Self {
        color_scheme: None,
        double_click: None,
        reductions: Reductions::NONE,
    };
}
