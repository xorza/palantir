//! [`SystemFollow`]: the system's settings palantir follows, from the platform's [`SystemWatch`],
//! whose first report is the first read. Refused: winit's `ThemeChanged`, silent on X11 and Wayland
//! and on macOS while a window's appearance is pinned; the `mundy` crate, which reads no power
//! state, so a second watch stood beside it, and held zbus at an old version; `dark-light`, which
//! reads the scheme alone and polls macOS. Facts and sources:
//! `docs/research/2026-10-31-system-preferences.md`.

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use crate::host::winit::platform::SystemWatch;
use crate::host::winit::system_report::{DesktopSettings, SystemReport, WatchEvent, WatchSink};
use palantir_core::parts::HostFacts;

/// How long the host waits at startup for the first read before it opens a window in the
/// fallback and lets a later report correct it. A read measured 20 ms cold and 1 ms warm on a
/// Linux desktop through the Settings portal (`docs/research/2026-10-31-system-preferences.md`);
/// five cold reads bound a portal that is still starting.
const FIRST_READ_TIMEOUT: Duration = Duration::from_millis(100);

/// The winit host's following of the system's settings, and of the memory pressure and the requests
/// to quit, which the same watch tells of: the platform's watch, which stops when this drops, and
/// the one setting no window is told.
#[derive(Debug)]
pub(super) struct SystemFollow {
    /// The lines a wheel notch scrolls, as the desktop last said. Apart from [`HostFacts`], as only
    /// this host translates a wheel.
    wheel_lines: Option<u16>,
    _watch: SystemWatch,
}

impl SystemFollow {
    /// Follow the system, and `facts` as its first report moves them; `send` runs with each event,
    /// that report included, on the thread it comes on. Waits at most [`FIRST_READ_TIMEOUT`] for the
    /// desktop's first report. On the main thread and in the running event loop, as AppKit asks.
    pub(super) fn start(
        facts: HostFacts,
        send: impl Fn(WatchEvent) + Send + Sync + 'static,
    ) -> (Self, HostFacts) {
        let (sink, first) = tapped(send);
        let watch = SystemWatch::follow(sink);
        let settings = first_read(&first, FIRST_READ_TIMEOUT);
        let mut follow = Self {
            wheel_lines: None,
            _watch: watch,
        };
        let facts = follow.take(SystemReport::Desktop(settings), facts);
        (follow, facts)
    }

    pub(super) const fn wheel_lines(&self) -> Option<u16> {
        self.wheel_lines
    }

    /// Take up `report`: the host's `facts` as it moves them.
    pub(super) fn take(&mut self, report: SystemReport, facts: HostFacts) -> HostFacts {
        if let SystemReport::Desktop(settings) = report {
            self.wheel_lines = settings.wheel_lines;
        }
        report.apply(facts)
    }
}

/// The sink that runs `send`, and the desktop's first report that went through it.
fn tapped(
    send: impl Fn(WatchEvent) + Send + Sync + 'static,
) -> (WatchSink, Receiver<DesktopSettings>) {
    let (first, read) = mpsc::sync_channel(1);
    let tapped = WatchSink::new(move |event| {
        if let WatchEvent::Settings(SystemReport::Desktop(settings)) = event {
            // Full or closed past the first, which is all the start waits for.
            first.try_send(settings).ok();
        }
        send(event);
    });
    (tapped, read)
}

/// The settings by the first report in `first`, waiting at most `timeout` for it; none where every
/// sender dropped without one, at once.
fn first_read(first: &Receiver<DesktopSettings>, timeout: Duration) -> DesktopSettings {
    first.recv_timeout(timeout).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use crate::host::winit::system_follow;
    use crate::host::winit::system_report::{DesktopSettings, SystemReport, WatchEvent};
    use palantir_core::parts::thread;
    use palantir_core::{ColorScheme, Reduction};

    const LIGHT: DesktopSettings = DesktopSettings {
        color_scheme: Some(ColorScheme::Light),
        double_click: Some(Duration::from_millis(250)),
        motion: Reduction::Reduced,
        transparency: Reduction::Unreduced,
        wheel_lines: Some(5),
    };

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
            watch.send(WatchEvent::LowMemory);
            watch.send(WatchEvent::Settings(SystemReport::PowerSaver(
                Reduction::Reduced,
            )));
            watch.send(desktop(LIGHT));
            watch.send(desktop(dark));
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
