//! [`WatchEvent`]: what a platform's watch of the system tells of, its settings as
//! [`SystemReport`]s.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::host::winit::platform;
use crate::host::winit::quit_answer::QuitReply;
use palantir_core::parts::HostFacts;
use palantir_core::{ColorScheme, Reduction, Reductions};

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

impl SystemReport {
    /// `facts` with what this reports in place of its part, and the rest kept, as the two parts
    /// come apart, on macOS from two threads. No scheme is an answer, so `System` shows the dark
    /// fallback; a failed read gives none too, as for a Linux portal that fails while the host runs,
    /// which must not turn the app light. Cost: GNOME states no preference for its own Light setting,
    /// so its light users see dark until they pick Light. A double-click time of zero, or none, is
    /// the platform's fallback, and where it has none the time held.
    pub(super) fn apply(self, facts: HostFacts) -> HostFacts {
        match self {
            Self::Desktop(settings) => HostFacts {
                color_scheme: settings.color_scheme,
                double_click: settings
                    .double_click
                    .filter(|window| !window.is_zero())
                    .or(platform::DOUBLE_CLICK_FALLBACK)
                    .unwrap_or(facts.double_click),
                reductions: Reductions {
                    transparency: settings.transparency,
                    motion: settings.motion,
                    power: facts.reductions.power,
                },
                ..facts
            },
            Self::PowerSaver(power) => HostFacts {
                reductions: Reductions {
                    power,
                    ..facts.reductions
                },
                ..facts
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::host::winit::platform;
    use crate::host::winit::system_report::{DesktopSettings, SystemReport};
    use palantir_core::parts::HostFacts;
    use palantir_core::{ColorScheme, LoopPolicy, Reduction, Reductions};

    const MS_250: Duration = Duration::from_millis(250);
    const LIGHT: DesktopSettings = DesktopSettings {
        color_scheme: Some(ColorScheme::Light),
        double_click: Some(MS_250),
        motion: Reduction::Reduced,
        transparency: Reduction::Unreduced,
        wheel_lines: Some(5),
    };

    /// Each report replaces its own part and keeps the other's: the desktop's settings leave the
    /// power-saver mode on, and the mode's report leaves them as they were. Less transparency alone
    /// is its own part of the reductions. What the host's builder set stays.
    #[test]
    fn each_report_replaces_its_own_part() {
        let built = HostFacts {
            pixel_snap: false,
            loop_policy: LoopPolicy::Log,
            ..HostFacts::default()
        };
        let light = |power| HostFacts {
            color_scheme: Some(ColorScheme::Light),
            double_click: MS_250,
            reductions: Reductions {
                transparency: Reduction::Unreduced,
                motion: Reduction::Reduced,
                power,
            },
            ..built
        };
        let saving = SystemReport::PowerSaver(Reduction::Reduced).apply(built);
        let held = SystemReport::Desktop(LIGHT).apply(saving);
        assert_eq!(held, light(Reduction::Reduced));
        assert_eq!(
            SystemReport::PowerSaver(Reduction::Unreduced).apply(held),
            light(Reduction::Unreduced)
        );
        let opaque = SystemReport::Desktop(DesktopSettings {
            transparency: Reduction::Reduced,
            ..DesktopSettings::default()
        })
        .apply(held);
        assert_eq!(opaque.color_scheme, None);
        assert_eq!(
            opaque.reductions,
            Reductions {
                transparency: Reduction::Reduced,
                motion: Reduction::Unreduced,
                power: Reduction::Reduced,
            }
        );
    }

    /// A zero or missing double-click time is the platform's fallback, and the time held where the
    /// platform has none.
    #[test]
    fn no_double_click_time_is_the_platforms_fallback() {
        let held = HostFacts {
            double_click: MS_250,
            ..HostFacts::default()
        };
        for double_click in [None, Some(Duration::ZERO)] {
            let report = SystemReport::Desktop(DesktopSettings {
                double_click,
                ..LIGHT
            });
            let facts = report.apply(held);
            let want = platform::DOUBLE_CLICK_FALLBACK.unwrap_or(MS_250);
            assert_eq!(facts.double_click, want);
            assert_eq!(facts.color_scheme, Some(ColorScheme::Light));
        }
    }
}
