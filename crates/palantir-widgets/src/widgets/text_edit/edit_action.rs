//! The editing actions a chord and a row of the field's menu share.

use crate::widgets::text_edit::editor::Editor;
use crate::widgets::text_edit::history::HistoryStep;
use palantir_core::{Key, KeyPress, Shortcut, ShortcutMods, UiCommands, WidgetId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditAction {
    Undo,
    Redo,
    SelectAll,
    Cut,
    Copy,
    Paste,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActionAvailability {
    Always,
    Selection,
    Text,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct MenuAction {
    pub(super) action: EditAction,
    pub(super) label: &'static str,
    pub(super) availability: ActionAvailability,
    pub(super) separator_before: bool,
}

impl EditAction {
    pub(super) const MENU: [MenuAction; 5] = [
        MenuAction {
            action: Self::Cut,
            label: "Cut",
            availability: ActionAvailability::Selection,
            separator_before: false,
        },
        MenuAction {
            action: Self::Copy,
            label: "Copy",
            availability: ActionAvailability::Selection,
            separator_before: false,
        },
        MenuAction {
            action: Self::Paste,
            label: "Paste",
            availability: ActionAvailability::Always,
            separator_before: false,
        },
        MenuAction {
            action: Self::SelectAll,
            label: "Select All",
            availability: ActionAvailability::Text,
            separator_before: true,
        },
        MenuAction {
            action: Self::Clear,
            label: "Clear",
            availability: ActionAvailability::Text,
            separator_before: false,
        },
    ];

    pub(super) const fn shortcut(self) -> Option<Shortcut> {
        match self {
            Self::Undo => Some(Shortcut::ctrl('Z')),
            Self::Redo => Some(Shortcut::new(
                ShortcutMods::CTRL.union(ShortcutMods::SHIFT),
                Key::Char('Z'),
            )),
            Self::SelectAll => Some(Shortcut::ctrl('A')),
            Self::Cut => Some(Shortcut::ctrl('X')),
            Self::Copy => Some(Shortcut::ctrl('C')),
            Self::Paste => Some(Shortcut::ctrl('V')),
            Self::Clear => None,
        }
    }

    /// Every variant, so [`Self::from_keypress`] scans one list. Bound chords are
    /// [`Self::shortcut`]'s business alone: an unbound action returns `None` and never matches.
    const ALL: [Self; 7] = [
        Self::Undo,
        Self::Redo,
        Self::SelectAll,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::Clear,
    ];

    /// Every chord a field binds, which its input scope names.
    pub(super) const CHORDS: [Shortcut; 6] = {
        let mut chords = [Shortcut::ctrl('Z'); 6];
        let (mut idx, mut count) = (0, 0);
        while idx < Self::ALL.len() {
            if let Some(chord) = Self::ALL[idx].shortcut() {
                chords[count] = chord;
                count += 1;
            }
            idx += 1;
        }
        assert!(
            count == chords.len(),
            "a slot is left with no chord of its own"
        );
        chords
    };

    pub(super) fn from_keypress(keypress: KeyPress) -> Option<Self> {
        Self::ALL.into_iter().find(|action| {
            action
                .shortcut()
                .is_some_and(|shortcut| shortcut.matches(keypress))
        })
    }

    /// Run the action on the draft of the field `id`: the clipboard is written and read by command.
    pub(super) fn exec(self, editor: &mut Editor<'_>, commands: &mut UiCommands, id: WidgetId) {
        match self {
            Self::Undo => editor.step_history(HistoryStep::Undo),
            Self::Redo => editor.step_history(HistoryStep::Redo),
            Self::SelectAll => editor.select_all(),
            Self::Cut => {
                if let Some(selected) = editor.selected_text() {
                    commands.copy_text(selected);
                    editor.cut_selection();
                }
            }
            Self::Copy => {
                if let Some(selected) = editor.selected_text() {
                    commands.copy_text(selected);
                }
            }
            Self::Paste => commands.paste_into(id),
            Self::Clear => editor.clear(),
        }
    }
}
