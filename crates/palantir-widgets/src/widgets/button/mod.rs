//! The push button: a labeled, themed click target reporting pointer-button clicks.

pub(crate) mod button_face;
pub(crate) mod button_theme;

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::button::button_face::ButtonFace;
use crate::widgets::button::button_theme::ButtonTheme;
use crate::widgets::glyph::{Glyph, GlyphPaint};
use crate::widgets::valid;
use palantir_core::widget::{Activation, Recorder, Selection, Widget};
use palantir_core::{Align, Configure, Response, Sense, TextInput, TextWrap};

/// A clickable, themed rectangle under a label.
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::Button;
/// # enum Action { Save }
/// # fn demo(ui: &mut Ui<Action>) {
/// Button::new("Save").show(ui).on_click(ui, |_| Action::Save);
/// # }
/// ```
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Button<'a> {
    widget: Widget,
    style: Option<&'a ButtonTheme>,
    face: ButtonFace<'a>,
    selection: Selection,
}

impl<'a> Button<'a> {
    /// A button that says `label`.
    #[track_caller]
    pub fn new(label: impl Into<TextInput<'a>>) -> Self {
        Self {
            widget: Widget::new().sense(Sense::CLICK).focusable(true),
            style: None,
            face: ButtonFace {
                icon: None,
                label: label.into(),
                wrap: TextWrap::Truncate,
                align: Align::CENTER,
            },
            selection: Selection::Unselected,
        }
    }

    /// A button with no label, for one whose face [`Self::show_with`] paints.
    #[track_caller]
    pub fn unlabeled() -> Self {
        Self::new(TextInput::default())
    }

    /// Per-instance override of [`WidgetsTheme::button`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a ButtonTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// An icon before the label, [`ButtonTheme::gap`] apart from it: one of the registry, or one
    /// the app [draws](Glyph::Painted).
    pub fn icon(mut self, icon: impl Into<Glyph<'a>>) -> Self {
        self.face.icon = Some(icon.into());
        self
    }

    /// Label wrap policy for a width narrower than its line (default [`TextWrap::Truncate`]); a
    /// `Hug` button never narrows.
    pub const fn text_wrap(mut self, wrap: TextWrap) -> Self {
        self.face.wrap = wrap;
        self
    }

    /// Position of the label, with its [icon](Self::icon), inside the button's rect (unlike
    /// [`Configure::align`], which places the button).
    pub fn text_align(mut self, a: impl Into<Align>) -> Self {
        self.face.align = a.into();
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
        self.show_with(ui, |_, _| {})
    }

    /// Records the button, as [`Self::show`] does, with what `paint` draws over the label: in the
    /// button's own space, from its top left, handed the style the button's state resolved, so an
    /// icon takes the label's ink.
    ///
    /// # Panics
    ///
    /// When `paint` records a widget, as the button is a [`Leaf`](palantir_core::widget::Leaf)
    /// where it has no [icon](Self::icon).
    #[track_caller]
    pub fn show_with(mut self, ui: &mut Recorder, paint: impl GlyphPaint) -> Response {
        let response = self.widget.activation_response(ui, Activation::Button);
        let theme = ui.theme_part::<WidgetsTheme>();
        let slot = self.style.unwrap_or(&theme.button);
        let ambient = ui.theme().text;
        let plan = slot.plan(&response, self.selection, ambient);
        let look = self.widget.wear(ui, plan);
        self.face
            .record(ui, self.widget, response.id, &look, slot.gap, paint);
        response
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
