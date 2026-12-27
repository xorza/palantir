//! One frame's semantic editing session over the host-owned buffer.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::watch::KeyboardWake;
use crate::text::text_pos::{TextAffinity, TextPos};
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widget_core::menu_pick::MenuPick;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::text_edit::edit_action::{ActionAvailability, EditAction};
use crate::widgets::text_edit::edit_state::{EditState, GoalCol};
use crate::widgets::text_edit::history::{
    EditDelta, EditKind, EditParts, HistoryStep, SelectionState,
};
use crate::widgets::text_edit::unicode::{
    floor_grapheme_boundary, line_range_at, next_grapheme_boundary, next_word_boundary,
    prev_grapheme_boundary, prev_word_boundary, sanitize_single_line, word_range_at,
};
use std::borrow::Cow;
use std::convert::Infallible;
use std::mem;
use std::ops;
use std::time::Duration;

/// What the builder configured about the buffer an [`Editor`] edits.
#[derive(Clone, Copy, Debug)]
pub(super) struct EditRules {
    /// A single-line buffer has newlines scrubbed to spaces.
    pub(super) multiline: bool,
    /// Cap on Unicode scalar values; `None` is unbounded.
    pub(super) max_chars: Option<usize>,
}

/// Whether a caret move extends the selection from its anchor or drops it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CaretMove {
    Collapse,
    /// Keep (or latch, on the first move) the anchor.
    Extend,
}

impl From<Modifiers> for CaretMove {
    fn from(mods: Modifiers) -> Self {
        if mods.contains(Modifiers::SHIFT) {
            Self::Extend
        } else {
            Self::Collapse
        }
    }
}

/// A way along the text, in the order it is stored and read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Toward {
    Previous,
    Next,
}

impl Toward {
    pub(super) const fn reversed(self) -> Self {
        match self {
            Self::Previous => Self::Next,
            Self::Next => Self::Previous,
        }
    }
}

/// The context menu of a field, which gives the session back to it as it closes, ahead of the record
/// that would read a blur. Focus the app moved elsewhere stays there.
#[derive(Debug)]
struct EditMenu {
    menu: WidgetId,
    field: WidgetId,
}

impl Behavior for EditMenu {
    type State = ();
    type Event = Infallible;

    fn update(
        &mut self,
        (): &mut (),
        input: WidgetInput<'_>,
        window: &Window,
        commands: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        if let WidgetInput::Close(_) = input
            && (window.focused().is_none() || window.is_focus_within(self.menu))
        {
            commands.focus(self.field);
        }
    }
}

#[derive(Debug)]
pub(super) struct Editor<'a> {
    text: &'a mut String,
    state: &'a mut EditState,
    rules: EditRules,
    now: Duration,
    history_checked: bool,
    /// Set at the mutation choke points so a same-length overwrite still reports.
    edited: bool,
}

impl<'a> Editor<'a> {
    pub(super) const fn new(
        text: &'a mut String,
        state: &'a mut EditState,
        rules: EditRules,
        now: Duration,
    ) -> Self {
        Self {
            text,
            state,
            rules,
            now,
            history_checked: false,
            edited: false,
        }
    }

    /// Run the default context menu against this session, returning whether it edited the
    /// buffer. Caret motion is not reported: `TextEdit::pass` compares the caret and selection
    /// around it. `filter` is the field's own, as the menu drains the same layer-wide stream
    /// and owes the same gate, [`KeyFilter::takes`] of each press's
    /// [`class`](crate::KeyPress::class).
    pub(super) fn show_menu(
        &mut self,
        ui: &mut Recorder,
        field: &Response,
        filter: KeyFilter,
    ) -> bool {
        if let Some(action) = MenuPick::<EditAction>::take(ui, field.id) {
            action.exec(self, &ui.clipboard());
        }
        let mut closes = false;
        let menu = Menu::context(field).show(ui, |ui| {
            // Runs only while the menu is open, so a closed menu takes no handle.
            let clipboard = ui.clipboard();
            for &keypress in ui.keyboard_events(KeyboardWake::NONE) {
                if filter.takes(keypress.class())
                    && let Some(action) = EditAction::from_keypress(keypress)
                {
                    action.exec(self, &clipboard);
                    closes |= EditAction::MENU.iter().any(|item| item.action == action);
                }
            }

            let has_selection = self.has_selection();
            let has_text = self.has_text();
            for item in EditAction::MENU {
                if item.separator_before {
                    MenuSeparator::new().show(ui);
                }
                let enabled = match item.availability {
                    ActionAvailability::Always => true,
                    ActionAvailability::Selection => has_selection,
                    ActionAvailability::Text => has_text,
                };
                let mut row = MenuItem::new(item.label).disabled(!enabled);
                if let Some(shortcut) = item.action.shortcut() {
                    row = row.shortcut_hint(shortcut);
                }
                let row = row.show(ui);
                MenuPick::offer(ui, row.id, field.id, item.action);
            }
        });
        if let Some(menu) = menu {
            let menu = menu.response.id;
            let field = field.id;
            ui.behave(menu, field, EditMenu { menu, field });
            if closes {
                Menu::close_now(ui, field);
                ui.request_relayout();
                if ui.focused().is_none() || ui.is_focus_within(menu) {
                    ui.set_focus(field);
                }
            }
        }
        self.edited
    }

