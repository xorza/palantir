//! The windowed host on macOS.

mod desktop_watch;
mod quit_requests;

use std::ffi::c_void;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Duration;

use glam::IVec2;
use objc2::rc::Retained;
use objc2::{
    AllocAnyThread as _, DeclaredClass as _, MainThreadMarker, define_class, msg_send, sel,
};
use objc2_app_kit::{NSApplication, NSEventType, NSView, NSWindow, NSWindowStyleMask};
use objc2_foundation::{
    NSNotificationCenter, NSObject, NSPoint, NSProcessInfo,
    NSProcessInfoPowerStateDidChangeNotification, NSRect, NSSize,
};
use winit::dpi::{LogicalPosition, Position};
use winit::event_loop::EventLoopBuilder;
use winit::keyboard::PhysicalKey;
use winit::platform::macos::EventLoopBuilderExtMacOS;
use winit::platform::scancode::PhysicalKeyExtScancode as _;
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winit::window::{Window as WinitWindow, WindowAttributes};

use crate::host::winit::input::wheel_steps::WheelSteps;
use crate::host::winit::platform::desktop_watch::DesktopWatch;
use crate::host::winit::platform::quit_requests::QuitRequests;
use crate::host::winit::system_report::{SystemReport, WatchEvent, WatchSink};
use palantir_core::Key;
use palantir_core::parts::{MutexExt as _, reduction, thread};

/// Drops winit's default menu, which binds ⌘Q to `terminate:` and kills the process before the app
/// can veto `CloseRequested`; ⌘Q then arrives as an ordinary key event. The quits that come from
/// outside the app are [`QuitRequests`]'s.
pub(super) fn configure_event_loop<T: 'static>(builder: &mut EventLoopBuilder<T>) {
    builder.with_default_menu(false);
}

/// Nothing to apply: the application's identity comes from its `.app` bundle.
pub(super) const fn with_app_id(
    attrs: WindowAttributes,
    _app_id: Option<&str>,
) -> WindowAttributes {
    attrs
}

/// winit's physical px in one unit of the space the desktop places windows in, at `scale`: AppKit
/// places windows and screens in points, one space over every scale.
pub(super) const fn desktop_unit(scale: f64) -> f64 {
    scale
}

/// The position winit opens a window's frame at `at` with: winit places the content there, so
/// down by the height of the title bar, of the style winit builds. Refused:
/// `set_outer_position` once open, which moves a maximized window and flashes.
pub(super) fn opening_pos(at: IVec2) -> Position {
    let mtm = MainThreadMarker::new().expect("a window opens on the main thread");
    let content = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 100.0));
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    let frame = NSWindow::frameRectForContentRect_styleMask(content, style, mtm);
    let title_bar_height = frame.size.height - content.size.height;
    LogicalPosition::new(f64::from(at.x), f64::from(at.y) + title_bar_height).into()
}

/// macOS always holds a double-click time, so none is kept here.
pub(super) const DOUBLE_CLICK_FALLBACK: Option<Duration> = None;

/// One line per notch: AppKit applies the person's scroll speed before the event arrives.
pub(super) const fn wheel_steps(_desktop: Option<u16>) -> WheelSteps {
    WheelSteps {
        vertical_lines: Some(1.0),
        horizontal_lines: 1.0,
    }
}

/// The character of the key press AppKit hands out now, `physical`, under Shift alone, which winit
/// gives for no Option chord: `charactersIgnoringModifiers` is the characters "as if no modifier
/// key (except for Shift) applies"
/// (<https://developer.apple.com/documentation/appkit/nsevent/charactersignoringmodifiers>).
/// `None` where the event at hand is another, as for one winit queued, or the key has no character,
/// as a dead key and a named one. On the main thread.
pub(super) fn key_under_shift(physical: PhysicalKey) -> Option<Key> {
    let mtm = MainThreadMarker::new().expect("a key press is translated on the main thread");
    let event = NSApplication::sharedApplication(mtm).currentEvent()?;
    if event.r#type() != NSEventType::KeyDown
        || physical.to_scancode() != Some(u32::from(event.keyCode()))
    {
        return None;
    }
    char_key(&event.charactersIgnoringModifiers()?.to_string())
}

/// The key of one character that `characters` hold; none for a control character or one of
/// AppKit's private use, as an arrow's.
fn char_key(characters: &str) -> Option<Key> {
    let mut characters = characters.chars();
    match (characters.next(), characters.next()) {
        (Some(c), None) if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) => {
            Some(Key::Char(c))
        }
        _ => None,
    }
}

/// End the input method's composition in `window`, committing nothing: turning winit's input method
/// off clears winit's copy of the marked text alone, and the method would carry its own into the
/// next field. On the main thread.
pub(super) fn discard_composition(window: &WinitWindow) {
    if let Some(input) = view_of(window).inputContext() {
        input.discardMarkedText();
    }
}

