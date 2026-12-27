//! [`TextEvent`]: what a text field makes, and the rows that read its text.

use crate::primitives::input::interaction::response::Response;
use crate::ui::Ui;
use crate::ui::edit_end::EditEnd;
use crate::ui::row_maps::Made;
use crate::widgets::text_edit::TextEdit;

/// What the person did to the text of a [`TextEdit`] or an
/// [`EditableLabel`](crate::EditableLabel). It holds no text: a key in a long one would copy it.
/// [`on_change`](Response::on_change) and [`on_commit`](Response::on_commit) hand it over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEvent {
    /// The text is another one: a key, a paste, an undo.
    Changed,
    /// An edit that changed the text is done: Enter in a single-line field, a blur, or a shortcut or
    /// a close request that [has the open edit commit](crate::OpenEdit), after which it goes on.
    Committed,
    /// The edit ended; what it changed is committed ahead of this.
    Ended(EditEnd),
}

impl TextEvent {
    /// The text of the field that `made` this event, to own; `None` where it made another.
    fn text_of(self, made: Made<'_>) -> Option<String> {
        if made.event.downcast_ref() != Some(&self) {
            return None;
        }
        TextEdit::draft(made.window, made.by).map(str::to_owned)
    }
}

/// The rows of a text field:
///
/// ```
/// # use palantir::{TextEdit, Ui};
/// enum Action { Rename(String) }
///
/// fn name(ui: &mut Ui<Action>, name: &str) {
///     TextEdit::new(name).show(ui).on_commit(ui, Action::Rename);
/// }
/// ```
#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl Response<TextEvent> {
    /// Each edit of the text, for a value that follows it as it is typed.
    pub fn on_change<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(String) -> A + 'static,
    ) -> Self {
        self.event_row(ui, move |made| TextEvent::Changed.text_of(made).map(&map))
    }

    /// The text once an edit that changed it is done, for a value taken whole.
    pub fn on_commit<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(String) -> A + 'static,
    ) -> Self {
        self.event_row(ui, move |made| TextEvent::Committed.text_of(made).map(&map))
    }

    /// The end of an edit, whether it changed the text or not: a search field's Enter runs what it
    /// found, its Escape closes it.
    pub fn on_end<A: 'static>(self, ui: &mut Ui<A>, map: impl Fn(EditEnd) -> A + 'static) -> Self {
        self.event_row(ui, move |made| match *made.event.downcast_ref()? {
            TextEvent::Ended(end) => Some(map(end)),
            TextEvent::Changed | TextEvent::Committed => None,
        })
    }
}
