//! [`SystemFollow`]: the system's settings palantir follows, as a [`SystemPreferences`], from the
//! platform's [`SystemWatch`], whose first report is the first read. Refused: winit's
//! `ThemeChanged`, silent on X11 and Wayland and on macOS while a window's appearance is pinned;
//! the `mundy` crate, which reads no power state, so a second watch stood beside it, and held zbus
//! at an old version; `dark-light`, which reads the scheme alone and polls macOS. Facts and
//! sources: `docs/research/2026-10-31-system-preferences.md`.

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use crate::host::system_preferences::SystemPreferences;
use crate::host::winit::platform::{self, SystemWatch};
use crate::host::winit::system_report::{DesktopSettings, SystemReport, WatchEvent};
use crate::primitives::reduction::Reductions;

/// How long the host waits at startup for the first read before it opens a window in the
/// fallback and lets a later report correct it. A read measured 20 ms cold and 1 ms warm on a
/// Linux desktop through the Settings portal (`docs/research/2026-10-31-system-preferences.md`);
/// five cold reads bound a portal that is still starting.
const FIRST_READ_TIMEOUT: Duration = Duration::from_millis(100);

/// The winit host's following of the system's settings, and of the memory pressure and the requests
/// to quit, which the same watch tells of: the platform's watch, which stops when this drops, and
/// the settings as its last reports left them, each report updating its own part. Refused: the
/// watch sending a whole [`SystemPreferences`], as the two parts come apart, on macOS from two
/// threads, and each would undo the other's last report.
#[derive(Debug)]
pub(super) struct SystemFollow {
    followed: Followed,
    _watch: SystemWatch,
}

/// What the reports so far state.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Followed {
    preferences: SystemPreferences,
    /// The lines a wheel notch scrolls. Apart from what every host reports, as only this one
    /// translates a wheel.
    wheel_lines: Option<u16>,
}

impl SystemFollow {
    /// Follow the system; `send` runs with each event, the first report included, on the thread it
    /// comes on. Waits at most [`FIRST_READ_TIMEOUT`] for the desktop's first report. On the main
    /// thread and in the running event loop, as AppKit asks.
    pub(super) fn start(send: impl Fn(WatchEvent) + Clone + Send + Sync + 'static) -> Self {
        let (send, first) = tapped(send);
        let watch = SystemWatch::follow(send);
        let settings = first_read(&first, FIRST_READ_TIMEOUT);
        Self {
            followed: Followed::NONE.folded(SystemReport::Desktop(settings)),
            _watch: watch,
        }
    }

    pub(super) const fn held(&self) -> SystemPreferences {
        self.followed.preferences
    }

    pub(super) const fn wheel_lines(&self) -> Option<u16> {
        self.followed.wheel_lines
    }

    /// The settings once `report` replaces its part.
    pub(super) fn fold(&mut self, report: SystemReport) -> SystemPreferences {
        self.followed = self.followed.folded(report);
        self.followed.preferences
    }
}

/// `send`, and the desktop's first report that went through it.
fn tapped(
    send: impl Fn(WatchEvent) + Clone + Send + Sync + 'static,
) -> (
    impl Fn(WatchEvent) + Clone + Send + Sync + 'static,
    Receiver<DesktopSettings>,
) {
    let (first, read) = mpsc::sync_channel(1);
    let tapped = move |event: WatchEvent| {
        if let WatchEvent::Settings(SystemReport::Desktop(settings)) = event {
            // Full or closed past the first, which is all the start waits for.
            first.try_send(settings).ok();
        }
        send(event);
    };
    (tapped, read)
}

/// The settings by the first report in `first`, waiting at most `timeout` for it; none where every
/// sender dropped without one, at once.
fn first_read(first: &Receiver<DesktopSettings>, timeout: Duration) -> DesktopSettings {
    first.recv_timeout(timeout).unwrap_or_default()
}

impl Followed {
    const NONE: Self = Self {
        preferences: SystemPreferences::NONE,
        wheel_lines: None,
    };

