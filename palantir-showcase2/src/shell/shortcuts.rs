//! The keys that work on every page.

use palantir::{Key, Shortcut, ShortcutMods, Ui, UserScale};

use crate::shell::{MAIN_WINDOW, toggle_inspector};

pub(super) const SCALE_UP: Shortcut = Shortcut::ctrl('+');
pub(super) const SCALE_DOWN: Shortcut = Shortcut::ctrl('-');
pub(super) const SCALE_RESET: Shortcut = Shortcut::ctrl('0');

/// ⌘Q / Ctrl+Q quits (palantir drops winit's default macOS menu, and with it the native ⌘Q). F8
/// mirrors the inspector button; F9 / F10 / F12 the diagnostics switches; Ctrl+`-` / `=` / `0`
/// the UI-scale stepper.
pub(super) fn handle(ui: &mut Ui) {
    if ui.shortcut_pressed(Shortcut::ctrl('Q')) {
        ui.close_window(MAIN_WINDOW);
    }
    if ui.shortcut_pressed(Key::F8) {
        toggle_inspector(ui);
    }
    let mut overlay = ui.debug_overlay();
    overlay.damage_rect ^= ui.shortcut_pressed(Key::F12);
    overlay.dim_undamaged ^= ui.shortcut_pressed(Key::F10);
    overlay.frame_stats ^= ui.shortcut_pressed(Key::F9);
    ui.set_debug_overlay(overlay);

    // Browser bindings. Ctrl+plus is three presses by layout (`=` on US, `+` on
    // German, shifted `+`), and `Shortcut::matches` compares modifiers exactly,
    // so each needs its own binding.
    let mut scale = ui.user_scale();
    let up = ui.shortcut_pressed(Shortcut::ctrl('='))
        || ui.shortcut_pressed(SCALE_UP)
        || ui.shortcut_pressed(Shortcut::new(
            ShortcutMods::CTRL | ShortcutMods::SHIFT,
            Key::Char('+'),
        ));
    if up {
        scale = scale.stepped_up();
    }
    if ui.shortcut_pressed(SCALE_DOWN) {
        scale = scale.stepped_down();
    }
    if ui.shortcut_pressed(SCALE_RESET) {
        scale = UserScale::ONE;
    }
    ui.set_user_scale(scale);
}
