//! [`Frame`]: a frame about to be recorded, whose settings open its `Ui`.

use crate::ui::Ui;
use crate::ui::window_settings::WindowSettings;
use crate::window::window_token::WindowToken;

/// A frame about to be recorded. Its [settings](WindowSettings) are the one way to its [`Ui`], so a
/// widget ahead of them, or settings said twice, does not compile:
///
/// ```compile_fail,E0308
/// # use palantir::{Button, Frame};
/// fn record(frame: Frame<'_>) {
///     Button::new().label("Save").show(frame);
/// }
/// ```
///
/// ```compile_fail,E0382
/// # use palantir::{Frame, WindowSettings};
/// fn record(frame: Frame<'_>) {
///     frame.begin(WindowSettings::default());
///     frame.begin(WindowSettings::default());
/// }
/// ```
#[derive(Debug)]
pub struct Frame<'a>(&'a mut Ui);

impl<'a> Frame<'a> {
    pub(crate) const fn new(ui: &'a mut Ui) -> Self {
        Self(ui)
    }

    /// The window the frame is for.
    pub const fn token(&self) -> WindowToken {
        self.0.token()
    }

    /// The window as its last frame left it, to read what its settings go by.
    pub const fn ui(&self) -> &Ui {
        self.0
    }

    /// Open the record under the settings the window holds, for an app with none of its own.
    pub(crate) const fn keep(self) -> &'a mut Ui {
        self.0
    }

    /// Take `settings` as the window's and open its record.
    pub fn begin(self, settings: WindowSettings) -> &'a mut Ui {
        self.0.apply_settings(settings);
        self.0
    }
}
