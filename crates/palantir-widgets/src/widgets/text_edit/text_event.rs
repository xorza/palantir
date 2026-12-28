//! [`TextEvent`]: what a text field makes.

use crate::widgets::text_edit::TextEdit;
use palantir_core::widget::{EndEvent, ValueEvent};
use palantir_core::{EditEnd, WidgetId, Window};

/// What the person did to the text of a [`TextEdit`] or an
/// [`EditableLabel`](crate::EditableLabel). It holds no text: a key in a long one would copy it.
/// [`on_change`](palantir_core::Response::on_change) and
/// [`on_commit`](palantir_core::Response::on_commit) hand it over:
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::TextEdit;
/// enum Action { Rename(String) }
///
/// fn name(ui: &mut Ui<Action>, name: &str) {
///     TextEdit::new(name).show(ui).on_commit(ui, Action::Rename);
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEvent {
    /// The text is another one: a key, a paste, an undo.
    Changed,
    /// An edit that changed the text is done: Enter in a single-line field, a blur, or a shortcut or
    /// a close request that [has the open edit commit](palantir_core::OpenEdit), after which it
    /// goes on.
    Committed,
    /// The edit ended; what it changed is committed ahead of this.
    Ended(EditEnd),
}

impl ValueEvent for TextEvent {
    type Value = String;

    fn changed(&self, id: WidgetId, window: &Window) -> Option<String> {
        match self {
            Self::Changed => TextEdit::draft(window, id).map(str::to_owned),
            Self::Committed | Self::Ended(_) => None,
        }
    }

    fn committed(&self, id: WidgetId, window: &Window) -> Option<String> {
        match self {
            Self::Committed => TextEdit::draft(window, id).map(str::to_owned),
            Self::Changed | Self::Ended(_) => None,
        }
    }
}

impl EndEvent for TextEvent {
    fn ended(&self) -> Option<EditEnd> {
        match *self {
            Self::Ended(end) => Some(end),
            Self::Changed | Self::Committed => None,
        }
    }
}