/// Have the input method, on in `window`, start anew for another field: off and on, which clears
/// winit's copy of the marked text. On the main thread.
pub(super) fn restart_ime(window: &WinitWindow) {
    discard_composition(window);
    window.set_ime_allowed(false);
    window.set_ime_allowed(true);
}

/// Bring `window`, not minimized, before the person, out of an app hidden with ⌘H too. Refused:
/// winit's `focus_window`, which does nothing for a window not on screen, as one of a hidden app is
/// until after the unhide returns. On the main thread.
pub(super) fn bring_to_front(window: &WinitWindow) {
    let mtm = MainThreadMarker::new().expect("a window is brought back on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.unhide(None);
    #[expect(
        deprecated,
        reason = "`activate` needs macOS 14, and asks other apps to yield, which none does here"
    )]
    app.activateIgnoringOtherApps(true);
    if let Some(window) = view_of(window).window() {
        window.makeKeyAndOrderFront(None);
    }
}

/// The view winit made for `window`. On the main thread.
fn view_of(window: &WinitWindow) -> &NSView {
    let handle = window
        .window_handle()
        .expect("an open window has its handle on the main thread")
        .as_raw();
    let RawWindowHandle::AppKit(handle) = handle else {
        unreachable!("a window on macOS is AppKit's");
    };
    // SAFETY: the handle holds the view of a window that is open while it is borrowed, on the main
    // thread.
    unsafe { handle.ns_view.cast::<NSView>().as_ref() }
}

/// Follows the system's settings, its memory pressure and its requests to quit: the desktop's
/// settings through AppKit and Low Power Mode through Foundation, each with an observer of its own,
/// as they join on different threads, the pressure through libdispatch, and the requests through
/// Apple events. No thread of the watch's outlives its start.
#[derive(Debug)]
pub(super) struct SystemWatch {
    _desktop: DesktopWatch,
    _power_saver: PowerSaverWatch,
    _memory: MemoryPressureWatch,
    _quits: QuitRequests,
}

impl SystemWatch {
    /// Follow the system, on the main thread: `sink` is sent the desktop's settings before this
    /// returns, and the power-saver mode once its observer has joined; then every change, on the
    /// thread that posts it, each warning on a libdispatch queue, and each request to quit on the
    /// main thread.
    pub(super) fn follow(sink: WatchSink) -> Self {
        Self {
            _desktop: DesktopWatch::follow(sink.clone()),
            _power_saver: PowerSaverWatch::follow(sink.clone()),
            _memory: MemoryPressureWatch::follow(sink.clone()),
            _quits: QuitRequests::follow(sink),
        }
    }
}

/// Follows Low Power Mode: `NSProcessInfo.isLowPowerModeEnabled`, read again at each
/// `NSProcessInfoPowerStateDidChangeNotification`, as Apple's documentation of the property asks
/// (<https://developer.apple.com/documentation/foundation/processinfo/islowpowermodeenabled>).
/// The observer joins the notification center on a thread of its own, as the first observer of
/// that notification took 218 ms on an Apple laptop, a delay the window's first frame would wait
/// out. It leaves the center when the watch drops.
#[derive(Debug)]
struct PowerSaverWatch {
    observer: Retained<PowerSaverObserver>,
    /// The thread that adds the observer and reads the first mode, until the drop joins it.
    joining: Option<JoinHandle<()>>,
}

impl PowerSaverWatch {
    /// Follow the mode: `sink` is sent it once the observer has joined the center, then on the
    /// thread that posts each change. The observer joins before the first read, so no change falls
    /// between the two.
    fn follow(sink: WatchSink) -> Self {
        let observer = PowerSaverObserver::alloc().set_ivars(ObserverIvars {
            reporting: Mutex::new(()),
            sink,
        });
        // SAFETY: the instance is allocated and its ivars are set.
        let observer: Retained<PowerSaverObserver> = unsafe { msg_send![super(observer), init] };
        let joining = Retained::clone(&observer);
        let joining = thread::spawn("palantir-power", move || {
            // SAFETY: the observer answers the selector, and leaves the center before the
            // watch drops its share (`Drop`).
            unsafe {
                NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                    &joining,
                    sel!(powerStateDidChange),
                    Some(NSProcessInfoPowerStateDidChangeNotification),
                    None,
                );
            }
            joining.report();
        });
        Self {
            observer,
            joining: Some(joining),
        }
    }
}

impl Drop for PowerSaverWatch {
    fn drop(&mut self) {
        // After the join, so the observer cannot join the center after it left.
        if let Some(joining) = self.joining.take() {
            joining.join().ok();
        }
        // SAFETY: the observer joined this center in `follow`, or never did, which removing
        // allows.
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(&self.observer);
        }
    }
}

