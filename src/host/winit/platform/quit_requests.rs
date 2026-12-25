//! [`QuitRequests`]: the system's request to quit the app on macOS, answered in place of AppKit.

use std::fmt;

use objc2::rc::Retained;
use objc2::{AllocAnyThread as _, DeclaredClass as _, define_class, msg_send, sel};
use objc2_foundation::{NSAppleEventManager, NSObject};

/// `kCoreEventClass`, `<AE/AppleEvents.h>`.
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");

/// `kAEQuitApplication`, `<AE/AppleEvents.h>`.
const QUIT_APPLICATION: u32 = u32::from_be_bytes(*b"quit");

/// Takes the quit Apple event, which Quit in the Dock, a logout, a restart and a script's `quit`
/// send. AppKit's own handler calls `terminate:`, which winit's delegate lets end the process with
/// no `CloseRequested`, so unsaved work would go unasked. GLFW answers it with a close request to
/// each window too (<https://github.com/glfw/glfw/blob/master/src/cocoa_init.m>). Cost: the event
/// is answered before the app has decided, so a logout the app vetoes waits until the system gives
/// up on it. Refused: an application delegate of palantir's, as winit panics when the delegate is
/// not its own; `applicationShouldTerminate:` added to winit's class, which breaks once winit has
/// it; the manager's typed binding, which takes `objc2-core-services` for two integers.
#[derive(Debug)]
pub(super) struct QuitRequests {
    /// The manager keeps no share of its handler.
    _observer: Retained<QuitObserver>,
}

impl QuitRequests {
    /// Run `on_quit` on the main thread at each request. Once the application has launched: AppKit
    /// sets its own handler as it launches, over any set before.
    pub(super) fn follow(on_quit: impl Fn() + 'static) -> Self {
        let observer = QuitObserver::new(on_quit);
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: the observer answers the selector, which takes the event and the reply, and the
        // manager forgets it before the last share drops (`Drop`).
        unsafe {
            let () = msg_send![
                &*manager,
                setEventHandler: &*observer,
                andSelector: sel!(quitRequested:withReplyEvent:),
                forEventClass: CORE_EVENT_CLASS,
                andEventID: QUIT_APPLICATION,
            ];
        }
        Self {
            _observer: observer,
        }
    }
}

impl Drop for QuitRequests {
    fn drop(&mut self) {
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: both arguments are the four-character codes the method takes.
        unsafe {
            let () = msg_send![
                &*manager,
                removeEventHandlerForEventClass: CORE_EVENT_CLASS,
                andEventID: QUIT_APPLICATION,
            ];
        }
    }
}

struct ObserverIvars {
    on_quit: Box<dyn Fn()>,
}

impl fmt::Debug for ObserverIvars {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObserverIvars").finish_non_exhaustive()
    }
}

define_class! {
    // SAFETY: `NSObject` has no subclassing requirements, and the class implements no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "PalantirQuitObserver"]
    #[ivars = ObserverIvars]
    #[derive(Debug)]
    struct QuitObserver;

    impl QuitObserver {
        #[unsafe(method(quitRequested:withReplyEvent:))]
        fn quit_requested(&self, _event: Option<&NSObject>, _reply: Option<&NSObject>) {
            (self.ivars().on_quit)();
        }
    }
}

impl QuitObserver {
    fn new(on_quit: impl Fn() + 'static) -> Retained<Self> {
        let observer = Self::alloc().set_ivars(ObserverIvars {
            on_quit: Box::new(on_quit),
        });
        // SAFETY: the instance is allocated and its ivars are set.
        unsafe { msg_send![super(observer), init] }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use objc2::msg_send;
    use objc2_foundation::NSObject;

    use crate::host::winit::platform::quit_requests::QuitObserver;

    /// Each event the manager would send runs the closure once. That the manager sends it, a test
    /// process cannot show, as it runs no application.
    #[test]
    fn each_quit_event_asks_once() {
        let asked = Rc::new(Cell::new(0));
        let count = Rc::clone(&asked);
        let observer = QuitObserver::new(move || count.set(count.get() + 1));
        for want in 0..3 {
            assert_eq!(asked.get(), want);
            let none: Option<&NSObject> = None;
            // SAFETY: the selector and its arguments are as the class declares them.
            let () = unsafe { msg_send![&*observer, quitRequested: none, withReplyEvent: none] };
        }
        assert_eq!(asked.get(), 3);
    }
}
