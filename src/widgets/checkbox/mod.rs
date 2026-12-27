//! The box-and-label boolean toggle and its pair of click responses.

use crate::primitives::identity::icon_handle::IconHandle;
use crate::primitives::paint::line_style::{LineCap, LineJoin};
use crate::primitives::paint::stroke::Stroke;
use crate::primitives::text::text_input::TextInput;
use crate::shape::Shape;
use crate::theme::checkbox::CheckboxTheme;
use crate::theme::toggle::ToggleTheme;
use crate::ui::recorder::Recorder;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widgets::toggle_row::{Settled, ToggleBox, ToggleFace, ToggleRow};
use std::rc::Rc;

/// Boolean toggle over a `&mut bool` the owner controls (as egui). Clicking the row flips it.
///
/// An HStack of [box, label], one `Sense::CLICK` target; the parts are `id.with("box")` and
/// `id.with("label")`, stable across sibling insertions. Visuals come from `theme.checkbox`
/// ([`crate::CheckboxTheme`]).
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Checkbox<'a> {
    row: ToggleRow<'a>,
    value: &'a mut bool,
    style: Option<&'a CheckboxTheme>,
}

impl<'a> Checkbox<'a> {
    /// A box bound to `value`, which a click flips.
    #[track_caller]
    pub fn new(value: &'a mut bool) -> Self {
        Self {
            row: ToggleRow::new(),
            value,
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

    /// Record the row and report whether this frame flipped the bool. A flip commits at once
    /// (`committed == changed`).
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> ValueResponse {
        // An `Rc` bump, so the slot outlives the `&mut Recorder`.
        let theme = Rc::clone(ui.theme());
        let slot = self.style.unwrap_or(&theme.checkbox);
        self.row
            .show(ui, slot, Check(self.value), None::<IconHandle>)
    }
}

impl Configure for Checkbox<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.row.widget.configure()
    }
}

#[derive(Debug)]
struct Check<'a>(&'a mut bool);

impl ToggleFace for Check<'_> {
    type Theme = CheckboxTheme;

    fn shared(theme: &CheckboxTheme) -> &ToggleTheme {
        &theme.toggle
    }

    fn settle(self, activated: bool) -> Settled {
        Settled::flip(self.0, activated)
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
