//! The keys that work on every page.

use palantir::{Key, OpenEdit, Shortcut, ShortcutMods};

use crate::action::{Action, Ui};
use crate::shell::shell_action::{Overlay, Rescale, ShellAction, Step};

pub(super) const SEARCH: Shortcut = Shortcut::ctrl('K');
pub(super) const DAMAGE_RECTS: Key = Key::F12;
pub(super) const DIM_UNDAMAGED: Key = Key::F10;
pub(super) const FRAME_STATS: Key = Key::F9;
pub(super) const SCALE_UP: Shortcut = Shortcut::ctrl('+');
pub(super) const SCALE_DOWN: Shortcut = Shortcut::ctrl('-');
pub(super) const SCALE_RESET: Shortcut = Shortcut::ctrl('0');

/// Ctrl+K starts a new search, empty and focused; Alt+↑ and Alt+↓ step through the pages it finds,
/// as Storybook binds them; F9, F10 and F12 are the diagnostics switches; and Ctrl+`-`, `=` and `0`
/// the UI-scale stepper.
pub(super) fn handle(ui: &mut Ui) {
    ui.on_shortcut(SEARCH, |_| Action::Shell(ShellAction::Search));
    for (arrow, step) in [(Key::ArrowUp, Step::Back), (Key::ArrowDown, Step::Forward)] {
        ui.on_shortcut(Shortcut::new(ShortcutMods::ALT, arrow), move |_| {
            Action::Shell(ShellAction::Step(step))
        });
    }
    for (key, overlay) in [
        (DAMAGE_RECTS, Overlay::DamageRects),
        (DIM_UNDAMAGED, Overlay::DimUndamaged),
        (FRAME_STATS, Overlay::FrameStats),
    ] {
        ui.on_shortcut_with(key, OpenEdit::Keep, move |_| {
            Action::Shell(ShellAction::ToggleOverlay(overlay))
        });
    }

    // Browser bindings. Ctrl+plus is three presses by layout (`=` on US, `+` on
    // German, shifted `+`), and `Shortcut::matches` compares modifiers exactly,
    // so each needs its own binding.
    let shifted = Shortcut::new(ShortcutMods::CTRL | ShortcutMods::SHIFT, Key::Char('+'));
    for (shortcut, rescale) in [
        (Shortcut::ctrl('='), Rescale::Up),
        (SCALE_UP, Rescale::Up),
        (shifted, Rescale::Up),
        (SCALE_DOWN, Rescale::Down),
        (SCALE_RESET, Rescale::Reset),
    ] {
        ui.on_shortcut_with(shortcut, OpenEdit::Keep, move |_| {
            Action::Shell(ShellAction::Rescale(rescale))
        });
    }
}
