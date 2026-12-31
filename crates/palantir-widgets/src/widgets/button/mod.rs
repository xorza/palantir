//! The push button: a labeled, themed leaf reporting pointer-button clicks.

pub(crate) mod button_theme;

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::button::button_theme::ButtonTheme;
use palantir_core::widget::{Activation, Leaf, Recorder, Selection, Widget};
use palantir_core::{
    Align, Configure, InnerResponse, Recording, Response, Sense, Shape, TextInput, TextStyle,
    TextWrap,
};

/// A clickable, themed rectangle carrying an optional label.
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::Button;
/// # enum Action { Save }
/// # fn demo(ui: &mut Ui<Action>) {
/// Button::new().label("Save").show(ui).on_click(ui, |_| Action::Save);
/// # }
/// ```
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Button<'a> {
    widget: Widget,
    style: Option<&'a ButtonTheme>,
    label: TextInput<'a>,
    label_align: Align,
    label_wrap: TextWrap,
    selection: Selection,
}

impl<'a> Button<'a> {
    #[track_caller]
    /// A button.
    pub fn new() -> Self {
        Self {
            widget: Widget::new().sense(Sense::CLICK).focusable(true),
            style: None,
            label: TextInput::default(),
            label_align: Align::CENTER,
            label_wrap: TextWrap::Truncate,
            selection: Selection::Unselected,
        }
    }

    /// Per-instance override of [`WidgetsTheme::button`].
    pub fn style(mut self, s: impl Into<Option<&'a ButtonTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Label text.
    pub fn label(mut self, label: impl Into<TextInput<'a>>) -> Self {
        self.label = label.into();
        self
    }

    /// Label wrap policy for a width narrower than its line (default [`TextWrap::Truncate`]); a
    /// `Hug` button never narrows.
    pub const fn text_wrap(mut self, wrap: TextWrap) -> Self {
        self.label_wrap = wrap;
        self
    }

    /// Label position inside the button's rect (unlike [`Configure::align`], which places the
    /// button).
    pub fn text_align(mut self, a: impl Into<Align>) -> Self {
        self.label_align = a.into();
        self
    }

    /// Whether the button shows its on state, as WAI-ARIA's `aria-pressed` does: it then wears
    /// [`ButtonTheme::selected`]. A click reports as on any button; the caller changes the state.
    /// Default `false`.
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selection = if selected {
            Selection::Selected
        } else {
            Selection::Unselected
        };
        self
    }

    /// Space and Enter on a focused button are one left click (WAI-ARIA), so an
    /// [`on_click`](Response::on_click) row takes the keyboard too.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        self.show_with(ui, |_, _| {}).response
    }

    /// [`Self::show`], then `body` after the label: it adds shapes in the button's own space,
    /// with the text style the button's state resolved, so an icon takes the label's ink.
    ///
    /// # Panics
    ///
    /// When `body` records a widget, as the button is a [`Leaf`].
    #[track_caller]
    pub fn show_with<U: Recording, R>(
        mut self,
        ui: &mut U,
        body: impl FnOnce(&mut U, &TextStyle) -> R,
    ) -> InnerResponse<R> {
        let response = self
            .widget
            .activation_response(ui.recorder(), Activation::Button);
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let slot = self.style.unwrap_or(&theme.button);
        let ambient = ui.recorder().theme().text;
        let plan = slot.plan(&response, self.selection, ambient);
        let look = self.widget.wear(ui.recorder(), plan);
        let label = self.label;
        let label_align = self.label_align;
        let label_wrap = self.label_wrap;

        let inner = self.widget.record(ui, Some(&look.chrome), Leaf, |ui| {
            if !label.is_empty() {
                ui.recorder().add_shape(
                    Shape::text(label, look.text.font())
                        .wrap(label_wrap)
                        .align(label_align),
                    look.text.color,
                );
            }
            body(ui, &look.text)
        });
        InnerResponse { response, inner }
    }
}

impl Configure for Button<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
