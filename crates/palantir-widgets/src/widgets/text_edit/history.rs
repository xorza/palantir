//! The undo history: buffer edits grouped as a user thinks of them, and the redo stack an
//! undo builds.

use std::collections::VecDeque;
use std::time::Duration;

/// Caret + anchor as one comparable unit, stored either side of an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SelectionState {
    pub(super) caret: usize,
    pub(super) selection: Option<usize>,
}

/// One edit as borrowed parts, so [`History::record`] can extend the open group without copying.
#[derive(Clone, Copy, Debug)]
pub(super) struct EditParts<'a> {
    pub(super) start: usize,
    pub(super) removed: &'a str,
    pub(super) inserted: &'a str,
    pub(super) before: SelectionState,
    pub(super) after: SelectionState,
}

/// One undoable buffer edit, replayed by [`Editor`](crate::widgets::text_edit::editor::Editor).
#[derive(Clone, Debug)]
pub(super) struct EditDelta {
    pub(super) start: usize,
    pub(super) removed: String,
    pub(super) inserted: String,
    pub(super) before: SelectionState,
    pub(super) after: SelectionState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditKind {
    Typing,
    Delete,
    /// Bulk edits (paste, cut, clear, newline insert); never coalesce.
    Other,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum HistoryStep {
    Undo,
    Redo,
}

const UNDO_LIMIT: usize = 128;

/// The most text, in bytes, the undo and redo stacks hold together, more only where the last edit
/// alone is larger: a paste of a megabyte costs a megabyte, and 128 of them would cost 128.
const HISTORY_BYTES_MAX: usize = 8 << 20;

/// The pause that closes a group, so a typed paragraph undoes in runs, not whole: Zed's
/// `Buffer::group_interval`, 300 ms.
const GROUP_PAUSE: Duration = Duration::from_millis(300);

/// The buffer's undo and redo stacks, and the group a next edit may extend.
///
/// A group of typing or deletes grows while its edits abut, come within [`GROUP_PAUSE`] of each
/// other and, for typing, stay inside one word and the space after it: a word typed after a
/// space starts its own, as VS Code's and GTK's undo stop at a word. Refused: a group that grows
/// until the caret moves, which undid a typed paragraph in one step.
#[derive(Clone, Default, Debug)]
pub(super) struct History {
    undo: VecDeque<EditDelta>,
    redo: Vec<EditDelta>,
    /// [`EditDelta::bytes`] of both stacks.
    bytes: usize,
    /// The last recorded edit, for coalescing; `None` once anything but an edit came between.
    last: Option<LastEdit>,
}

/// The kind and time of the last recorded edit.
#[derive(Clone, Copy, Debug)]
struct LastEdit {
    kind: EditKind,
    at: Duration,
}

impl EditDelta {
    fn from_parts(parts: EditParts<'_>) -> Self {
        Self {
            start: parts.start,
            removed: parts.removed.to_owned(),
            inserted: parts.inserted.to_owned(),
            before: parts.before,
            after: parts.after,
        }
    }

    /// The text it holds.
    const fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }

    /// Extend this delta with an abutting edit; reports whether it did.
    fn coalesce(&mut self, next: EditParts<'_>, kind: EditKind) -> bool {
        if self.after != next.before {
            return false;
        }
        let merged = match kind {
            EditKind::Typing
                if next.removed.is_empty()
                    && next.start == self.start + self.inserted.len()
                    && !starts_word(&self.inserted, next.inserted) =>
            {
                self.inserted.push_str(next.inserted);
                true
            }
            EditKind::Delete
                if self.inserted.is_empty()
                    && next.inserted.is_empty()
                    && next.start + next.removed.len() == self.start =>
            {
                self.start = next.start;
                self.removed.insert_str(0, next.removed);
                true
            }
            EditKind::Delete
                if self.inserted.is_empty()
                    && next.inserted.is_empty()
                    && next.start == self.start =>
            {
                self.removed.push_str(next.removed);
                true
            }
            EditKind::Typing | EditKind::Delete | EditKind::Other => false,
        };
        if merged {
            self.after = next.after;
        }
        merged
    }
}

/// Whether `next`, typed after `typed`, starts a word: a word character after a space.
pub(super) fn starts_word(typed: &str, next: &str) -> bool {
    typed.chars().next_back().is_some_and(char::is_whitespace)
        && next.chars().next().is_some_and(|c| !c.is_whitespace())
}

impl History {
    /// Record an edit made `at`, coalescing into the open group when it abuts one of the same
    /// kind within [`GROUP_PAUSE`]. Clears redo, and drops the oldest edits past
    /// [`HISTORY_BYTES_MAX`].
    pub(super) fn record(&mut self, parts: EditParts<'_>, kind: EditKind, at: Duration) {
        let open = self
            .last
            .is_some_and(|last| last.kind == kind && at.saturating_sub(last.at) < GROUP_PAUSE);
        let coalesced = open
            && self
                .undo
                .back_mut()
                .is_some_and(|prev| prev.coalesce(parts, kind));
        if !coalesced {
            if self.undo.len() == UNDO_LIMIT {
                self.drop_oldest();
            }
            self.undo.push_back(EditDelta::from_parts(parts));
        }
        self.bytes += parts.removed.len() + parts.inserted.len();
        self.bytes -= self
            .redo
            .drain(..)
            .map(|delta| delta.bytes())
            .sum::<usize>();
        while self.bytes > HISTORY_BYTES_MAX && self.undo.len() > 1 {
            self.drop_oldest();
        }
        self.last = Some(LastEdit { kind, at });
    }

    fn drop_oldest(&mut self) {
        let oldest = self.undo.pop_front().expect("a full stack holds an edit");
        self.bytes -= oldest.bytes();
    }

    /// Close the open group, so the next edit starts its own.
    pub(super) const fn break_group(&mut self) {
        self.last = None;
    }

    pub(super) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.bytes = 0;
        self.last = None;
    }

    /// Take the delta `step` replays. The caller applies it, then hands it to [`Self::stepped`].
    pub(super) fn take(&mut self, step: HistoryStep) -> Option<EditDelta> {
        let delta = match step {
            HistoryStep::Undo => self.undo.pop_back(),
            HistoryStep::Redo => self.redo.pop(),
        }?;
        self.bytes -= delta.bytes();
        Some(delta)
    }

    /// File an applied delta [`Self::take`] gave out on the opposite stack.
    pub(super) fn stepped(&mut self, step: HistoryStep, delta: EditDelta) {
        self.bytes += delta.bytes();
        match step {
            HistoryStep::Undo => self.redo.push(delta),
            // It came off the undo stack, so the stack has room for it.
            HistoryStep::Redo => self.undo.push_back(delta),
        }
        self.last = None;
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::widgets::text_edit::history::{EditKind, History};

    impl History {
        pub(crate) fn undo_len(&self) -> usize {
            self.undo.len()
        }

        pub(crate) fn redo_len(&self) -> usize {
            self.redo.len()
        }

        pub(crate) fn last_kind(&self) -> Option<EditKind> {
            self.last.map(|last| last.kind)
        }
    }
}