#[derive(Debug)]
struct ObserverIvars {
    /// Held over a read of the mode and its report, so a change on the thread that posts it cannot
    /// report between the two of the joining thread, whose older mode would then stand.
    reporting: Mutex<()>,
    sink: WatchSink,
}

// SAFETY: the class holds no state but its ivars, which are `Send` and `Sync`, and the
// notification center calls it from any thread.
unsafe impl Send for PowerSaverObserver {}
// SAFETY: as for `Send`.
unsafe impl Sync for PowerSaverObserver {}

define_class! {
    // SAFETY: `NSObject` has no subclassing requirements, and the class implements no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "PalantirPowerSaverObserver"]
    #[ivars = ObserverIvars]
    #[derive(Debug)]
    struct PowerSaverObserver;

    impl PowerSaverObserver {
        #[unsafe(method(powerStateDidChange))]
        fn power_state_did_change(&self) {
            self.report();
        }
    }
}

impl PowerSaverObserver {
    fn report(&self) {
        let _reporting = self.ivars().reporting.lock_unpoisoned();
        let low_power = NSProcessInfo::processInfo().isLowPowerModeEnabled();
        let report = SystemReport::PowerSaver(reduction::of(low_power));
        self.ivars().sink.send(WatchEvent::Settings(report));
    }
}

/// Follows the system's memory pressure through libdispatch's memory-pressure source, as
/// Chromium's macOS memory-pressure monitor does
/// (<https://developer.apple.com/documentation/dispatch/dispatch_source_type_memorypressure>):
/// a warning or a critical level reports a warning. The source runs its handler on a global
/// queue, through libdispatch's C API with a function and a context, no block, so no crate past
/// the system's; the watch's drop cancels the source, whose cancel handler frees the context once
/// no handler runs.
#[derive(Debug)]
struct MemoryPressureWatch {
    source: DispatchSource,
}

#[repr(C)]
struct DispatchObject {
    _opaque: [u8; 0],
}

#[derive(Debug)]
struct DispatchSource(*mut DispatchObject);

// SAFETY: libdispatch objects are thread-safe; the watch only cancels and releases it.
unsafe impl Send for DispatchSource {}

/// `DISPATCH_MEMORYPRESSURE_WARN` and `DISPATCH_MEMORYPRESSURE_CRITICAL`, `<dispatch/source.h>`.
const MEMORY_PRESSURE_WARN: usize = 0x02;
const MEMORY_PRESSURE_CRITICAL: usize = 0x04;

/// `QOS_CLASS_UTILITY`, `<sys/qos.h>`: a warning is housekeeping, not what a person waits on.
const QOS_CLASS_UTILITY: isize = 0x11;

unsafe extern "C" {
    static _dispatch_source_type_memorypressure: u8;
    fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *mut DispatchObject;
    fn dispatch_source_create(
        kind: *const u8,
        handle: usize,
        mask: usize,
        queue: *mut DispatchObject,
    ) -> *mut DispatchObject;
    fn dispatch_set_context(object: *mut DispatchObject, context: *mut c_void);
    fn dispatch_source_set_event_handler_f(
        source: *mut DispatchObject,
        handler: unsafe extern "C" fn(*mut c_void),
    );
    fn dispatch_source_set_cancel_handler_f(
        source: *mut DispatchObject,
        handler: unsafe extern "C" fn(*mut c_void),
    );
    fn dispatch_resume(object: *mut DispatchObject);
    fn dispatch_source_cancel(source: *mut DispatchObject);
    fn dispatch_release(object: *mut DispatchObject);
}

unsafe extern "C" fn on_pressure(context: *mut c_void) {
    // SAFETY: the context is the watch's `WatchSink`, which the cancel handler frees only after
    // every event handler has returned.
    let sink = unsafe { &*context.cast::<WatchSink>() };
    sink.send(WatchEvent::LowMemory);
}

/// The source's cancel handler, which libdispatch runs once, after the last event handler.
unsafe extern "C" fn on_cancel(context: *mut c_void) {
    // SAFETY: the context is the `WatchSink` the watch boxed and leaked, freed here alone.
    drop(unsafe { Box::from_raw(context.cast::<WatchSink>()) });
}

