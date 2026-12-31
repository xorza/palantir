//! [`LoadedTheme`]: a theme whose effects are loaded, as a window's settings hold one.

use std::rc::Rc;

use crate::theme::theme_set::ThemeSet;

/// A theme a window can show: every face of it shapes and every effect it names is loaded, as
/// [`Assets::load_theme`](crate::Assets::load_theme), the one way to make one, checks. A clone
/// shares it. The default is the stock theme of the scheme whose slot holds it
/// ([`BaseTheme::stock`](crate::BaseTheme::stock), and each part's
/// [`stock`](crate::widget::ThemePart::stock)).
#[derive(Clone, Debug, Default)]
pub struct LoadedTheme(Option<Rc<ThemeSet>>);

impl LoadedTheme {
    pub(crate) fn new(theme: ThemeSet) -> Self {
        Self(Some(Rc::new(theme)))
    }

    /// The theme, `None` for the stock one.
    pub(crate) fn get(&self) -> Option<&ThemeSet> {
        self.0.as_deref()
    }

    /// Whether both are one load of a theme, or both the stock one.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}
