//! The windowed host on Linux and the BSDs, under Wayland or X11.

use std::cell::Cell;
use std::collections::HashMap;
use std::convert::Infallible;
use std::future;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::task::Poll;
use std::time::Duration;

use glam::IVec2;
use winit::dpi::{PhysicalPosition, Position};
use winit::event_loop::EventLoopBuilder;
use winit::keyboard::PhysicalKey;
use winit::platform::wayland::WindowAttributesExtWayland as _;
use winit::window::{Window as WinitWindow, WindowAttributes};
use zbus::export::futures_core::Stream;
use zbus::proxy::{Builder, CacheProperties};
use zbus::{Connection, OwnedVariant, Proxy};

use crate::host::winit::input::wheel_steps::WheelSteps;
use crate::host::winit::platform::stop::Stop;
use crate::host::winit::system_report::{DesktopSettings, SystemReport, WatchEvent, WatchSink};
use palantir_core::parts::{reduction, thread};
use palantir_core::{Key, Reduction};

mod desktop_portal;
mod session_end;
mod stop;

pub(super) const fn configure_event_loop<T: 'static>(_builder: &mut EventLoopBuilder<T>) {}

/// Applies [`WindowConfig::with_app_id`](palantir_core::WindowConfig::with_app_id). Wayland's
/// `app_id` and X11's `WM_CLASS` are one winit attribute. Wayland has no fallback, so an unnamed
/// window cannot match its `.desktop` entry.
pub(super) fn with_app_id(attrs: WindowAttributes, app_id: Option<&str>) -> WindowAttributes {
    match app_id {
        Some(app_id) => attrs.with_name(app_id, app_id),
        None => attrs,
    }
}

/// winit's physical px in one unit of the space the desktop places windows in, at `scale`: that
/// space is in physical px.
pub(super) const fn desktop_unit(_scale: f64) -> f64 {
    1.0
}

/// The position winit opens a window's frame at `at` with.
pub(super) fn opening_pos(at: IVec2) -> Position {
    PhysicalPosition::new(at.x, at.y).into()
}

/// GNOME's and KDE's default double-click time, 400 ms, kept where the portal gives none. GNOME's
/// setting reads through the portal's `org.gnome.desktop.peripherals.mouse double-click`, and KDE's
/// through its `org.kde.kdeglobals.KDE DoubleClickInterval`, which is absent until a person changes
/// it.
pub(super) const DOUBLE_CLICK_FALLBACK: Option<Duration> = Some(Duration::from_millis(400));

/// The lines a notch scrolls where the desktop states no setting: Windows' stock setting, and what
/// Qt takes on each system that states none
/// ([`qplatformtheme.cpp`](https://github.com/qt/qtbase/blob/dev/src/gui/kernel/qplatformtheme.cpp)).
const STOCK_WHEEL_LINES: u16 = 3;

/// `desktop` lines a notch, of either wheel as Qt scrolls them, or the stock number: neither the X11
/// nor the Wayland protocol states a scroll setting, and of the desktops KDE alone keeps one.
pub(super) fn wheel_steps(desktop: Option<u16>) -> WheelSteps {
    let lines = desktop.unwrap_or(STOCK_WHEEL_LINES).into();
    WheelSteps {
        vertical_lines: Some(lines),
        horizontal_lines: lines,
    }
}

/// Alt composes no character here, so winit's key stands.
pub(super) const fn key_under_shift(_physical: PhysicalKey) -> Option<Key> {
    None
}

/// Nothing to do: turning winit's input method off disables the text input on Wayland and drops the
/// input context on X11, which each end its composition.
pub(super) const fn discard_composition(_window: &WinitWindow) {}

/// Have the input method, on in `window`, start anew for another field: off and on, which ends the
/// composition ([`discard_composition`]), and which Wayland asks for each time the focused text
/// input changes, "including within the current surface"
/// (<https://wayland.app/protocols/text-input-unstable-v3>).
pub(super) fn restart_ime(window: &WinitWindow) {
    window.set_ime_allowed(false);
    window.set_ime_allowed(true);
}

/// Bring `window`, not minimized, before the person.
pub(super) fn bring_to_front(window: &WinitWindow) {
    window.focus_window();
}

/// How long the watch's drop waits for the portal to take an answer the app owes, the time the
/// portal's GTK backend waits for one itself
/// ([`inhibit.c`](https://github.com/flatpak/xdg-desktop-portal-gtk/blob/main/src/inhibit.c)).
const OWED_ANSWER_TIMEOUT: Duration = Duration::from_secs(1);

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

