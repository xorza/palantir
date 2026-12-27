//! The keys that work on every page.

use crate::action::{Action, Ui};
use palantir::{DebugOverlayConfig, Key, OpenEdit, Shortcut, ShortcutMods, UserScale, WidgetId};

use crate::catalog;
use crate::page::Page;
use crate::shell::rail;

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

/// Take the UI scale to what `step` makes of it.
pub(super) fn rescale(step: impl FnOnce(UserScale) -> UserScale + 'static) -> Action {
    Action::app(|app| app.settings.user_scale = step(app.settings.user_scale))
}

/// Ctrl+K starts a new search, empty and focused; Alt+↑ and Alt+↓ step through the pages it finds,
/// as Storybook binds them; F9, F10 and F12 are the diagnostics switches; and Ctrl+`-`, `=` and `0`
/// the UI-scale stepper.
pub(super) fn handle(ui: &mut Ui) {
    type Overlay = fn(&mut DebugOverlayConfig) -> &mut bool;
    type Rescale = fn(UserScale) -> UserScale;

    ui.on_shortcut(SEARCH, |_| {
        Action::asking(|app, commands| {
            app.route.query.clear();
            commands.focus(WidgetId::from_hash(rail::SEARCH));
        })
    });
    for (arrow, step) in [(Key::ArrowUp, Step::Back), (Key::ArrowDown, Step::Forward)] {
        ui.on_shortcut(Shortcut::new(ShortcutMods::ALT, arrow), move |_| {
            Action::app(move |app| {
                if let Some(page) = neighbor(app.route.page(), &app.route.query, step) {
                    app.goto(page);
                }
            })
        });
    }
    let overlays: [(Key, Overlay); 3] = [
        (DAMAGE_RECTS, |o| &mut o.damage_rect),
        (DIM_UNDAMAGED, |o| &mut o.dim_undamaged),
        (FRAME_STATS, |o| &mut o.frame_stats),
    ];
    for (key, overlay) in overlays {
        ui.on_shortcut_with(key, OpenEdit::Keep, move |_| {
            Action::app(move |app| *overlay(&mut app.settings.debug_overlay) ^= true)
        });
    }

    // Browser bindings. Ctrl+plus is three presses by layout (`=` on US, `+` on
    // German, shifted `+`), and `Shortcut::matches` compares modifiers exactly,
    // so each needs its own binding.
    let shifted = Shortcut::new(ShortcutMods::CTRL | ShortcutMods::SHIFT, Key::Char('+'));
    let scales: [(Shortcut, Rescale); 5] = [
        (Shortcut::ctrl('='), UserScale::stepped_up),
        (SCALE_UP, UserScale::stepped_up),
        (shifted, UserScale::stepped_up),
        (SCALE_DOWN, UserScale::stepped_down),
        (SCALE_RESET, |_| UserScale::ONE),
    ];
    for (shortcut, step) in scales {
        ui.on_shortcut_with(shortcut, OpenEdit::Keep, move |_| rescale(step));
    }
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
