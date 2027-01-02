//! Semantic state for the field's draft: caret, selection and undo history.

use std::ops;

use crate::widgets::text_edit::history::History;
use crate::widgets::text_edit::unicode::floor_grapheme_boundary;
use palantir_core::TextPos;

#[derive(Clone, Default, Debug)]
pub struct EditState {
    pub caret: TextPos,
    /// Selection anchor; never `Some(caret.byte)`, so "selection live" is one `is_some()`.
    pub selection: Option<usize>,
    /// Byte the in-flight drag-select started from, which each of its frames selects from. Lives
    /// here so `normalize` repairs it with `caret` and `selection`.
    pub(super) drag_anchor: Option<usize>,
    /// The press that focused the field selects everything on its release, unless it
    /// selected something itself (a drag, a double click).
    pub(super) select_all_on_release: bool,
    /// The x a run of vertical moves aims at, so a pass through a short line does not drag the
    /// column left, as every editor keeps a goal column (cosmic-text's `Cursor::x_opt`, a
    /// browser's `<textarea>`).
    pub(super) goal: Option<GoalCol>,
    pub(super) history: History,
    /// Counts the edits made in the field, so the view sees one that left the caret in its place.
    pub(super) revision: u64,
    /// The buffer's characters, counted once a cap asks and kept exact by each edit's
    /// delta; `None` until then and after another text took its place.
    pub(super) char_count: Option<usize>,
}

/// The x a vertical move aims at, and the caret it left: a caret anything else moved, or an edit,
/// ends the run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GoalCol {
    pub(super) x: f32,
    pub(super) caret: TextPos,
}

impl EditState {
    /// The goal x of the run of vertical moves the caret is in, or `None` outside one.
    pub(super) fn goal_x(&self) -> Option<f32> {
        self.goal
            .filter(|goal| goal.caret == self.caret)
            .map(|goal| goal.x)
    }

    /// Another text stands in place of the one the history is of.
    pub(super) fn text_replaced(&mut self) {
        self.history.clear();
        self.char_count = None;
    }

    /// Select from `anchor` to `caret` (a bare caret when empty), keeping the "never
    /// `Some(caret.byte)`" invariant and ending the edit-coalesce group.
    pub(super) fn select_range(&mut self, anchor: usize, caret: TextPos) {
        self.selection = (anchor != caret.byte).then_some(anchor);
        self.caret = caret;
        self.history.break_group();
    }

    pub(super) fn select_all(&mut self, text: &str) {
        self.select_range(0, TextPos::downstream(text.len()));
    }

    pub fn selection_range(&self) -> Option<ops::Range<usize>> {
        let a = self.selection?;
        Some(a.min(self.caret.byte)..a.max(self.caret.byte))
    }

    /// Repair persisted byte offsets against the draft: clamp to `len`,
    /// walk back to a grapheme start, then collapse an empty selection. A caret that moved keeps no
    /// side.
    pub(super) fn normalize(&mut self, text: &str) {
        let repaired = |offset| floor_grapheme_boundary(text, offset);
        let byte = repaired(self.caret.byte);
        if byte != self.caret.byte {
            self.caret = TextPos::downstream(byte);
        }
        self.selection = self.selection.map(repaired);
        self.drag_anchor = self.drag_anchor.map(repaired);
        if self.selection == Some(self.caret.byte) {
            self.selection = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::widgets::text_edit::edit_state::EditState;
    use palantir_core::TextPos;

    /// A caret inside a grapheme cluster or code point moves to its start, past the end it clamps,
    /// and one that moved loses its side.
    #[test]
    fn normalize_repairs_offsets_to_grapheme_starts() {
        for (text, offset, repaired) in [
            ("e\u{301}", 1, TextPos::downstream(0)),
            ("ae\u{301}b", 2, TextPos::downstream(1)),
            ("\u{1f44d}\u{1f3fd}", 4, TextPos::downstream(0)),
            ("é", 1, TextPos::downstream(0)),
            ("abc", 9, TextPos::downstream(3)),
            ("abc", 2, TextPos::upstream(2)),
        ] {
            let mut state = EditState {
                caret: TextPos::upstream(offset),
                ..EditState::default()
            };
            state.normalize(text);
            assert_eq!(state.caret, repaired, "{text:?} at {offset}");
        }
    }
}
