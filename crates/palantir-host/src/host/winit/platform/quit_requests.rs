//! [`QuitRequests`]: the system's request to quit the app on macOS, answered in place of AppKit.

use objc2::rc::Retained;
use objc2::{AllocAnyThread as _, DeclaredClass as _, define_class, msg_send, sel};
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSAppleEventManagerSuspensionID, NSObject,
};

use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};
use crate::host::winit::system_report::{WatchEvent, WatchSink};

/// `kCoreEventClass`, `<AE/AppleEvents.h>`.
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");

/// `kAEQuitApplication`, `<AE/AppleEvents.h>`.
const QUIT_APPLICATION: u32 = u32::from_be_bytes(*b"quit");

/// `keyErrorNumber`, `<AE/AppleEvents.h>`: the reply's error.
const ERROR_NUMBER: u32 = u32::from_be_bytes(*b"errn");

/// `typeNull`, `<AE/AEDataModel.h>`: the reply of a sender that asked for none.
const TYPE_NULL: u32 = u32::from_be_bytes(*b"null");

/// `userCanceledErr`, `<CarbonCore/MacErrors.h>`.
const USER_CANCELED: i32 = -128;

/// Takes the quit Apple event, which Quit in the Dock, a logout, a restart and a script's `quit`
/// send. AppKit's own handler calls `terminate:`, which winit's delegate lets end the process with
/// no `CloseRequested`, so unsaved work would go unasked. GLFW answers it with a close request to
/// each window too (<https://github.com/glfw/glfw/blob/master/src/cocoa_init.m>). The event is
/// suspended until the app has decided, and an app that stays answers [`USER_CANCELED`], as AppKit
/// does where a delegate cancels the quit, so whoever asked, as a logout, learns of it at once.
/// Refused: an application delegate of palantir's, as winit panics when the delegate is
/// not its own; `applicationShouldTerminate:` added to winit's class, which breaks once winit has
/// it; the manager's typed binding, which takes `objc2-core-services` for two integers.
#[derive(Debug)]
pub(super) struct QuitRequests {
    /// The manager keeps no share of its handler.
    _observer: Retained<QuitObserver>,
}

impl QuitRequests {
    /// Send `sink` each request, on the main thread. Once the application has launched: AppKit
    /// sets its own handler as it launches, over any set before.
    pub(super) fn follow(sink: WatchSink) -> Self {
        let observer = QuitObserver::new(sink);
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

#[derive(Debug)]
struct ObserverIvars {
    sink: WatchSink,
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
            let reply = Suspended::cur().reply();
            self.ivars().sink.send(WatchEvent::QuitAsked(reply));
        }
    }
}

impl QuitObserver {
    fn new(sink: WatchSink) -> Retained<Self> {
        let observer = Self::alloc().set_ivars(ObserverIvars { sink });
        // SAFETY: the instance is allocated and its ivars are set.
        unsafe { msg_send![super(observer), init] }
    }
}

/// The Apple event being handled, held until its answer.
#[derive(Debug)]
struct Suspended(NSAppleEventManagerSuspensionID);

// SAFETY: the id names the event to the manager, whose calls that take one "may be invoked in any
// thread" (`NSAppleEventManager.h`), and nothing dereferences it here.
unsafe impl Send for Suspended {}

impl Suspended {
    fn cur() -> Self {
        Self(NSAppleEventManager::sharedAppleEventManager().suspendCurrentAppleEvent())
    }

    fn reply(self) -> QuitReply {
        QuitReply::new(move |answer| self.resume(answer))
    }

    /// Send the sender its reply, the app's `answer` in it.
    fn resume(self, answer: QuitAnswer) {
        // Null where the manager dispatched no event.
        if self.0.is_null() {
            return;
        }
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: the id is the manager's own and was not resumed, as `self` goes with it.
        unsafe {
            if answer == QuitAnswer::KeepsOpen {
                refuse(&manager.replyAppleEventForSuspensionID(self.0));
            }
            manager.resumeWithSuspensionID(self.0);
        }
    }
}

/// Write into `reply` that the person canceled, where the sender takes one.
fn refuse(reply: &NSAppleEventDescriptor) {
    // SAFETY: the selectors take and return the four-character codes and the descriptor they are
    // given.
    unsafe {
        let kind: u32 = msg_send![reply, descriptorType];
        if kind != TYPE_NULL {
            let error = NSAppleEventDescriptor::descriptorWithInt32(USER_CANCELED);
            let () = msg_send![reply, setParamDescriptor: &*error, forKeyword: ERROR_NUMBER];
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2_foundation::{NSAppleEventDescriptor, NSObject};

    use crate::host::winit::platform::quit_requests;
    use crate::host::winit::platform::quit_requests::{ERROR_NUMBER, QuitObserver};
    use crate::host::winit::system_report::{WatchEvent, WatchSink};

    /// Each event the manager would send asks the sink once. That the manager sends it, a test
    /// process cannot show, as it runs no application.
    #[test]
    fn each_quit_event_asks_once() {
        let asked = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&asked);
        let observer = QuitObserver::new(WatchSink::new(move |event| {
            assert!(matches!(event, WatchEvent::QuitAsked(_)), "{event:?}");
            count.fetch_add(1, Ordering::Relaxed);
        }));
        for want in 0..3 {
            assert_eq!(asked.load(Ordering::Relaxed), want);
            let none: Option<&NSObject> = None;
            // SAFETY: the selector and its arguments are as the class declares them.
            let () = unsafe { msg_send![&*observer, quitRequested: none, withReplyEvent: none] };
        }
        assert_eq!(asked.load(Ordering::Relaxed), 3);
    }

    /// A refusal is error -128 in the reply, and none is written for a sender that takes no reply.
    #[test]
    fn a_refusal_is_a_cancel_in_the_reply() {
        let error_of = |reply: &NSAppleEventDescriptor| {
            // SAFETY: the selector takes a four-character code and returns a descriptor or nil.
            let error: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![reply, paramDescriptorForKeyword: ERROR_NUMBER] };
            error.map(|error| error.int32Value())
        };
        let reply = NSAppleEventDescriptor::recordDescriptor();
        assert_eq!(error_of(&reply), None);
        quit_requests::refuse(&reply);
        assert_eq!(error_of(&reply), Some(-128));

        let none = NSAppleEventDescriptor::nullDescriptor();
        quit_requests::refuse(&none);
        assert_eq!(error_of(&none), None);
    }
}
