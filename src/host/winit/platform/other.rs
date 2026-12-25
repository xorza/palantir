//! The windowed host on every target without its own file.

use std::time::Duration;

use glam::IVec2;
use winit::dpi::{PhysicalPosition, Position};
use winit::event_loop::EventLoopBuilder;
use winit::window::{Window as WinitWindow, WindowAttributes};

use crate::host::winit::input::wheel_steps::WheelSteps;
use crate::host::winit::quit_answer::QuitReply;
use crate::host::winit::system_report::DesktopSettings;
use crate::primitives::reduction::Reduction;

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

/// One line per notch: no scroll setting is assumed.
pub(super) fn wheel_steps() -> WheelSteps {
    WheelSteps::default()
}

/// Nothing to do: turning winit's input method off is all that is known to end a composition.
pub(super) const fn discard_composition(_window: &WinitWindow) {}

/// Bring `window`, not minimized, before the person.
pub(super) fn bring_to_front(window: &WinitWindow) {
    window.focus_window();
}

/// No system setting or memory pressure is read here: the watch reports none and holds nothing.
#[derive(Debug)]
pub(super) struct SystemWatch;

impl SystemWatch {
    /// Follow nothing: the fallback shows, power stays full, and no warning or quit request comes.
    pub(super) fn follow(
        _on_desktop: impl Fn(DesktopSettings) + Send + Sync + 'static,
        _on_power: impl Fn(Reduction) + Send + Sync + 'static,
        _on_low_memory: impl Fn() + Send + Sync + 'static,
        _on_quit: impl Fn(QuitReply) + Send + 'static,
    ) -> Self {
        Self
    }
}

#[cfg(test)]
pub(super) mod test_internals {
    use winit::event_loop::EventLoopBuilder;

    /// Nothing to allow: the platform's event loop takes no thread setting.
    pub(crate) const fn any_thread<T: 'static>(_builder: &mut EventLoopBuilder<T>) {}
}
