//! [`TextEvent`]: what a text field makes, and the rows that read its text.

use crate::primitives::input::interaction::response::Response;
use crate::ui::Ui;
use crate::ui::edit_end::EditEnd;
use crate::ui::routing::to_action::ToAction;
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
    /// A row that hands over the text of the field as it makes `on`.
    fn text_row<A: 'static>(
        self,
        ui: &mut Ui<A>,
        on: TextEvent,
        map: impl ToAction<String, A>,
    ) -> Self {
        let id = self.id;
        self.event_row(ui, move |event, window| {
            if *event != on {
                return None;
            }
            TextEdit::draft(window, id).map(|text| map(text.to_owned()))
        })
    }

    /// Each edit of the text, for a value that follows it as it is typed.
    pub fn on_change<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<String, A>) -> Self {
        self.text_row(ui, TextEvent::Changed, map)
    }

    /// The text once an edit that changed it is done, for a value taken whole.
    pub fn on_commit<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<String, A>) -> Self {
        self.text_row(ui, TextEvent::Committed, map)
    }

    /// The end of an edit, whether it changed the text or not: a search field's Enter runs what it
    /// found, its Escape closes it.
    pub fn on_end<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<EditEnd, A>) -> Self {
        self.event_row(ui, move |event, _| match *event {
            TextEvent::Ended(end) => Some(map(end)),
            TextEvent::Changed | TextEvent::Committed => None,
        })
    }
}
