//! The box-and-label boolean toggle and its pair of click responses.

use std::rc::Rc;

use crate::primitives::input::interaction::response::Response;
use crate::primitives::paint::line_style::{LineCap, LineJoin};
use crate::primitives::paint::stroke::Stroke;
use crate::primitives::text::text_input::TextInput;
use crate::shape::Shape;
use crate::theme::checkbox::CheckboxTheme;
use crate::theme::toggle::ToggleTheme;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widgets::toggle_row::{ToggleBox, ToggleFace, ToggleRow};

/// Boolean toggle of a bool the app keeps. A click on the row or Space flips it, which
/// [`on_change`](crate::Response::on_change) hands over:
///
/// ```
/// # use palantir::{Checkbox, Ui};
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

    /// Per-instance override of [`Theme::checkbox`](crate::Theme::checkbox).
    pub fn style(mut self, s: impl Into<Option<&'a CheckboxTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Record the row. A flip changes and commits at once.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<bool>> {
        // An `Rc` bump, so the slot outlives the `&mut Recorder`.
        let theme = Rc::clone(ui.theme());
        let slot = self.style.unwrap_or(&theme.checkbox);
        self.row.show_flip::<Check>(ui, slot, self.on)
    }
}

impl Configure for Checkbox<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.row.widget.configure()
    }
}

#[derive(Debug)]
struct Check;

impl ToggleFace for Check {
    type Theme = CheckboxTheme;

    fn shared(theme: &CheckboxTheme) -> &ToggleTheme {
        &theme.toggle
    }

    fn pill(_: &CheckboxTheme) -> Option<f32> {
        None
    }

    fn paint(ui: &mut Recorder, ToggleBox { theme, checked, .. }: ToggleBox<'_, CheckboxTheme>) {
        if checked {
            ui.add_shape(
                Shape::polyline(&theme.check_polyline()),
                Stroke::new(theme.toggle.indicator, theme.check_stroke())
                    .with_cap(LineCap::Round)
                    .with_join(LineJoin::Round),
            );
        }
    }
}

#[cfg(test)]
mod tests;
