//! [`LowMemory`]: the system's low-memory notification beside a thread's messages.

use std::slice;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_EVENT, WAIT_FAILED, WAIT_TIMEOUT};
use windows::Win32::System::Memory::{
    CreateMemoryResourceNotification, LowMemoryResourceNotification,
};
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, QS_ALLINPUT,
};
use windows::core::Error;

/// How long the watch leaves the low-memory notification alone after a warning: it stays signaled
/// while memory stays low, so each wait would return at once, and a purge a frame would starve the
/// app. One warning every ten seconds.
pub(super) const LOW_MEMORY_COOLDOWN: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Woke {
    Message,
    LowMemory,
}

/// The system's low-memory notification, which the watch's thread waits on beside its messages.
#[derive(Debug)]
pub(super) struct LowMemory {
    /// `None` where Windows gives none, which warns of nothing.
    notification: Option<OwnedHandle>,
    cooldown: Duration,
    quiet_until: Option<Instant>,
}

#[derive(Debug)]
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and owned here alone.
        unsafe { CloseHandle(self.0) }.ok();
    }
}

impl LowMemory {
    /// The notification Windows signals while available memory is low
    /// (<https://learn.microsoft.com/windows/win32/api/memoryapi/nf-memoryapi-creatememoryresourcenotification>).
    pub(super) fn of_system() -> Self {
        // SAFETY: the call takes no pointer and returns an owned handle.
        let notification =
            unsafe { CreateMemoryResourceNotification(LowMemoryResourceNotification) }
                .inspect_err(|error| log::debug!("memory pressure is not followed: {error}"))
                .ok()
                .map(OwnedHandle);
        Self {
            notification,
            cooldown: LOW_MEMORY_COOLDOWN,
            quiet_until: None,
        }
    }

    /// Wait for a message to this thread or, past the cooldown of the last warning, for low memory.
    pub(super) fn wait(&mut self) -> Result<Woke, Error> {
        loop {
            let quiet = self
                .quiet_until
                .map(|until| until.saturating_duration_since(Instant::now()))
                .filter(|left| !left.is_zero());
            let (handles, timeout_ms) = match (&self.notification, quiet) {
                (Some(notification), None) => (slice::from_ref(&notification.0), INFINITE),
                // Rounded up, so the wait never ends just before the cooldown.
                (Some(_), Some(left)) => (
                    &[][..],
                    u32::try_from(left.as_millis() + 1).expect("a cooldown is seconds"),
                ),
                (None, _) => (&[][..], INFINITE),
            };
            // SAFETY: the one handle is open while `self` is borrowed.
            let woke = unsafe {
                MsgWaitForMultipleObjectsEx(
                    Some(handles),
                    timeout_ms,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            };
            match woke {
                WAIT_TIMEOUT => {}
                WAIT_FAILED => return Err(Error::from_thread()),
                // The index past the handles is the messages'.
                WAIT_EVENT(idx) if idx as usize == handles.len() => return Ok(Woke::Message),
                _ => {
                    self.quiet_until = Some(Instant::now() + self.cooldown);
                    return Ok(Woke::LowMemory);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::{CreateEventW, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        MSG, PM_REMOVE, PeekMessageW, PostThreadMessageW, WM_APP,
    };
    use windows::core::PCWSTR;

    use crate::host::winit::platform::low_memory::{LowMemory, OwnedHandle, Woke};

    /// A notification that stays signaled warns at once and then once a cooldown; a message ends
    /// a wait in the cooldown, whose rest still passes before the next warning. With no
    /// notification, messages alone end a wait.
    #[test]
    fn low_memory_warns_once_a_cooldown_beside_the_messages() {
        let cooldown = Duration::from_millis(100);
        // SAFETY: every argument is null or plain data.
        let set = unsafe { CreateEventW(None, true, true, PCWSTR::null()) }.unwrap();
        let mut memory = LowMemory {
            notification: Some(OwnedHandle(set)),
            cooldown,
            quiet_until: None,
        };
        let mut message = MSG::default();
        let mut take =
            // SAFETY: `message` is a local the call writes.
            || unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool();
        // Makes the thread's queue, which a post needs.
        assert!(!take());

        let start = Instant::now();
        assert_eq!(memory.wait(), Ok(Woke::LowMemory));
        // SAFETY: the message carries no pointer.
        unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0)) }.unwrap();
        assert_eq!(memory.wait(), Ok(Woke::Message));
        assert!(take());
        assert_eq!(memory.wait(), Ok(Woke::LowMemory));
        assert!(start.elapsed() >= cooldown);

        memory.notification = None;
        // SAFETY: the message carries no pointer.
        unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0)) }.unwrap();
        assert_eq!(
            memory.wait(),
            Ok(Woke::Message),
            "no notification warns of nothing"
        );
    }
}