/// The portal that reports the power-saver profile, as GLib's `GPowerProfileMonitor` reads it
/// (<https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.PowerProfileMonitor.html>).
const POWER_PROFILE_MONITOR: &str = "org.freedesktop.portal.PowerProfileMonitor";
const POWER_SAVER_ENABLED: &str = "power-saver-enabled";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// The portal that reports low memory, as GLib's `GMemoryMonitor` reads it
/// (<https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.MemoryMonitor.html>).
const MEMORY_MONITOR: &str = "org.freedesktop.portal.MemoryMonitor";
const LOW_MEMORY_WARNING: &str = "LowMemoryWarning";

/// Follows the system's settings, its memory pressure and the end of the session through four
/// portals, on one thread and one session-bus connection: the desktop's settings through
/// [`desktop_portal`], the power-saver profile through `power-saver-enabled`, the pressure through
/// `LowMemoryWarning`, and a logout through [`session_end`]. Each is a future of its own ([`all`]),
/// so one that is missing or slow holds up no other. The thread reads the first values itself, as
/// GLib's portal monitor once did not and missed a mode set before the app started
/// (<https://gitlab.gnome.org/GNOME/glib/-/issues/2481>). A desktop with no session bus or
/// none of a portal reports nothing of it. Refused: a thread and a connection for each portal;
/// `ashpd`, a package for a few reads; GLib's split, power-profiles-daemon's `ActiveProfile` on
/// the system bus outside a sandbox and the portal inside one
/// (<https://gitlab.gnome.org/GNOME/glib/-/blob/main/gio/gpowerprofilemonitordbus.c>), two routes
/// to one value.
///
/// The drop raises a [`Stop`], which drops the follows unfinished while the connection is still
/// open: each signal stream's drop queues its `RemoveMatch`, which the open connection sends.
/// Refused: closing the connection under the thread, which sends each `RemoveMatch` to the closed
/// socket, a warning per subscription.
///
/// An app that agreed to the end of the session is answered for then, over that connection, and the
/// drop waits for it: once the portal has the answer the session may end, and systemd then stops
/// the app within 60 ms (<https://bugzilla.mozilla.org/show_bug.cgi?id=2090663>), so an answer at
/// once would cut off what the app's `Drop` saves.
#[derive(Debug)]
pub(super) struct SystemWatch {
    stop: Arc<Stop>,
    /// Nothing is sent: it disconnects as the watch's thread ends, past an answer owed.
    ended: Receiver<Infallible>,
}

impl SystemWatch {
    /// Follow the settings, the pressure and the session: on the watch's thread, `sink` is sent each
    /// setting once its portal answers and then at each change, each warning, and a request to quit
    /// as the session would end. A Settings portal that is missing states nothing, which is a report
    /// too, so a start does not wait for it. `sink` drops as the thread ends.
    pub(super) fn follow(sink: WatchSink) -> Self {
        let stop = Arc::new(Stop::default());
        let held = Arc::clone(&stop);
        let (ends, ended) = mpsc::channel();
        thread::spawn("palantir-system", move || {
            // zbus's own, which runs the connection on this thread too. Refused:
            // `common::executor`'s, beside which zbus starts a thread to run it.
            zbus::block_on(follow_portals(&held, &sink));
            drop::<Sender<Infallible>>(ends);
        });
        Self { stop, ended }
    }
}

impl Drop for SystemWatch {
    fn drop(&mut self) {
        self.stop.raise();
        // Disconnected at once where no answer is owed.
        self.ended.recv_timeout(OWED_ANSWER_TIMEOUT).ok();
    }
}

/// Follow every portal until `stop`, then give the answer the app owes one.
async fn follow_portals(stop: &Stop, sink: &WatchSink) {
    let connection = match stop.until(Connection::session()).await {
        Some(Ok(connection)) => connection,
        Some(Err(error)) => {
            log::debug!("no portal is followed: {error}");
            return;
        }
        None => return,
    };
    let connection = &connection;
    let on_desktop = |settings| sink.send(WatchEvent::Settings(SystemReport::Desktop(settings)));
    let on_power = |mode| sink.send(WatchEvent::Settings(SystemReport::PowerSaver(mode)));
    let on_low_memory = || sink.send(WatchEvent::LowMemory);
    let on_quit = |reply| sink.send(WatchEvent::QuitAsked(reply));
    let owed = Cell::new(None);
    let followed = all([
        Box::pin(noted("the desktop's settings", async {
            desktop_portal::follow(connection, &on_desktop)
                .await
                .inspect_err(|_| on_desktop(DesktopSettings::default()))
        })),
        Box::pin(noted(
            "the power-saver profile",
            follow_power_profile(connection, &on_power),
        )),
        Box::pin(noted(
            "the memory pressure",
            follow_memory_pressure(connection, &on_low_memory),
        )),
        Box::pin(noted(
            "the end of the session",
            session_end::follow(connection, &on_quit, &owed),
        )),
    ]);
    stop.until(followed).await;
    if let Some(monitor) = owed.take()
        && let Err(error) = session_end::answer(connection, &monitor).await
    {
        log::debug!("the end of the session is not answered: {error}");
    }
}

