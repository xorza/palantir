//! [`StageAction`], what a feature's stage and its knobs give.

use std::fmt::{self, Debug, Formatter};

use palantir::Commands;

use crate::action::Action;
use crate::app_state::AppState;

/// A change of a demo, made ahead of the record. A closure where an app of its own names its
/// actions in an enum, as the samples here do: a knob sets a field of whichever demo it is drawn
/// for, so a case for each would only say the field again.
pub struct StageAction(Box<Change>);

type Change = dyn FnOnce(&mut AppState, &mut Commands<Action>);

impl Debug for StageAction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("StageAction")
    }
}

impl StageAction {
    pub(crate) fn new(change: impl FnOnce(&mut AppState, &mut Commands<Action>) + 'static) -> Self {
        Self(Box::new(change))
    }

    pub(crate) fn apply(self, app: &mut AppState, commands: &mut Commands<Action>) {
        (self.0)(app, commands);
    }
}
