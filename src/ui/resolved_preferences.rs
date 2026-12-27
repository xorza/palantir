//! [`ResolvedPreferences`]: the person's preferences as a frame runs under them.

use crate::primitives::reduction::{Reduction, Reductions};
use crate::theme::color_scheme::ColorScheme;
use crate::ui::resources::app_settings::AppSettings;
use crate::ui::ui_preferences::UiPreferences;

/// The person's preferences resolved against the system's report, by [`AppSettings::resolve`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedPreferences {
    pub(crate) scheme: ColorScheme,
    /// Reduced power also reduces transparency where its preference follows the system, as
    /// Windows' Energy saver does; a pick by hand wins.
    pub(crate) reductions: Reductions,
    /// Whether value transitions run whole or snap: reduced with motion, and under reduced power
    /// where the motion preference follows the system; a pick of full motion by hand wins. Paint
    /// loops follow motion alone, and run on at the reduced frame rate.
    pub(crate) transitions: Reduction,
    /// Whether every window starts a frame at most at 30 Hz: `System` caps it under reduced power
    /// and a pick by hand wins.
    pub(crate) frame_rate: Reduction,
}

impl Default for ResolvedPreferences {
    fn default() -> Self {
        AppSettings::default().resolve(UiPreferences::default())
    }
}
