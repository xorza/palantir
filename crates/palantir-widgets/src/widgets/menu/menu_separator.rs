//! The rule a context menu draws between groups of rows.

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::separator::Separator;
use crate::widgets::separator::separator_theme::SeparatorTheme;
use crate::widgets::valid;
use palantir_core::widget::{Recorder, Widget};
use palantir_core::{Configure, Response};

/// The rule between menu groups: a [`crate::Separator`] wearing
/// [`crate::WidgetsTheme::menu`]'s `separator` slot.
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::MenuSeparator;
/// # fn demo<A>(ui: &mut Ui<A>) {
/// MenuSeparator::new().show(ui);
/// # }
/// ```
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct MenuSeparator<'a> {
    separator: Separator<'a>,
    style: Option<&'a SeparatorTheme>,
}

impl<'a> MenuSeparator<'a> {
    /// A rule in the look of [`WidgetsTheme::menu`]'s `separator`, unless
    /// [`Self::style`] names another.
    #[track_caller]
    pub fn new() -> Self {
        Self {
            separator: Separator::horizontal(),
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::menu`]'s `separator`.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a SeparatorTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Record the rule. Senses nothing.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        // A handle, not a borrow: `Separator::style` holds the reference across `show`'s `&mut
        // Ui`, and this may point into the `Ui`'s theme.
        let ui_theme = ui.theme_part::<WidgetsTheme>();
        let style = self.style.unwrap_or(&ui_theme.menu.separator);
        self.separator.style(style).show(ui)
    }
}

impl Configure for MenuSeparator<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.separator.configure()
    }
}
