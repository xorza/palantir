//! [`TextEditState`]: the draft a field edits, and the session it does so in.

use std::time::Duration;

use crate::widgets::text_edit::composition::Composition;
use crate::widgets::text_edit::edit_state::EditState;
use crate::widgets::text_edit::editor::{EditRules, Editor};
use crate::widgets::text_edit::text_event::TextEvent;
use crate::widgets::text_edit::unicode;
use crate::widgets::text_edit::view_state::ViewState;
use palantir_core::{EditEnd, Rect, TextPos};

#[derive(Clone, Default, Debug)]
pub struct TextEditState {
    pub edit: EditState,
    /// The text the field shows and edits.
    pub(super) draft: String,
    /// The app's value as the last record gave it.
    pub(super) cur: String,
    /// What a commit is a change from: the draft as it last followed the value or was committed.
    base: String,
    hold: DraftHold,
    pub(super) session: Session,
    /// The focus that began the session came in this frame, so a press in it brought it.
    pub(super) fresh: bool,
    pub(super) view: ViewState,
    /// Selection wash, retained so a held drag allocates once. Kept here, not in `ViewState`,
    /// so its borrow stays disjoint from `ViewState::update`.
    pub selection_rects: Vec<Rect>,
    /// An interned placeholder copied out of the arena, so the record can measure it under
    /// `&mut Recorder`.
    pub(super) placeholder: String,
    pub(super) composition: Composition,
}

/// Whether the text of a field is being edited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Session {
    #[default]
    Closed,
    /// It was asked for, of a widget that shows a field only for a session: the next record that
    /// gives the field the focus begins it, and one that does not drops it.
    Asked,
    /// The field took the focus, and has not lost it but to its own menu.
    Open,
}

/// What keeps a field's draft from its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum DraftHold {
    /// Nothing: the draft follows the value.
    #[default]
    Following,
    /// The draft holds an edit the value does not have.
    Edited,
    /// The edit was committed: the draft stands until the value moves, by the app's adoption of it or
    /// by anything else.
    Committed,
}

impl TextEditState {
    /// Read the app's value, on one line unless `multiline`, and bring the draft to it where nothing
    /// holds it.
    pub(super) fn read_cur(&mut self, cur: &str, multiline: bool) {
        // Behind the old value, to compare the two with no buffer of their own.
        let old = self.cur.len();
        if multiline {
            self.cur.push_str(cur);
        } else {
            unicode::push_single_line(&mut self.cur, cur);
        }
        let moved = self.cur[..old] != self.cur[old..];
        self.cur.drain(..old);
        let adopted = match self.hold {
            DraftHold::Following => true,
            DraftHold::Edited => self.draft == self.cur,
            DraftHold::Committed => moved,
        };
        if adopted {
            self.hold = DraftHold::Following;
            self.follow_cur();
        }
    }

    /// Bring the draft to the value, the one way anything but an edit changes it, so the undo
    /// history ends here. A text selected whole, as a field that selects on focus shows it,
    /// is selected anew, so the first key still replaces it.
    fn follow_cur(&mut self) {
        if self.draft == self.cur {
            return;
        }
        let whole =
            !self.draft.is_empty() && self.edit.selection_range() == Some(0..self.draft.len());
        self.draft.clone_from(&self.cur);
        self.base.clone_from(&self.cur);
        if whole {
            self.edit.selection = Some(0);
            self.edit.caret = TextPos::downstream(self.draft.len());
        }
        self.edit.text_replaced();
        self.edit.normalize(&self.draft);
    }

    pub(super) fn in_session(&self) -> bool {
        self.session == Session::Open
    }

    /// Begin a session over the value, all of it selected where `select_all` says.
    pub(super) fn begin(&mut self, select_all: bool) {
        debug_assert!(!self.in_session(), "a session begins once");
        self.session = Session::Open;
        self.base.clone_from(&self.draft);
        if select_all {
            self.edit.select_all(&self.draft);
        }
    }

    /// [`Self::begin`] over `value`, for a field that opens ahead of its first record.
    pub(super) fn open(&mut self, value: &str) {
        self.hold = DraftHold::Following;
        self.cur.clear();
        self.cur.push_str(value);
        self.follow_cur();
        self.begin(true);
    }

    /// Run `act` over the draft, which an edit holds from the value.
    pub(super) fn act(
        &mut self,
        rules: EditRules,
        now: Duration,
        events: &mut Vec<TextEvent>,
        act: impl FnOnce(&mut Editor<'_>),
    ) {
        self.edit.normalize(&self.draft);
        let mut editor = Editor::new(&mut self.draft, &mut self.edit, rules, now);
        act(&mut editor);
        editor.normalize();
        if editor.edited() {
            self.hold = if self.draft == self.cur {
                DraftHold::Following
            } else {
                DraftHold::Edited
            };
            events.push(TextEvent::Changed);
        }
    }

    /// Hand over the draft where it changed since the last time; the edit goes on.
    pub(super) fn commit(&mut self, events: &mut Vec<TextEvent>) {
        if self.draft == self.base {
            return;
        }
        self.base.clone_from(&self.draft);
        if self.hold == DraftHold::Edited {
            self.hold = DraftHold::Committed;
        }
        events.push(TextEvent::Committed);
    }

    /// End the session as `end` says: a cancel brings the draft back to the value, any other commits.
    pub(super) fn end(&mut self, end: EditEnd, events: &mut Vec<TextEvent>) {
        if end == EditEnd::Canceled {
            self.hold = DraftHold::Following;
            self.follow_cur();
        } else {
            self.commit(events);
        }
        self.abandon();
        events.push(TextEvent::Ended(end));
    }

    /// Drop the session, asked for or open, with nothing committed; the next record brings the draft
    /// to the value.
    pub(super) const fn abandon(&mut self) {
        self.session = Session::Closed;
        self.fresh = false;
        self.hold = DraftHold::Following;
        self.edit.drag_anchor = None;
        self.edit.select_all_on_release = false;
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::widgets::text_edit::field_state::TextEditState;

    impl TextEditState {
        /// The draft, where the last record gave another value than it.
        pub(crate) fn untaken(&self) -> Option<&str> {
            (self.draft != self.cur).then_some(self.draft.as_str())
        }
    }
}
