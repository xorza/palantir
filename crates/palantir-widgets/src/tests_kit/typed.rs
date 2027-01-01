//! [`Typed`]: what a text field gave a test's app.

use crate::tests_kit::harness_kit::{Moves, Ui};
use crate::widgets::text_edit::text_event::TextEvent;
use palantir_core::{EditEnd, Response};

/// What a field gave a test's app, which takes each change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Typed {
    Changed(String),
    Committed(String),
    Ended(EditEnd),
}

impl Typed {
    /// Give each event of the field `shown` as one of these.
    pub(crate) fn rows(shown: Response<TextEvent>, ui: &mut Ui<Self>) -> Response<TextEvent> {
        shown
            .on_change(ui, Self::Changed)
            .on_commit(ui, Self::Committed)
            .on_end(ui, Self::Ended)
    }
}

impl Moves<String> for Typed {
    fn apply(&self, text: &mut String) {
        if let Self::Changed(changed) = self {
            text.clone_from(changed);
        }
    }
}
