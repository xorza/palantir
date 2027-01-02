//! The app's own identity for one window.

/// Caller-chosen opaque identity for a window, given at
/// [`Commands::open_window`](crate::Commands::open_window) or
/// `WinitHost::builder` and handed back to
/// [`App::record`](crate::App::record); Palantir only stores and compares it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WindowToken(pub u64);