    /// These with `report`'s part replaced and the other part kept. No scheme reports none, so
    /// `System` shows the dark fallback; a failed read gives none too, as for a Linux portal that
    /// fails while the host runs, which must not turn the app light. Cost: GNOME states no preference
    /// for its own Light setting, so its light users see dark until they pick Light. A double-click
    /// time of zero, or none, is the platform's fallback.
    fn folded(self, report: SystemReport) -> Self {
        let held = self.preferences;
        match report {
            SystemReport::Desktop(settings) => Self {
                preferences: SystemPreferences {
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
                wheel_lines: settings.wheel_lines,
            },
            SystemReport::PowerSaver(power) => Self {
                preferences: SystemPreferences {
                    reductions: Reductions {
                        power,
                        ..held.reductions
                    },
                    ..held
                },
                ..self
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use crate::common::thread;
    use crate::host::system_preferences::SystemPreferences;
    use crate::host::winit::system_follow::Followed;
    use crate::host::winit::system_report::{DesktopSettings, SystemReport, WatchEvent};
    use crate::host::winit::{platform, system_follow};
    use crate::primitives::reduction::{Reduction, Reductions};
    use crate::theme::color_scheme::ColorScheme;

    const LIGHT: DesktopSettings = DesktopSettings {
        color_scheme: Some(ColorScheme::Light),
        double_click: Some(Duration::from_millis(250)),
        motion: Reduction::Reduced,
        transparency: Reduction::Unreduced,
        wheel_lines: Some(5),
    };

    /// Each report replaces its own part and keeps the other's: the desktop's settings, the lines of
    /// a wheel notch among them, leave the power-saver mode on, and the mode's report leaves them as
    /// they were. Less transparency alone is its own part of the reductions, and settings that state
    /// no lines clear them.
    #[test]
    fn each_report_replaces_its_own_part() {
        let light = |power| Followed {
            preferences: SystemPreferences {
                color_scheme: Some(ColorScheme::Light),
                double_click: Some(Duration::from_millis(250)),
                reductions: Reductions {
                    transparency: Reduction::Unreduced,
                    motion: Reduction::Reduced,
                    power,
                },
            },
            wheel_lines: Some(5),
        };
        let saving = Followed::NONE.folded(SystemReport::PowerSaver(Reduction::Reduced));
        let followed = saving.folded(SystemReport::Desktop(LIGHT));
        assert_eq!(followed, light(Reduction::Reduced));
        assert_eq!(
            followed.folded(SystemReport::PowerSaver(Reduction::Unreduced)),
            light(Reduction::Unreduced)
        );
        let opaque = DesktopSettings {
            transparency: Reduction::Reduced,
            ..DesktopSettings::default()
        };
        let opaque = followed.folded(SystemReport::Desktop(opaque));
        assert_eq!(opaque.wheel_lines, None);
        assert_eq!(
            opaque.preferences.reductions,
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
            let held = Followed::NONE
                .folded(SystemReport::Desktop(settings))
                .preferences;
            assert_eq!(held.double_click, platform::DOUBLE_CLICK_FALLBACK);
            assert_eq!(held.color_scheme, Some(ColorScheme::Light));
        }
    }

    /// A start reads the desktop's first report, though other events came before it and more
    /// reports since, and passes every event on. A watch that ends without a report states nothing,
    /// with no wait; one that stays silent states nothing once the timeout passes.
    #[test]
    fn a_start_waits_for_the_first_report() {
        // Far over any stall of the machine, so an end before it is no timeout.
        let long = Duration::from_secs(60);
        let short = Duration::from_millis(10);
        let unread = DesktopSettings::default();
        let (sent, events) = mpsc::channel();
        let dark = DesktopSettings {
            color_scheme: Some(ColorScheme::Dark),
            ..LIGHT
        };
        let desktop = |settings| WatchEvent::Settings(SystemReport::Desktop(settings));
        let (watch, first) = system_follow::tapped(move |event| sent.send(event).unwrap());
        let watching = thread::spawn("test-watch", move || {
            watch(WatchEvent::LowMemory);
            watch(WatchEvent::Settings(SystemReport::PowerSaver(
                Reduction::Reduced,
            )));
            watch(desktop(LIGHT));
            watch(desktop(dark));
        });
        assert_eq!(system_follow::first_read(&first, long), LIGHT);
        watching.join().unwrap();
        let passed: Vec<_> = events.iter().map(|event| format!("{event:?}")).collect();
        let sent = [
            WatchEvent::LowMemory,
            WatchEvent::Settings(SystemReport::PowerSaver(Reduction::Reduced)),
            desktop(LIGHT),
            desktop(dark),
        ];
        assert_eq!(passed, sent.map(|event| format!("{event:?}")));

        let before = Instant::now();
        let (ended, first) = system_follow::tapped(|_| {});
        drop(ended);
        assert_eq!(system_follow::first_read(&first, long), unread);
        assert!(before.elapsed() < long);

        let before = Instant::now();
        let (_silent, first) = system_follow::tapped(|_| {});
        assert_eq!(system_follow::first_read(&first, short), unread);
        assert!(before.elapsed() >= short);
    }
}
