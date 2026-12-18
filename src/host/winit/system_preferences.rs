//! The system's settings palantir follows, as a [`SystemPreferences`], from the platform's
//! [`SystemWatch`], whose first report is the first read. Refused: winit's `ThemeChanged`, silent
//! on X11 and Wayland and on macOS while a window's appearance is pinned; the `mundy` crate, which
//! reads no power state, so a second watch stood beside it, and held zbus at an old version;
//! `dark-light`, which reads the scheme alone and polls macOS. Facts and sources:
//! `.notes/research/2026-10-31-system-preferences.md`.

use std::sync::mpsc;
use std::time::Duration;

use crate::host::system_preferences::SystemPreferences;
use crate::host::winit::platform::{self, SystemWatch};
use crate::primitives::reduction::{Reduction, Reductions};
use crate::theme::color_scheme::ColorScheme;

/// How long the host waits at startup for the first read, before it opens a window in the
/// fallback and lets a later report correct it. A read measured 20 ms cold and 1 ms warm on a
/// Linux desktop through the Settings portal
/// (`.notes/research/2026-10-31-system-preferences.md`); five cold reads bound a portal that is
/// still starting, so a launch waits no longer.
const FIRST_READ_TIMEOUT: Duration = Duration::from_millis(100);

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

/// The winit host's following of the system's settings, and of its memory pressure, which the same
/// watch tells of: the platform's watch, which stops when this drops, and the settings as its last
/// reports left them, which each report updates in its own part. Refused: the watch sending a whole
/// [`SystemPreferences`], as the two parts come apart, on macOS from two threads, and each would
/// undo the other's last report.
#[derive(Debug)]
pub(super) struct SystemFollow {
    held: SystemPreferences,
    _watch: SystemWatch,
}

/// What a watch started through [`started`] gave first, and the watch.
#[derive(Debug)]
struct Started<W> {
    held: SystemPreferences,
    watch: W,
}

impl SystemFollow {
    /// Follow the settings; `send` runs with each report, the first included, on the thread it
    /// comes on, and `on_low_memory` at each warning of low memory. It waits at most
    /// [`FIRST_READ_TIMEOUT`] for the desktop's first report. On the main thread, as AppKit asks.
    pub(super) fn start(
        send: impl Fn(SystemReport) + Clone + Send + Sync + 'static,
        on_low_memory: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let power = send.clone();
        let Started { held, watch } = started(FIRST_READ_TIMEOUT, send, |on_desktop| {
            SystemWatch::follow(
                on_desktop,
                move |mode| power(SystemReport::PowerSaver(mode)),
                on_low_memory,
            )
        });
        Self {
            held,
            _watch: watch,
        }
    }

    /// The settings the last report left.
    pub(super) const fn held(&self) -> SystemPreferences {
        self.held
    }

    /// The settings once `report` replaces its part.
    pub(super) fn fold(&mut self, report: SystemReport) -> SystemPreferences {
        self.held = folded(self.held, report);
        self.held
    }
}

/// Start a watch through `follow`, whose desktop reports go to `send`, and wait at most `timeout`
/// for the first. A watch that drops its closure without one, as with no session bus, ends the
/// wait at once.
fn started<W>(
    timeout: Duration,
    send: impl Fn(SystemReport) + Send + Sync + 'static,
    follow: impl FnOnce(Box<dyn Fn(DesktopSettings) + Send + Sync>) -> W,
) -> Started<W> {
    let (first, read) = mpsc::sync_channel(1);
    let watch = follow(Box::new(move |settings| {
        // Full or closed past the first, which is all the start waits for.
        first.try_send(settings).ok();
        send(SystemReport::Desktop(settings));
    }));
    let settings = read.recv_timeout(timeout).unwrap_or_default();
    Started {
        held: folded(SystemPreferences::NONE, SystemReport::Desktop(settings)),
        watch,
    }
}

