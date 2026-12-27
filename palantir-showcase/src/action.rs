//! [`Action`], what a row of the tour gives, and the [`Ui`] that names it.

use std::fmt::{self, Debug, Formatter};

use palantir::Commands;

use crate::app_state::AppState;

/// A change of the tour's state, made ahead of the record. A closure where an app of its own names
/// its actions in an enum: each knob of the tour's pages sets a field and means nothing more, so a
/// name for each would only say the field again.
pub struct Action(Box<Change>);

type Change = dyn FnOnce(&mut AppState, &mut Commands<Action>);

impl Debug for Action {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("Action")
    }
}

impl Action {
    /// A change of what the whole tour shares.
    pub(crate) fn app(change: impl FnOnce(&mut AppState) + 'static) -> Self {
        Self::asking(|app, _| change(app))
    }

    /// A change of a page's own state, an `S`.
    pub(crate) fn page<S: Default + 'static>(change: impl FnOnce(&mut S) + 'static) -> Self {
        Self::app(|app| change(app.pages.state()))
    }

    /// A page's own field takes `value`, as a widget over it hands it.
    pub(crate) fn set<S: Default + 'static, T: 'static>(
        field: fn(&mut S) -> &mut T,
        value: T,
    ) -> Self {
        Self::page(move |state| *field(state) = value)
    }

    /// A change that also asks something of the window.
    pub(crate) fn asking(
        change: impl FnOnce(&mut AppState, &mut Commands<Self>) + 'static,
    ) -> Self {
        Self(Box::new(change))
    }

    pub(crate) fn run(self, app: &mut AppState, commands: &mut Commands<Self>) {
        (self.0)(app, commands);
    }
}

pub(crate) type Ui = palantir::Ui<Action>;
