//! The windowed host on every target without its own file.

use std::time::Duration;

use glam::IVec2;
use winit::dpi::{PhysicalPosition, Position};
use winit::event_loop::EventLoopBuilder;
use winit::keyboard::PhysicalKey;
use winit::window::{Window as WinitWindow, WindowAttributes};

use crate::host::winit::input::wheel_steps::WheelSteps;
use crate::host::winit::system_report::WatchSink;
use palantir_core::Key;

pub(super) const fn configure_event_loop<T: 'static>(_builder: &mut EventLoopBuilder<T>) {}

/// Nothing to apply.
pub(super) const fn with_app_id(
    attrs: WindowAttributes,
    _app_id: Option<&str>,
) -> WindowAttributes {
    attrs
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

/// No double-click time is assumed: palantir's default holds.
pub(super) const DOUBLE_CLICK_FALLBACK: Option<Duration> = None;

/// Windows' stock setting, as Qt takes on a system that states none. No desktop's is read here.
pub(super) const fn wheel_steps(_desktop: Option<u16>) -> WheelSteps {
    WheelSteps {
        vertical_lines: Some(3.0),
        horizontal_lines: 3.0,
    }
}

/// Alt composes no character here, so winit's key stands.
pub(super) const fn key_under_shift(_physical: PhysicalKey) -> Option<Key> {
    None
}

/// Nothing to do: turning winit's input method off is all that is known to end a composition.
pub(super) const fn discard_composition(_window: &WinitWindow) {}

/// Have the input method, on in `window`, start anew for another field: off and on, which ends the
/// composition ([`discard_composition`]).
pub(super) fn restart_ime(window: &WinitWindow) {
    window.set_ime_allowed(false);
    window.set_ime_allowed(true);
}

/// Bring `window`, not minimized, before the person.
pub(super) fn bring_to_front(window: &WinitWindow) {
    window.focus_window();
}

/// No system setting or memory pressure is read here: the watch reports none and holds nothing.
#[derive(Debug)]
pub(super) struct SystemWatch;

impl SystemWatch {
    /// Follow nothing: the fallback shows, power stays full, and no warning or quit request comes.
    pub(super) fn follow(_send: impl WatchSink) -> Self {
        Self
    }
}

#[cfg(test)]
pub(super) mod test_internals {
    use winit::event_loop::EventLoopBuilder;

    /// Nothing to allow: the platform's event loop takes no thread setting.
    pub(crate) const fn any_thread<T: 'static>(_builder: &mut EventLoopBuilder<T>) {}
}