async fn noted(what: &str, follow: impl Future<Output = zbus::Result<()>>) {
    if let Err(error) = follow.await {
        log::debug!("{what} is not followed: {error}");
    }
}

/// Run every one of `works` on this task until the last ends; each drops as it ends, with what it
/// holds.
async fn all<const N: usize>(works: [Pin<Box<dyn Future<Output = ()> + '_>>; N]) {
    let mut works = works.map(Some);
    future::poll_fn(|cx| {
        for slot in &mut works {
            if let Some(work) = slot
                && work.as_mut().poll(cx).is_ready()
            {
                *slot = None;
            }
        }
        if works.iter().all(Option::is_none) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

/// Report each `LowMemoryWarning`, at any of its levels (50 low, 100 medium, 255 critical), as
/// GLib's `GMemoryMonitor` documents freeing caches at each.
async fn follow_memory_pressure(
    connection: &Connection,
    on_warning: &impl Fn(),
) -> zbus::Result<()> {
    let warnings = portal_proxy(connection, MEMORY_MONITOR)
        .await?
        .receive_signal(LOW_MEMORY_WARNING)
        .await?;
    let mut warnings = pin!(warnings);
    while next(warnings.as_mut()).await.is_some() {
        on_warning();
    }
    Ok(())
}

/// A proxy of the portal's `interface` over `connection`, reading no property from a cache.
async fn portal_proxy<'c>(
    connection: &'c Connection,
    interface: &'static str,
) -> zbus::Result<Proxy<'c>> {
    Builder::<Proxy<'_>>::new(connection)
        .destination(PORTAL)
        .path(PORTAL_PATH)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

async fn next<S: Stream>(mut stream: Pin<&mut S>) -> Option<S::Item> {
    future::poll_fn(|cx| stream.as_mut().poll_next(cx)).await
}

/// Report the profile and each change until the bus closes the connection or the owner stops the
/// thread. Subscribed to `PropertiesChanged` before the first read, so no change falls between the
/// two. Refused: zbus's property stream, which reads through the proxy's property cache.
async fn follow_power_profile(
    connection: &Connection,
    on_change: &impl Fn(Reduction),
) -> zbus::Result<()> {
    let monitor = portal_proxy(connection, POWER_PROFILE_MONITOR).await?;
    let changes = portal_proxy(connection, PROPERTIES)
        .await?
        .receive_signal("PropertiesChanged")
        .await?;
    let mut changes = pin!(changes);
    let read = async || {
        monitor
            .get_property(POWER_SAVER_ENABLED)
            .await
            .map(reduction::of)
    };
    on_change(read().await?);
    while let Some(message) = next(changes.as_mut()).await {
        let change = message.body().deserialize::<PropertiesChanged>().and_then(
            |(interface, changed, invalidated)| portal_change(&interface, &changed, &invalidated),
        );
        // A malformed signal or a failed read skips one report, as GLib's monitor ignores a value
        // of the wrong type, and the next change reports again.
        let power = match change {
            Ok(PortalChange::Value(power)) => Ok(power),
            Ok(PortalChange::Invalidated) => read().await,
            Ok(PortalChange::Unrelated) => continue,
            Err(error) => Err(error),
        };
        match power {
            Ok(power) => on_change(power),
            Err(error) => log::debug!("a power-saver change is not read: {error}"),
        }
    }
    Ok(())
}

/// The body of `org.freedesktop.DBus.Properties.PropertiesChanged`: the interface, the changed
/// properties with their values, and the invalidated ones by name.
type PropertiesChanged = (String, HashMap<String, OwnedVariant>, Vec<String>);

#[derive(Debug, PartialEq, Eq)]
enum PortalChange {
    Value(Reduction),
    Invalidated,
    /// Another interface or another property changed.
    Unrelated,
}

fn portal_change(
    interface: &str,
    changed: &HashMap<String, OwnedVariant>,
    invalidated: &[String],
) -> zbus::Result<PortalChange> {
    if interface != POWER_PROFILE_MONITOR {
        return Ok(PortalChange::Unrelated);
    }
    if let Some(value) = changed.get(POWER_SAVER_ENABLED) {
        return Ok(PortalChange::Value(reduction::of(bool::try_from(value)?)));
    }
    Ok(
        if invalidated.iter().any(|name| name == POWER_SAVER_ENABLED) {
            PortalChange::Invalidated
        } else {
            PortalChange::Unrelated
        },
    )
}

#[cfg(test)]
pub(super) mod test_internals {
    use winit::event_loop::EventLoopBuilder;
    use winit::platform::wayland::EventLoopBuilderExtWayland;
    use winit::platform::x11::EventLoopBuilderExtX11;

    /// Let a test, which runs off the main thread, build an event loop, under Wayland or X11.
    pub(crate) fn any_thread<T: 'static>(builder: &mut EventLoopBuilder<T>) {
        EventLoopBuilderExtWayland::with_any_thread(builder, true);
        EventLoopBuilderExtX11::with_any_thread(builder, true);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::future;
    use std::pin::{Pin, pin};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context, Poll, Waker};

    use zbus::{OwnedVariant, Str};

    use crate::host::winit::input::wheel_steps::WheelSteps;
    use crate::host::winit::platform::{
        POWER_PROFILE_MONITOR, POWER_SAVER_ENABLED, PortalChange, all, portal_change, wheel_steps,
    };
    use palantir_core::Reduction;

    /// The desktop's lines a notch, none among them, or 3 where it states none, for either wheel.
    #[test]
    fn a_notch_scrolls_the_desktops_lines_or_three() {
        for (desktop, lines) in [(None, 3.0), (Some(5), 5.0), (Some(0), 0.0)] {
            assert_eq!(wheel_steps(desktop), WheelSteps::both(lines), "{desktop:?}");
        }
    }

    /// Works that end at their first, third and second poll: each is polled until its own end and
    /// not past it, drops what it holds there while the others go on, and the whole ends with the
    /// last.
    #[test]
    fn all_runs_each_work_to_its_own_end() {
        let polls = [1, 3, 2].map(|ends_at| (ends_at, AtomicUsize::new(0), Arc::new(())));
        let works = polls.each_ref().map(|(ends_at, polled, held)| {
            let held = Arc::clone(held);
            let work: Pin<Box<dyn Future<Output = ()> + '_>> = Box::pin(async move {
                future::poll_fn(|_| {
                    if polled.fetch_add(1, Ordering::Relaxed) + 1 == *ends_at {
                        Poll::Ready(())
                    } else {
                        Poll::Pending
                    }
                })
                .await;
                drop(held);
            });
            work
        });
        let mut whole = pin!(all(works));
        let mut cx = Context::from_waker(Waker::noop());
        for (ready, want) in [
            (false, [(1, false), (1, true), (1, true)]),
            (false, [(1, false), (2, true), (2, false)]),
            (true, [(1, false), (3, false), (2, false)]),
        ] {
            assert_eq!(whole.as_mut().poll(&mut cx).is_ready(), ready);
            let got = polls.each_ref().map(|(_, polled, held)| {
                (polled.load(Ordering::Relaxed), Arc::strong_count(held) == 2)
            });
            assert_eq!(got, want);
        }
    }

    /// A signal with the value reports it, on and off; one that only invalidates the property asks
    /// for a read; another interface or another property is not the mode's; a value of the wrong
    /// type is an error.
    #[test]
    fn a_properties_changed_signal_maps_to_the_mode() {
        let changed =
            |value: OwnedVariant| HashMap::from([(POWER_SAVER_ENABLED.to_owned(), value)]);
        let invalidated = [POWER_SAVER_ENABLED.to_owned()];
        let other = ["other".to_owned()];
        let table = [
            (
                POWER_PROFILE_MONITOR,
                changed(OwnedVariant::from(true)),
                &[][..],
                PortalChange::Value(Reduction::Reduced),
            ),
            (
                POWER_PROFILE_MONITOR,
                changed(OwnedVariant::from(false)),
                &[][..],
                PortalChange::Value(Reduction::Unreduced),
            ),
            (
                POWER_PROFILE_MONITOR,
                HashMap::new(),
                &invalidated[..],
                PortalChange::Invalidated,
            ),
            (
                POWER_PROFILE_MONITOR,
                HashMap::new(),
                &other[..],
                PortalChange::Unrelated,
            ),
            (
                "org.freedesktop.portal.Settings",
                changed(OwnedVariant::from(true)),
                &invalidated[..],
                PortalChange::Unrelated,
            ),
        ];
        for (interface, changed, invalidated, want) in table {
            assert_eq!(
                portal_change(interface, &changed, invalidated).unwrap(),
                want,
                "{interface}, {changed:?}, {invalidated:?}"
            );
        }
        let text = changed(OwnedVariant::from(Str::from_static("on")));
        assert!(portal_change(POWER_PROFILE_MONITOR, &text, &[]).is_err());
    }
}
