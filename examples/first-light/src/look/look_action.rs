//! [`LookAction`]: what a person sets of the app's look, which holds at once.

use palantir::{
    ColorScheme, Key, OpenEdit, Preference, RgbaF32, Shortcut, ShortcutMods, UserScale,
};

use crate::action::{Action, Ui};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LookAction {
    SetScheme(Preference<ColorScheme>),
    /// Accent the app with a seed, or with each palette's own.
    SetSeed(Option<RgbaF32>),
    Rescale(Rescale),
}

/// What becomes of the UI scale.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rescale {
    Up,
    Down,
    Reset,
}

impl Rescale {
    pub(crate) const UP: Shortcut = Shortcut::ctrl('+');
    pub(crate) const DOWN: Shortcut = Shortcut::ctrl('-');
    pub(crate) const RESET: Shortcut = Shortcut::ctrl('0');

    pub(crate) fn of(self, scale: UserScale) -> UserScale {
        match self {
            Self::Up => scale.stepped_up(),
            Self::Down => scale.stepped_down(),
            Self::Reset => UserScale::ONE,
        }
    }

    /// The keys a browser scales a page by, in every view.
    pub(crate) fn on_keys(ui: &mut Ui) {
        // Ctrl+plus is three presses by layout (`=` on US, `+` on German, shifted `+`), and
        // `Shortcut::matches` compares modifiers exactly, so each needs its own binding.
        let shifted = Shortcut::new(ShortcutMods::CTRL | ShortcutMods::SHIFT, Key::Char('+'));
        for (shortcut, rescale) in [
            (Shortcut::ctrl('='), Self::Up),
            (Self::UP, Self::Up),
            (shifted, Self::Up),
            (Self::DOWN, Self::Down),
            (Self::RESET, Self::Reset),
        ] {
            ui.on_shortcut_with(shortcut, OpenEdit::Keep, move |_| {
                Action::Look(LookAction::Rescale(rescale))
            });
        }
    }
}
