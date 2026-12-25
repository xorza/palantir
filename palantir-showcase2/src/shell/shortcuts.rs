//! The keys that work on every page.

use palantir::{Key, Shortcut, ShortcutMods, Ui, UserScale};

use crate::app_state::AppState;
use crate::catalog;
use crate::page::Page;
use crate::shell::rail::Rail;
use crate::shell::{MAIN_WINDOW, toggle_inspector};

pub(super) const SEARCH: Shortcut = Shortcut::ctrl('K');
pub(super) const DAMAGE_RECTS: Key = Key::F12;
pub(super) const DIM_UNDAMAGED: Key = Key::F10;
pub(super) const FRAME_STATS: Key = Key::F9;
pub(super) const SCALE_UP: Shortcut = Shortcut::ctrl('+');
pub(super) const SCALE_DOWN: Shortcut = Shortcut::ctrl('-');
pub(super) const SCALE_RESET: Shortcut = Shortcut::ctrl('0');

/// Which way an Alt+arrow steps through the pages.
#[derive(Clone, Copy, Debug)]
enum Step {
    Back,
    Forward,
}

/// Ctrl+K starts a new search; Alt+↑ and Alt+↓ step through the pages it finds, as Storybook binds
/// them. ⌘Q / Ctrl+Q quits (palantir drops winit's default macOS menu, and with it the native ⌘Q). F8
/// opens or closes the inspector window; F9 / F10 / F12 the diagnostics switches; Ctrl+`-` / `=` /
/// `0` the UI-scale stepper.
pub(super) fn handle(ui: &mut Ui, page: Page, rail: &mut Rail, app: &mut AppState) {
    if ui.shortcut_pressed(SEARCH) {
        rail.start_search(ui);
    }
    for (arrow, step) in [(Key::ArrowUp, Step::Back), (Key::ArrowDown, Step::Forward)] {
        if ui.shortcut_pressed(Shortcut::new(ShortcutMods::ALT, arrow))
            && let Some(page) = neighbor(page, &rail.query, step)
        {
            app.goto(page);
        }
    }
    if ui.shortcut_pressed(Shortcut::ctrl('Q')) {
        ui.close_window(MAIN_WINDOW);
    }
    if ui.shortcut_pressed(Key::F8) {
        toggle_inspector(ui);
    }
    let mut overlay = ui.debug_overlay();
    overlay.damage_rect ^= ui.shortcut_pressed(DAMAGE_RECTS);
    overlay.dim_undamaged ^= ui.shortcut_pressed(DIM_UNDAMAGED);
    overlay.frame_stats ^= ui.shortcut_pressed(FRAME_STATS);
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

/// The page `query` finds before or after `page`; none past either end.
fn neighbor(page: Page, query: &str, step: Step) -> Option<Page> {
    let mut found = catalog::matching(query);
    let open = page as usize;
    match step {
        Step::Back => found.rfind(|&found| (found as usize) < open),
        Step::Forward => found.find(|&found| found as usize > open),
    }
}