    pub(super) fn text(&self) -> &str {
        self.text
    }

    pub(super) const fn multiline(&self) -> bool {
        self.rules.multiline
    }

    pub(super) const fn edited(&self) -> bool {
        self.edited
    }

    pub(super) const fn caret(&self) -> TextPos {
        self.state.caret
    }

    pub(super) fn goal_x(&self) -> Option<f32> {
        self.state.goal_x()
    }

    pub(super) const fn clear_goal(&mut self) {
        self.state.goal = None;
    }

    pub(super) const fn keep_goal(&mut self, x: f32) {
        self.state.goal = Some(GoalCol {
            x,
            caret: self.state.caret,
        });
    }

    pub(super) fn has_selection(&self) -> bool {
        self.state.selection_range().is_some()
    }

    pub(super) const fn has_text(&self) -> bool {
        !self.text.is_empty()
    }

    pub(super) fn normalize(&mut self) {
        self.state.normalize(self.text);
    }

    /// Place the caret for a pointer press: one click places it and arms the drag, two take the
    /// word (an empty one arms the drag instead), three or more the hard line in a multi-line
    /// field and everything in a single-line one, leaving the drag disarmed. The word is the one
    /// under the pointer, which the side of `at` names where it lies between two, as Flutter's
    /// `RenderEditable.getWordAtOffset` reads it, and its caret stays on the word's row where the
    /// row breaks right after it. An extending (Shift) single press keeps the anchor, so the drag
    /// grows the selection from where it began.
    pub(super) fn press(&mut self, at: TextPos, clicks: u8, motion: CaretMove) {
        self.state.drag_anchor = None;
        if motion == CaretMove::Extend && clicks <= 1 {
            let anchor = self.state.selection.unwrap_or(self.state.caret.byte);
            self.select_range(anchor, at);
            self.state.drag_anchor = Some(anchor);
            return;
        }
        match clicks {
            2 => {
                let under = match at.affinity {
                    TextAffinity::Upstream => prev_grapheme_boundary(self.text, at.byte),
                    TextAffinity::Downstream => at.byte,
                };
                let word = word_range_at(self.text, under);
                if word.is_empty() {
                    self.arm_drag(at);
                } else {
                    self.select_range(word.start, TextPos::upstream(word.end));
                }
            }
            3.. if self.multiline() => {
                let line = line_range_at(self.text, at.byte);
                self.select_range(line.start, TextPos::downstream(line.end));
            }
            3.. => self.select_all(),
            _ => self.arm_drag(at),
        }
    }

    /// Select from the armed anchor to `at`; nothing after a multi-click.
    pub(super) fn drag_to(&mut self, at: TextPos) {
        if let Some(anchor) = self.state.drag_anchor {
            self.select_range(anchor, at);
        }
    }

    pub(super) const fn end_drag(&mut self) {
        self.state.drag_anchor = None;
    }

    /// End the press; select everything if it focused a select-all-on-focus field and left no
    /// selection.
    pub(super) fn release(&mut self) {
        self.state.drag_anchor = None;
        if mem::take(&mut self.state.select_all_on_release) && !self.has_selection() {
            self.select_all();
        }
    }

    fn arm_drag(&mut self, at: TextPos) {
        self.state.drag_anchor = Some(at.byte);
        self.select_range(at.byte, at);
    }

    pub(super) const fn selection_state(&self) -> SelectionState {
        SelectionState {
            caret: self.state.caret.byte,
            selection: self.state.selection,
        }
    }

    /// Reconcile the history against the buffer once per editor.
    fn ensure_history_matches(&mut self) {
        if self.history_checked {
            return;
        }
        self.history_checked = true;
        self.state.reconcile(self.text);
    }

    /// The one way a session writes the buffer, keeping what the history saw of it equal.
    fn splice(&mut self, range: ops::Range<usize>, replacement: &str) {
        debug_assert!(self.history_checked, "an edit reconciles the history first");
        self.text.replace_range(range.clone(), replacement);
        self.state.saw_splice(range, replacement);
    }

