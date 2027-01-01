//! The box-and-label boolean toggle and its pair of click responses.

pub(crate) mod checkbox_theme;

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::checkbox::checkbox_theme::CheckboxTheme;
use crate::widgets::edit::Edit;
use crate::widgets::tick;
use crate::widgets::toggle_row;
use crate::widgets::toggle_row::{ToggleFace, ToggleRow};
use crate::widgets::valid;
use palantir_core::widget::{Recorder, Widget};
use palantir_core::{Configure, Response, TextInput};

/// Boolean toggle of a bool the app keeps. A click on the row or Space flips it, which
/// [`on_change`](palantir_core::Response::on_change) hands over:
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::Checkbox;
/// enum Action { Grid(bool) }
///
/// fn grid(ui: &mut Ui<Action>, on: bool) {
///     Checkbox::new(on).label("Grid").show(ui).on_change(ui, Action::Grid);
/// }
/// ```
///
/// An HStack of [box, label], one `Sense::CLICK` target; the parts are `id.with("box")` and
/// `id.with("label")`, stable across sibling insertions. Visuals come from `theme.checkbox`
/// ([`crate::CheckboxTheme`]).
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Checkbox<'a> {
    row: ToggleRow<'a>,
    on: bool,
    style: Option<&'a CheckboxTheme>,
}

impl<'a> Checkbox<'a> {
    /// A box, checked while `on`.
    #[track_caller]
    pub fn new(on: bool) -> Self {
        Self {
            row: ToggleRow::new(),
            on,
            style: None,
        }
    }

    /// The text drawn right of the box. Empty (default) records no text child.
    pub fn label(mut self, label: impl Into<TextInput<'a>>) -> Self {
        self.row.label = label.into();
        self
    }

    /// Per-instance override of [`WidgetsTheme::checkbox`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a CheckboxTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Record the row. A flip changes and commits at once.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<bool>> {
        // An `Rc` bump, so the slot outlives the `&mut Recorder`.
        let theme = ui.theme_part::<WidgetsTheme>();
        let slot = self.style.unwrap_or(&theme.checkbox);
        let face = ToggleFace::square(&slot.toggle);
        let on = self.on;
        self.row.show_flip(ui, face, on, |ui, _| {
            if on {
                let side = toggle_row::box_side(&slot.toggle);
                let color = slot.toggle.indicator;
                tick::paint(ui, slot.check_points, side, slot.check_width, color);
            }
        })
    }
}

impl Configure for Checkbox<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.row.widget.configure()
    }
}

#[cfg(test)]
mod tests;