impl MemoryPressureWatch {
    /// Follow the pressure: `sink` is sent each warning on a libdispatch queue.
    fn follow(sink: WatchSink) -> Self {
        let context = Box::new(sink);
        // SAFETY: each call follows `<dispatch/source.h>`: a global queue, which is never
        // released; a source of the memory-pressure type over it, its context and both handlers
        // set before its first resume; the context lives until the cancel handler frees it.
        let source = unsafe {
            let queue = dispatch_get_global_queue(QOS_CLASS_UTILITY, 0);
            let source = dispatch_source_create(
                &raw const _dispatch_source_type_memorypressure,
                0,
                MEMORY_PRESSURE_WARN | MEMORY_PRESSURE_CRITICAL,
                queue,
            );
            assert!(
                !source.is_null(),
                "libdispatch made no memory-pressure source"
            );
            dispatch_set_context(source, Box::into_raw(context).cast());
            dispatch_source_set_event_handler_f(source, on_pressure);
            dispatch_source_set_cancel_handler_f(source, on_cancel);
            dispatch_resume(source);
            source
        };
        Self {
            source: DispatchSource(source),
        }
    }
}

impl Drop for MemoryPressureWatch {
    fn drop(&mut self) {
        // SAFETY: the source was resumed in `follow`; a cancel lets its handler finish and then
        // runs the cancel handler, which frees the context, and the release drops the watch's
        // reference, which libdispatch holds past it while a handler is queued.
        unsafe {
            dispatch_source_cancel(self.source.0);
            dispatch_release(self.source.0);
        }
    }
}

#[cfg(test)]
pub(super) mod test_internals {
    use winit::event_loop::EventLoopBuilder;

    /// Nothing to allow: AppKit runs an event loop on the main thread alone, so a test that
    /// builds one panics off it.
    pub(crate) const fn any_thread<T: 'static>(_builder: &mut EventLoopBuilder<T>) {}
}

#[cfg(test)]
mod tests {
    use std::ptr;
    use std::sync::mpsc::{self, Sender, TryRecvError};
    use std::time::Duration;

    use objc2_foundation::NSProcessInfo;

    use crate::host::winit::platform::{self, MemoryPressureWatch, PowerSaverWatch};
    use crate::host::winit::system_report::{SystemReport, WatchEvent, WatchSink};
    use palantir_core::Key;
    use palantir_core::parts::reduction;

    /// One character is a key; a control character, as Return's, an arrow's of AppKit's private
    /// use, a dead key's nothing and two characters are none.
    #[test]
    fn one_printed_character_is_a_key() {
        for (characters, want) in [
            ("?", Some(Key::Char('?'))),
            ("Ä", Some(Key::Char('Ä'))),
            ("\r", None),
            ("\u{F700}", None),
            ("", None),
            ("ab", None),
        ] {
            assert_eq!(platform::char_key(characters), want, "{characters:?}");
        }
    }

    /// The watch reports the system's power-saver mode once its observer has joined, and nothing else
    /// while the mode stands.
    #[test]
    fn the_power_saver_watch_reports_the_mode() {
        let (sent, events) = mpsc::channel();
        let watch = PowerSaverWatch::follow(WatchSink::new(move |event| sent.send(event).unwrap()));
        drop(watch);
        let low_power = NSProcessInfo::processInfo().isLowPowerModeEnabled();
        let events: Vec<_> = events.iter().map(|event| format!("{event:?}")).collect();
        let mode = WatchEvent::Settings(SystemReport::PowerSaver(reduction::of(low_power)));
        assert_eq!(events, [format!("{mode:?}")]);
    }

    /// The handler libdispatch runs at a warning sends one, through the context it is given.
    #[test]
    fn a_memory_warning_is_sent_once() {
        let (sent, events) = mpsc::channel();
        let sink = WatchSink::new(move |event| sent.send(event).unwrap());
        // SAFETY: the context is a sink that outlives the call, as the handler takes it.
        unsafe { platform::on_pressure(ptr::from_ref(&sink).cast_mut().cast()) };
        drop(sink);
        let events: Vec<_> = events.iter().map(|event| format!("{event:?}")).collect();
        assert_eq!(events, ["LowMemory"]);
    }

    /// Sends once dropped, so a test waits on its drop rather than polling for it.
    #[derive(Debug)]
    struct SignalsDrop(Sender<()>);

    impl Drop for SignalsDrop {
        fn drop(&mut self) {
            self.0.send(()).ok();
        }
    }

    /// A watch makes its source and, dropped, cancels it: the cancel handler frees the context, so
    /// what the closure holds drops, once libdispatch's queue runs it.
    #[test]
    fn a_dropped_watch_frees_its_handler() {
        let (dropped, freed) = mpsc::channel();
        let held = SignalsDrop(dropped);
        let watch = MemoryPressureWatch::follow(WatchSink::new(move |_| {
            let _ = &held;
        }));
        assert_eq!(
            freed.try_recv(),
            Err(TryRecvError::Empty),
            "the watch holds it"
        );
        drop(watch);
        assert_eq!(
            freed.recv_timeout(Duration::from_secs(30)),
            Ok(()),
            "the cancel handler freed the context"
        );
    }
}
