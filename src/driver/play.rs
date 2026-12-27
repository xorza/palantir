//! The rules a player plays a [`PlayStep`] by, written once over a [`Stage`]: a harness on a
//! stepped clock and a live window on real time play the same steps.

use std::fmt::Debug;
use std::num::NonZeroU32;
use std::time::Duration;

use glam::Vec2;

use crate::driver::error::{PlayError, StepError};
use crate::driver::locator::{Locator, Reach};
use crate::driver::play_step::PlayStep;
use crate::input::input_queue::MAX_HELD;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};

/// How many of its waits for a wake a settle gives a busy app that keeps waking the window, past
/// which it ends with [`PlayError::StillBusy`]: ten minutes at a remote's default 30 s wait, as
/// long as one agent step should hold. Refused: no bound, a step that hangs while the app reports
/// progress forever.
pub(crate) const BUSY_SETTLE_WAITS: u32 = 20;

/// How many characters one [`PlayStep::Type`] sends before it settles, two events each: half of what
/// the window's queue holds, the rest left to a person at a live window. After a key that types
/// nothing, as Enter, the whole burst waits there, and a full queue flushes into one frame, whose
/// field stops at that Enter. Refused: one frame between bursts, which on a remote the next can
/// overtake.
const TYPED_AT_ONCE: usize = MAX_HELD / 4;

/// A window a player acts on: where its locators land, its input door, and its frames.
pub(crate) trait Stage<X> {
    /// The one point `at` names in the last frame, for `reach` ([`Locator::point_for`]).
    fn point(&mut self, at: &Locator<X>, reach: Reach) -> Result<Vec2, PlayError>;