/// `held` with `report`'s part replaced and the other part kept. No scheme reports none, so
/// `System` shows the dark fallback: a failed read gives none too, as for a Linux portal that fails
/// while the host runs, which must not turn the app light. Cost: GNOME states no preference for its
/// own Light setting, so GNOME's light users see dark until they pick Light. A double-click time of
/// zero, or none, is the platform's fallback.
fn folded(held: SystemPreferences, report: SystemReport) -> SystemPreferences {
    match report {
        SystemReport::Desktop(settings) => SystemPreferences {
            color_scheme: settings.color_scheme,
            double_click: settings
                .double_click
                .filter(|window| !window.is_zero())
                .or(platform::DOUBLE_CLICK_FALLBACK),
            reductions: Reductions {
                transparency: settings.transparency,
                motion: settings.motion,
                power: held.reductions.power,
            },
        },
        SystemReport::PowerSaver(power) => SystemPreferences {
            reductions: Reductions {
                power,
                ..held.reductions
            },
            ..held
        },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use crate::host::system_preferences::SystemPreferences;
    use crate::host::winit::system_preferences::{DesktopSettings, Started, SystemReport};
    use crate::host::winit::{platform, system_preferences};
    use crate::primitives::reduction::{Reduction, Reductions};
    use crate::theme::color_scheme::ColorScheme;

    const LIGHT: DesktopSettings = DesktopSettings {
        color_scheme: Some(ColorScheme::Light),
        double_click: Some(Duration::from_millis(250)),
        motion: Reduction::Reduced,
        transparency: Reduction::Unreduced,
    };

    /// Each report replaces its own part and keeps the other's: the desktop's settings, light and
    /// less motion, leave the power-saver mode on, and the mode's report then leaves them as they
    /// were. Less transparency alone is its own part of the reductions.
    #[test]
    fn each_report_replaces_its_own_part() {
        let saving = SystemPreferences {
            reductions: Reductions {
                power: Reduction::Reduced,
                ..Reductions::NONE
            },
            ..SystemPreferences::NONE
        };
        let light = system_preferences::folded(saving, SystemReport::Desktop(LIGHT));
        assert_eq!(
            light,
            SystemPreferences {
                color_scheme: Some(ColorScheme::Light),
                double_click: Some(Duration::from_millis(250)),
                reductions: Reductions {
                    transparency: Reduction::Unreduced,
                    motion: Reduction::Reduced,
                    power: Reduction::Reduced,
                },
            }
        );
        assert_eq!(
            system_preferences::folded(light, SystemReport::PowerSaver(Reduction::Unreduced)),
            SystemPreferences {
                reductions: Reductions {
                    power: Reduction::Unreduced,
                    ..light.reductions
                },
                ..light
            }
        );
        let opaque = DesktopSettings {
            transparency: Reduction::Reduced,
            ..DesktopSettings::default()
        };
        assert_eq!(
            system_preferences::folded(light, SystemReport::Desktop(opaque)).reductions,
            Reductions {
                transparency: Reduction::Reduced,
                motion: Reduction::Unreduced,
                power: Reduction::Reduced,
            }
        );
    }

    /// A zero or missing double-click time falls back to the platform's.
    #[test]
    fn no_double_click_time_is_the_platforms_fallback() {
        for double_click in [None, Some(Duration::ZERO)] {
            let settings = DesktopSettings {
                double_click,
                ..LIGHT
            };
            let held = system_preferences::folded(
                SystemPreferences::NONE,
                SystemReport::Desktop(settings),
            );
            assert_eq!(held.double_click, platform::DOUBLE_CLICK_FALLBACK);
            assert_eq!(held.color_scheme, Some(ColorScheme::Light));
        }
    }

    /// A start holds the first report, though more came since, and passes every one on. One whose
    /// watch ends without a report holds the fallback with no wait, and one whose watch stays
    /// silent holds it once the timeout passes.
    #[test]
    fn a_start_waits_for_the_first_report() {
        // Far over any stall of the machine, so an end before it is no timeout.
        let long = Duration::from_secs(60);
        let short = Duration::from_millis(10);
        let unread = SystemPreferences {
            double_click: platform::DOUBLE_CLICK_FALLBACK,
            ..SystemPreferences::NONE
        };
        let (sent, reports) = mpsc::channel();
        let dark = DesktopSettings {
            color_scheme: Some(ColorScheme::Dark),
            ..LIGHT
        };
        let Started { held, watch } = system_preferences::started(
            long,
            move |report| sent.send(report).unwrap(),
            |on_desktop| {
                on_desktop(LIGHT);
                on_desktop(dark);
                on_desktop
            },
        );
        assert_eq!(
            held,
            system_preferences::folded(SystemPreferences::NONE, SystemReport::Desktop(LIGHT))
        );
        watch(LIGHT);
        for want in [LIGHT, dark, LIGHT] {
            let SystemReport::Desktop(got) = reports.recv().unwrap() else {
                panic!("the watch reports the desktop's settings alone");
            };
            assert_eq!(got, want);
        }

        let before = Instant::now();
        let ended = system_preferences::started(long, |_| {}, drop);
        assert_eq!(ended.held, unread);
        assert!(before.elapsed() < long);

        let before = Instant::now();
        let silent = system_preferences::started(short, |_| {}, |on_desktop| on_desktop);
        assert_eq!(silent.held, unread);
        assert!(before.elapsed() >= short);
    }
}