    fn replace_range(&mut self, range: ops::Range<usize>, replacement: &str, kind: EditKind) {
        debug_assert!(self.text.is_char_boundary(range.start));
        debug_assert!(self.text.is_char_boundary(range.end));
        debug_assert!(range.start <= range.end);
        if &self.text[range.clone()] == replacement {
            self.state.caret = TextPos::downstream(range.start + replacement.len());
            self.state.selection = None;
            self.state.history.break_group();
            return;
        }
        self.ensure_history_matches();
        let before = self.selection_state();
        // Derived, not read back: the history wants it before the buffer moves.
        let after = SelectionState {
            caret: range.start + replacement.len(),
            selection: None,
        };
        let removed = &self.text[range.clone()];
        let counts_chars = self.state.char_count.is_some();
        let removed_chars = counts_chars.then(|| removed.chars().count());
        let inserted_chars = counts_chars.then(|| replacement.chars().count());
        // Recorded while `removed` still borrows the live buffer, so typing appends into the
        // open undo group without allocating.
        self.state.history.record(
            EditParts {
                start: range.start,
                removed,
                inserted: replacement,
                before,
                after,
            },
            kind,
            self.now,
        );
        self.splice(range, replacement);
        self.state.caret = TextPos::downstream(after.caret);
        self.state.selection = after.selection;
        if let Some(count) = &mut self.state.char_count {
            *count = *count - removed_chars.unwrap() + inserted_chars.unwrap();
        }
        self.clear_goal();
        self.edited = true;
    }

    fn apply_history(&mut self, delta: &EditDelta, step: HistoryStep) {
        let (remove_len, replacement, selection) = match step {
            HistoryStep::Undo => (delta.inserted.len(), delta.removed.as_str(), delta.before),
            HistoryStep::Redo => (delta.removed.len(), delta.inserted.as_str(), delta.after),
        };
        let end = delta.start + remove_len;
        debug_assert!(end <= self.text.len());
        debug_assert!(self.text.is_char_boundary(delta.start));
        debug_assert!(self.text.is_char_boundary(end));
        if let Some(count) = &mut self.state.char_count {
            *count =
                *count - self.text[delta.start..end].chars().count() + replacement.chars().count();
        }
        self.splice(delta.start..end, replacement);
        self.state.caret = TextPos::downstream(selection.caret);
        self.state.selection = selection.selection;
        self.clear_goal();
        self.edited = true;
    }

