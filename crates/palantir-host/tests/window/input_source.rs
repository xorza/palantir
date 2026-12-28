//! [`InputSource`]: a keyboard layout of macOS, through Text Input Sources, which `objc2` has no
//! crate for. Every call here is on the main thread, as the API asks.

use std::ffi::c_void;
use std::ptr;

use objc2_foundation::NSString;

type CfRef = *const c_void;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyInputSourceID: CfRef;
    static kTISPropertyInputSourceIsEnabled: CfRef;
    fn TISCopyCurrentKeyboardInputSource() -> CfRef;
    fn TISCreateInputSourceList(properties: CfRef, all_installed: u8) -> CfRef;
    fn TISGetInputSourceProperty(source: CfRef, key: CfRef) -> CfRef;
    fn TISEnableInputSource(source: CfRef) -> i32;
    fn TISDisableInputSource(source: CfRef) -> i32;
    fn TISSelectInputSource(source: CfRef) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(array: CfRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CfRef, idx: isize) -> CfRef;
    fn CFBooleanGetValue(boolean: CfRef) -> u8;
}

/// A keyboard layout the system holds, kept for the run of the test.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InputSource(CfRef);

// SAFETY: a retained object, whose every use is on the main thread.
unsafe impl Send for InputSource {}

impl InputSource {
    pub(crate) fn current() -> Self {
        // SAFETY: on the main thread; the reference it returns is ours.
        Self(unsafe { TISCopyCurrentKeyboardInputSource() })
    }

    /// The installed one of this id, turned on or not.
    pub(crate) fn installed(id: &str) -> Option<Self> {
        // SAFETY: a null filter lists every source. The list is never released, so its items live.
        unsafe {
            let all = TISCreateInputSourceList(ptr::null(), 1);
            (0..CFArrayGetCount(all))
                .map(|idx| Self(CFArrayGetValueAtIndex(all, idx)))
                .find(|source| source.id() == id)
        }
    }

    pub(crate) fn id(self) -> String {
        // SAFETY: the id of a live source is a `CFString`, which is an `NSString`.
        unsafe {
            let id = TISGetInputSourceProperty(self.0, kTISPropertyInputSourceID);
            (*id.cast::<NSString>()).to_string()
        }
    }

    pub(crate) fn is_enabled(self) -> bool {
        // SAFETY: the property of a live source is a `CFBoolean`.
        unsafe {
            CFBooleanGetValue(TISGetInputSourceProperty(
                self.0,
                kTISPropertyInputSourceIsEnabled,
            )) != 0
        }
    }

    /// Turn it on or off for the person; whether macOS did.
    pub(crate) fn set_enabled(self, enabled: bool) -> bool {
        // SAFETY: a live source, on the main thread.
        let status = unsafe {
            if enabled {
                TISEnableInputSource(self.0)
            } else {
                TISDisableInputSource(self.0)
            }
        };
        status == 0
    }

    /// Type with it, once it is on; whether macOS did.
    pub(crate) fn select(self) -> bool {
        // SAFETY: a live source, on the main thread.
        unsafe { TISSelectInputSource(self.0) == 0 }
    }
}
