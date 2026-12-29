//! [`Frame`]: a frame about to be recorded, whose settings open its `Ui`.

use std::ops::Deref;

use crate::ui::Ui;
use crate::ui::window::Window;
use crate::ui::window_settings::WindowSettings;

/// A frame about to be recorded. Derefs to the [`Window`] as its last frame left it, whose
/// [token](Window::token) says which one the frame is for. Its [settings](WindowSettings) are the
/// one way to its [`Ui`], so a widget ahead of them, or settings said twice, does not compile:
///
/// ```compile_fail,E0308
/// # use palantir_core::{Frame, Ui};
/// # fn save_button<A>(ui: &mut Ui<A>) {}
/// fn record<A>(frame: Frame<'_, A>) {
///     save_button(frame);
/// }
/// ```
///
/// ```compile_fail,E0382
/// # use palantir_core::{Frame, WindowSettings};
/// fn record<A>(frame: Frame<'_, A>) {
///     frame.begin(WindowSettings::default());
///     frame.begin(WindowSettings::default());
/// }
/// ```
#[derive(Debug)]
pub struct Frame<'a, A>(&'a mut Ui<A>);

impl<'a, A> Frame<'a, A> {
    pub(crate) const fn new(ui: &'a mut Ui<A>) -> Self {
        Self(ui)
    }

    /// Open the record under the settings the window holds, for an app with none of its own.
    #[doc(hidden)]
    pub const fn keep(self) -> &'a mut Ui<A> {
        self.0
    }

    /// Take `settings` as the window's and open its record.
    pub fn begin(self, settings: WindowSettings) -> &'a mut Ui<A> {
        self.0.recorder.window.parts.apply_settings(settings);
        self.0
    }
}

impl<A> Deref for Frame<'_, A> {
    type Target = Window;

    fn deref(&self) -> &Window {
        self.0
    }
}