    /// Send `event`, which the next frame plays.
    fn input(&mut self, event: InputEvent<'_>);

    /// One frame that saw every event sent so far.
    fn frame(&mut self) -> Result<(), PlayError>;

    /// Frames until one saw every event sent and asks no repaint.
    fn settle(&mut self) -> Result<(), PlayError>;

    /// Let `dt` pass, frames running as they do.
    fn wait(&mut self, dt: Duration) -> Result<(), PlayError>;

    /// Wait out what is left of the double-click interval since the last press, so the next press
    /// starts a new run of clicks.
    fn space_press(&mut self) -> Result<(), PlayError>;

    /// Take now, a frame after a press, as that press's time.
    fn note_press(&mut self);
}

/// Play `steps` in order on `stage`; the first that fails stops the rest.
pub(crate) fn play_all<X: Debug>(
    stage: &mut impl Stage<X>,
    steps: &[PlayStep<X>],
) -> Result<(), StepError> {
    for (idx, step) in steps.iter().enumerate() {
        play(stage, step).map_err(|source| StepError { step: idx, source })?;
    }
    Ok(())
}

/// The frames recorded between the record frame ids `first` and `last`; a paint-only frame moves
/// no id.
pub(crate) fn frames_recorded(first: u64, last: u64) -> u32 {
    u32::try_from(last.saturating_sub(first)).unwrap_or(u32::MAX)
}

/// Play `step` on `stage` and settle. Every locator resolves before any input goes in, and a
/// frame that fails while a step holds a press, a key or a modifier still lets the step release
/// them, so an error leaves nothing held for the next step. A [`PlayStep::KeyDown`] step that
/// succeeds leaves its key held by intent. A step with no modifiers sends no change of them, so a
/// key a person holds at a live window stays held.
pub(crate) fn play<X: Debug>(
    stage: &mut impl Stage<X>,
    step: &PlayStep<X>,
) -> Result<(), PlayError> {
    match step {
        PlayStep::Hover(at) => {
            let point = stage.point(at, Reach::Hover)?;
            stage.input(InputEvent::PointerMoved(point));
        }
        PlayStep::Click { at, button, mods } => {
            let point = stage.point(at, Reach::Press)?;
            hover(stage, point)?;
            stage.space_press()?;
            let clicked = press_and_release(stage, *button, *mods);
            stage.note_press();
            clicked?;
        }
        PlayStep::DoubleClick(at) => {
            let point = stage.point(at, Reach::Press)?;
            hover(stage, point)?;
            stage.space_press()?;
            // All four edges at once, which the window plays a frame each: their times are when
            // they came, so slow frames between them cannot part the two presses.
            for _ in 0..2 {
                stage.input(InputEvent::PointerPressed {
                    button: PointerButton::Left,
                    kind: PointerKind::Mouse,
                });
                stage.input(InputEvent::PointerReleased(PointerButton::Left));
            }
            let framed = stage.frame();
            stage.note_press();
            framed?;
        }
        PlayStep::Drag {
            from,
            to,
            button,
            mods,
            steps,
        } => {
            let start = stage.point(from, Reach::Press)?;
            let end = stage.point(to, Reach::Hover)?;
            // A shorter move is a click to the window, which would pass with no sign.
            let travel = start.distance(end);
            if travel < PointerKind::Mouse.drag_threshold() {
                return Err(PlayError::ShortDrag { travel });
            }
            hover(stage, start)?;
            stage.space_press()?;
            let released = under_mods(stage, *mods, |stage| {
                stage.input(InputEvent::PointerPressed {
                    button: *button,
                    kind: PointerKind::Mouse,
                });
                let moved = drag_moves(stage, start, end, *steps);
                stage.input(InputEvent::PointerReleased(*button));
                moved?;
                stage.frame()
            });
            stage.note_press();
            released?;
        }
        PlayStep::Scroll { at, delta } => {
            if !delta.is_finite() {
                return Err(PlayError::NotFinite);
            }
            let point = stage.point(at, Reach::Hover)?;
            hover(stage, point)?;
            stage.input(InputEvent::Scroll(*delta));
        }
        PlayStep::Pinch { at, factor } => {
            let point = stage.point(at, Reach::Hover)?;
            hover(stage, point)?;
            stage.input(InputEvent::Pinch(*factor));
        }
        PlayStep::Key(shortcut) => {
            under_mods(stage, shortcut.mods, |stage| {
                let pressed = key_down(stage, *shortcut);
                // A hand lets go, so no key reads as held after the step.
                stage.input(InputEvent::KeyUp { key: shortcut.key });
                pressed
            })?;
        }
        PlayStep::KeyDown(shortcut) => {
            under_mods(stage, shortcut.mods, |stage| {
                let pressed = key_down(stage, *shortcut);
                if pressed.is_err() {
                    stage.input(InputEvent::KeyUp { key: shortcut.key });
                }
                pressed
            })?;
        }
        PlayStep::KeyUp(shortcut) => {
            under_mods(stage, shortcut.mods, |stage| {
                stage.input(InputEvent::KeyUp { key: shortcut.key });
            });
        }
        PlayStep::Type(text) => {
            // Every character is checked before the first types, so a refused text types none.
            let untypable = text.chars().find(|&c| typed_key(c).is_none());
            if let Some(found) = untypable {
                return Err(PlayError::Untypable { found });
            }
            for (typed, key) in text.chars().filter_map(typed_key).enumerate() {
                if typed > 0 && typed % TYPED_AT_ONCE == 0 {
                    stage.settle()?;
                }
                stage.input(Shortcut::key(key).key_down());
                stage.input(InputEvent::KeyUp { key });
            }
        }
        PlayStep::InsertText(text) => stage.input(InputEvent::ImeCommit(text)),
        PlayStep::Wait(dt) => stage.wait(*dt)?,
    }
    stage.settle()
}

fn key_down<X>(stage: &mut impl Stage<X>, shortcut: Shortcut) -> Result<(), PlayError> {
    stage.input(shortcut.key_down());
    stage.frame()
}

/// Run `step` with `mods` held and let them go after it, whatever it returns. With no modifiers it
/// runs under what is held, and no change goes out.
fn under_mods<X, S: Stage<X>, R>(
    stage: &mut S,
    mods: ShortcutMods,
    step: impl FnOnce(&mut S) -> R,
) -> R {
    if mods == ShortcutMods::NONE {
        return step(stage);
    }
    stage.input(InputEvent::ModifiersChanged(mods.held()));
    let result = step(stage);
    stage.input(InputEvent::ModifiersChanged(Modifiers::NONE));
    result
}

/// A held drag's way from `start` to `end`: a frame after the press, then `steps` even moves, a
/// frame each. The first frame that fails ends it.
fn drag_moves<X>(
    stage: &mut impl Stage<X>,
    start: Vec2,
    end: Vec2,
    steps: NonZeroU32,
) -> Result<(), PlayError> {
    stage.frame()?;
    let steps = steps.get();
    for step in 1..=steps {
        let point = start.lerp(end, step as f32 / steps as f32);
        stage.input(InputEvent::PointerMoved(point));
        stage.frame()?;
    }
    Ok(())
}

fn hover<X>(stage: &mut impl Stage<X>, point: Vec2) -> Result<(), PlayError> {
    stage.input(InputEvent::PointerMoved(point));
    stage.settle()
}

/// Press and release `button` where the pointer is, with `mods` held, a frame each. A press frame
/// that fails runs no release frame, which on a hung window would wait the whole bound again.
fn press_and_release<X>(
    stage: &mut impl Stage<X>,
    button: PointerButton,
    mods: ShortcutMods,
) -> Result<(), PlayError> {
    under_mods(stage, mods, |stage| {
        stage.input(InputEvent::PointerPressed {
            button,
            kind: PointerKind::Mouse,
        });
        let pressed = stage.frame();
        stage.input(InputEvent::PointerReleased(button));
        pressed?;
        stage.frame()
    })
}

/// The key that types `c`: a newline is Enter and a tab is Tab, as a keyboard types them; any
/// other control character types no key.
pub(crate) const fn typed_key(c: char) -> Option<Key> {
    match c {
        '\n' => Some(Key::Enter),
        '\t' => Some(Key::Tab),
        _ => Key::from_char(c),
    }
}
