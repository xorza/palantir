//! The rule a context menu draws between groups of rows.

use std::rc::Rc;

use crate::primitives::input::interaction::response::Response;
use crate::theme::separator::SeparatorTheme;
use crate::ui::recorder::Recorder;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widgets::separator::Separator;

/// The rule between menu groups: a [`crate::Separator`] wearing [`crate::Theme::menu`]'s
/// `separator` slot.
///
/// ```
/// # use palantir::{MenuSeparator, Ui};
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
    /// A rule in the look of [`Theme::menu`](crate::Theme::menu)'s `separator`, unless
    /// [`Self::style`] names another.
    #[track_caller]
    pub fn new() -> Self {
        Self {
            separator: Separator::horizontal(),
            style: None,
        }
    }

    /// Per-instance override of [`Theme::menu`](crate::Theme::menu)'s `separator`.
    pub fn style(mut self, s: impl Into<Option<&'a SeparatorTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Record the rule. Senses nothing.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        // A handle, not a borrow: `Separator::style` holds the reference across `show`'s `&mut
        // Ui`, and this may point into the `Ui`'s theme.
        let ui_theme = Rc::clone(ui.theme());
        let style = self.style.unwrap_or(&ui_theme.menu.separator);
        self.separator.style(style).show(ui)
    }
}

impl Configure for MenuSeparator<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.separator.configure()
    }
}
