//! [`Waker`]: a handle any thread holds to ask a window for a frame.

use std::fmt;
use std::sync::Arc;

/// Asks the window whose [`Window::waker`](crate::Window::waker) or `HostHandle::waker` made it for
/// a frame, from any thread, for work done off the frame: a worker that finished, a file that
/// loaded. Every host gives one. The window's next frame takes the wake as a repaint request, so it
/// runs the app, which takes the result in. Send the result first, then wake: a window knows of no
/// work until then, so a test that wants the result waits for the wake itself
/// (`Harness::wait_for_wake`).
#[derive(Clone)]
pub struct Waker {
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Waker {
    /// Ask the window for a frame. Many wakes before that frame run it once, and the winit host
    /// sends one event to its loop for them.
    pub fn wake(&self) {
        (self.wake)();
    }
}

pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Waker {
    Waker {
        wake: Arc::new(wake),
    }
}

impl fmt::Debug for Waker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Waker").finish_non_exhaustive()
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::window::waker::{self, Waker};

    impl Waker {
        /// One no host hears.
        pub fn idle() -> Self {
            waker::new(|| {})
        }
    }
}