    fn capped_prefix<'s>(&mut self, s: &'s str) -> &'s str {
        match self.rules.max_chars {
            Some(max) => {
                let selected_chars = self
                    .state
                    .selection_range()
                    .map_or(0, |range| self.text[range].chars().count());
                let cur_chars = *self
                    .state
                    .char_count
                    .get_or_insert_with(|| self.text.chars().count());
                let chars_after_delete = cur_chars - selected_chars;
                let room = max.saturating_sub(chars_after_delete);
                match s.char_indices().nth(room) {
                    Some((byte, _)) => &s[..floor_grapheme_boundary(s, byte)],
                    None => s,
                }
            }
            None => s,
        }
    }

    /// Replace the live selection with `s` under one undo unit of `kind`.
    pub(super) fn replace_selection(&mut self, s: &str, kind: EditKind) {
        self.ensure_history_matches();
        let fit_len = self.capped_prefix(s).len();
        let fit = &s[..fit_len];
        // Input the cap leaves no room for is dropped whole; an empty one is a delete, which
        // still clears a selection.
        if fit.is_empty() && (!s.is_empty() || self.state.selection.is_none()) {
            return;
        }
        let range = self
            .state
            .selection_range()
            .unwrap_or(self.state.caret.byte..self.state.caret.byte);
        self.replace_range(range, fit, kind);
    }

    pub(super) fn sanitized<'s>(&self, raw: &'s str) -> Cow<'s, str> {
        if self.rules.multiline {
            Cow::Borrowed(raw)
        } else {
            sanitize_single_line(raw)
        }
    }

    pub(super) fn paste(&mut self, raw: &str) {
        let cleaned = self.sanitized(raw);
        if !cleaned.is_empty() {
            self.replace_selection(&cleaned, EditKind::Other);
        }
    }

    pub(super) fn cut_selection(&mut self) {
        let Some(r) = self.state.selection_range() else {
            return;
        };
        self.replace_range(r, "", EditKind::Other);
    }

    pub(super) fn selected_text(&self) -> Option<&str> {
        self.state.selection_range().map(|range| &self.text[range])
    }

    pub(super) fn clear(&mut self) {
        if !self.text.is_empty() {
            self.replace_range(0..self.text.len(), "", EditKind::Other);
        }
    }

    pub(super) fn enforce_single_line(&mut self) {
        if self.rules.multiline {
            return;
        }
        let Cow::Owned(cleaned) = sanitize_single_line(self.text) else {
            return;
        };
        self.ensure_history_matches();
        self.state.history.clear();
        self.splice(0..self.text.len(), &cleaned);
        self.state.normalize(self.text);
        if self.state.char_count.is_some() {
            self.state.char_count = Some(self.text.chars().count());
        }
        self.clear_goal();
        self.edited = true;
    }

    pub(super) const fn arm_select_all_on_release(&mut self) {
        self.state.select_all_on_release = true;
    }

    pub(super) const fn disarm_select_all_on_release(&mut self) {
        self.state.select_all_on_release = false;
    }

    pub(super) fn select_all(&mut self) {
        self.select_range(0, TextPos::downstream(self.text.len()));
    }

    /// Select from `anchor` to `caret` (a bare caret when empty), keeping the "never
    /// `Some(caret.byte)`" invariant and ending the edit-coalesce group.
    fn select_range(&mut self, anchor: usize, caret: TextPos) {
        self.state.selection = (anchor != caret.byte).then_some(anchor);
        self.state.caret = caret;
        self.state.history.break_group();
    }

    /// Move the caret, extending or collapsing the selection; ends the edit-coalesce group.
    pub(super) fn move_caret(&mut self, to: TextPos, motion: CaretMove) {
        let anchor = match (motion, self.state.selection) {
            (CaretMove::Extend, Some(anchor)) => anchor,
            // Nothing selected: an extending move latches the anchor at the caret.
            (CaretMove::Extend, None) => self.state.caret.byte,
            (CaretMove::Collapse, _) => to.byte,
        };
        self.select_range(anchor, to);
    }

    pub(super) fn step_history(&mut self, step: HistoryStep) {
        self.ensure_history_matches();
        if let Some(delta) = self.state.history.take(step) {
            self.apply_history(&delta, step);
            self.state.history.stepped(step, delta);
        }
    }

    /// Type `text` over the selection or at the caret. A whole string, as one press can
    /// produce two characters (an uncomposed dead-key sequence) that belong in one undo step.
    pub(super) fn insert_str(&mut self, text: &str) {
        let typed = self.sanitized(text);
        self.replace_selection(&typed, EditKind::Typing);
    }

    /// Delete the live selection, or the span between the caret and `target` when none is.
    fn delete_toward(&mut self, target: usize) {
        let range = self.state.selection_range().unwrap_or_else(|| {
            let caret = self.state.caret.byte;
            caret.min(target)..caret.max(target)
        });
        if !range.is_empty() {
            self.replace_range(range, "", EditKind::Delete);
        }
    }

    pub(super) fn delete_backward(&mut self) {
        self.delete_toward(prev_grapheme_boundary(self.text, self.state.caret.byte));
    }

    pub(super) fn delete_forward(&mut self) {
        self.delete_toward(next_grapheme_boundary(self.text, self.state.caret.byte));
    }

    pub(super) fn delete_word_backward(&mut self) {
        self.delete_toward(prev_word_boundary(self.text, self.state.caret.byte));
    }

    pub(super) fn delete_word_forward(&mut self) {
        self.delete_toward(next_word_boundary(self.text, self.state.caret.byte));
    }

    /// Move by one grapheme cluster, or off a selection a [`CaretMove::Collapse`] drops, to its
    /// end on that side.
    pub(super) fn move_grapheme(&mut self, toward: Toward, motion: CaretMove) {
        let dropped = match motion {
            CaretMove::Collapse => self.state.selection_range(),
            CaretMove::Extend => None,
        };
        let caret = self.state.caret.byte;
        let target = match (toward, dropped) {
            (Toward::Previous, Some(range)) => range.start,
            (Toward::Previous, None) => prev_grapheme_boundary(self.text, caret),
            (Toward::Next, Some(range)) => range.end,
            (Toward::Next, None) => next_grapheme_boundary(self.text, caret),
        };
        self.move_caret(TextPos::downstream(target), motion);
    }

    pub(super) fn move_word(&mut self, toward: Toward, motion: CaretMove) {
        let caret = self.state.caret.byte;
        let target = match toward {
            Toward::Previous => prev_word_boundary(self.text, caret),
            Toward::Next => next_word_boundary(self.text, caret),
        };
        self.move_caret(TextPos::downstream(target), motion);
    }

    pub(super) const fn collapse_selection(&mut self) -> bool {
        if self.state.selection.is_none() {
            return false;
        }
        self.state.selection = None;
        self.state.history.break_group();
        true
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::widgets::text_edit::editor::Editor;

    impl Editor<'_> {
        pub(crate) fn redo_len(&self) -> usize {
            self.state.history.redo_len()
        }
    }
}
