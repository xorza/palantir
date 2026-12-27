//! [`LoadedTheme`]: a theme whose effects are loaded, as a window's settings hold one.

use std::rc::Rc;

use crate::theme::Theme;

/// A theme a window can show: every effect it names is loaded, as
/// [`Assets::load_theme`](crate::Assets::load_theme), the one way to make one, checks. A clone
/// shares it. The default is the stock theme of the scheme whose slot holds it
/// ([`Theme::stock`]).
#[derive(Clone, Debug, Default)]
pub struct LoadedTheme(Option<Rc<Theme>>);

impl LoadedTheme {
    pub(crate) const fn new(theme: Rc<Theme>) -> Self {
        Self(Some(theme))
    }

    /// The theme, `None` for the stock one.
    pub(crate) const fn get(&self) -> Option<&Rc<Theme>> {
        self.0.as_ref()
    }
}
