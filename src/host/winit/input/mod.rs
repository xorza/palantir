//! Translation from winit events into Palantir's native input vocabulary.

use glam::Vec2;
use winit::event::Ime;
use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

use crate::common::platform::Platform;
use crate::common::span::Span;
use crate::host::winit::input::wheel_steps::WheelSteps;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;

pub(super) mod translator;
pub(super) mod wheel_steps;

/// Keys winit spells the same in `NamedKey` (logical) and `KeyCode`
/// (physical), and the [`Key`] each denotes. A macro because the enums share
/// only variant names.
///
/// The sides must agree: `Shortcut::matches`'s non-Latin fallback
/// (`src/primitives/input/shortcut/mod.rs`) consults `physical` alone.
macro_rules! shared_key {
    ($winit:ident, $value:expr) => {
        match $value {
            $winit::ArrowLeft => Some(Key::ArrowLeft),
            $winit::ArrowRight => Some(Key::ArrowRight),
            $winit::ArrowUp => Some(Key::ArrowUp),
            $winit::ArrowDown => Some(Key::ArrowDown),
            $winit::Backspace => Some(Key::Backspace),
            $winit::Delete => Some(Key::Delete),
            $winit::Home => Some(Key::Home),
            $winit::End => Some(Key::End),
            $winit::PageUp => Some(Key::PageUp),
            $winit::PageDown => Some(Key::PageDown),
            $winit::Enter => Some(Key::Enter),
            $winit::Tab => Some(Key::Tab),
            $winit::Escape => Some(Key::Escape),
            $winit::F1 => Some(Key::F1),
            $winit::F2 => Some(Key::F2),
            $winit::F3 => Some(Key::F3),
            $winit::F4 => Some(Key::F4),
            $winit::F5 => Some(Key::F5),
            $winit::F6 => Some(Key::F6),
            $winit::F7 => Some(Key::F7),
            $winit::F8 => Some(Key::F8),
            $winit::F9 => Some(Key::F9),
            $winit::F10 => Some(Key::F10),
            $winit::F11 => Some(Key::F11),
            $winit::F12 => Some(Key::F12),
            $winit::Space => Some(Key::Char(' ')),
            _ => None,
        }
    };
}

/// The [`Key`] a winit logical key denotes, or [`Key::Other`]. For a
/// `Character`, only the first char of a dead-key sequence is taken, since
/// [`Key`] names a key; the resolved text travels in the event's `text`.
fn logical_key(key: &WinitKey) -> Key {
    match key {
        WinitKey::Named(named) => shared_key!(NamedKey, named).unwrap_or(Key::Other),
        WinitKey::Character(text) => text.chars().next().map_or(Key::Other, Key::Char),
        _ => Key::Other,
    }
}

/// Latin letter and digit positions, which exist only on the physical side.
const fn latin_pos(code: KeyCode) -> Option<Key> {
    let c = match code {
        KeyCode::KeyA => 'a',
        KeyCode::KeyB => 'b',
        KeyCode::KeyC => 'c',
        KeyCode::KeyD => 'd',
        KeyCode::KeyE => 'e',
        KeyCode::KeyF => 'f',
        KeyCode::KeyG => 'g',
        KeyCode::KeyH => 'h',
        KeyCode::KeyI => 'i',
        KeyCode::KeyJ => 'j',
        KeyCode::KeyK => 'k',
        KeyCode::KeyL => 'l',
        KeyCode::KeyM => 'm',
        KeyCode::KeyN => 'n',
        KeyCode::KeyO => 'o',
        KeyCode::KeyP => 'p',
        KeyCode::KeyQ => 'q',
        KeyCode::KeyR => 'r',
        KeyCode::KeyS => 's',
        KeyCode::KeyT => 't',
        KeyCode::KeyU => 'u',
        KeyCode::KeyV => 'v',
        KeyCode::KeyW => 'w',
        KeyCode::KeyX => 'x',
        KeyCode::KeyY => 'y',
        KeyCode::KeyZ => 'z',
        KeyCode::Digit0 => '0',
        KeyCode::Digit1 => '1',
        KeyCode::Digit2 => '2',
        KeyCode::Digit3 => '3',
        KeyCode::Digit4 => '4',
        KeyCode::Digit5 => '5',
        KeyCode::Digit6 => '6',
        KeyCode::Digit7 => '7',
        KeyCode::Digit8 => '8',
        KeyCode::Digit9 => '9',
        _ => return None,
    };
    Some(Key::Char(c))
}

fn physical_key(physical: PhysicalKey) -> Key {
    let PhysicalKey::Code(code) = physical else {
        return Key::Other;
    };
    // `or`, not `or_else`: the macro expands to a match, so nothing to defer.
    latin_pos(code)
        .or(shared_key!(KeyCode, code))
        .unwrap_or(Key::Other)
}

/// Whether a turn of `delta` goes sideways: a vertical wheel with Shift held scrolls
/// horizontally on Windows and Linux; macOS sends the horizontal delta itself.
fn shift_turns(delta: Vec2, modifiers: ModifiersState, platform: Platform) -> bool {
    !platform.turns_shift_wheel() && modifiers.shift_key() && delta.x == 0.0
}

fn shift_wheel(delta: Vec2, modifiers: ModifiersState, platform: Platform) -> Vec2 {
    if shift_turns(delta, modifiers, platform) {
        Vec2::new(delta.y, 0.0)
    } else {
        delta
    }
}

/// The event of a wheel turn of `notches` under `steps`. Shift turns every lane alike, as one
/// test of `notches` decides it, whatever the setting makes of a lane.
fn wheel_lines(
    notches: Vec2,
    steps: WheelSteps,
    modifiers: ModifiersState,
    platform: Platform,
) -> InputEvent<'static> {
    let travel = steps.travel(notches);
    let sideways = shift_turns(notches, modifiers, platform);
    let turn = |lane: Vec2| {
        if sideways {
            Vec2::new(lane.y, 0.0)
        } else {
            lane
        }
    };
    InputEvent::Scroll(WheelDelta {
        pixels: Vec2::ZERO,
        notches: turn(notches),
        lines: turn(travel.lines),
        pages: turn(travel.pages),
    })
}

/// The fields of a winit key press that translation reads; a `KeyEvent`
/// cannot be built outside winit.
#[derive(Clone, Copy, Debug)]
struct KeyDownFacts<'a> {
    logical: &'a WinitKey,
    /// The layout's key with no modifier applied, or Shift alone where it is held and the platform
    /// tells ([`platform::key_under_shift`](crate::host::winit::platform::key_under_shift)).
    unmodified: Key,
    physical: &'a PhysicalKey,
    text: Option<&'a str>,
    repeat: bool,
    is_synthetic: bool,
}

/// An IME event as the crate's. A disabled input method ends composing (the
/// empty preedit); enabling says nothing a widget acts on. A cursor is two byte
/// offsets, in either order.
fn ime_event(ime: &Ime) -> Option<InputEvent<'_>> {
    match ime {
        Ime::Preedit(text, cursor) => Some(InputEvent::ImePreedit(ImePreedit {
            text,
            cursor: cursor.and_then(|(a, b)| Span::try_from(a.min(b)..a.max(b)).ok()),
        })),
        Ime::Commit(text) => Some(InputEvent::ImeCommit(text)),
        Ime::Disabled => Some(InputEvent::ImePreedit(ImePreedit {
            text: "",
            cursor: None,
        })),
        Ime::Enabled => None,
    }
}

/// What one key press becomes: its `KeyDown`, and the text past what the `KeyDown` carries,
/// which follows it as committed text.
#[derive(Clone, Copy, Debug)]
struct Press<'a> {
    key_down: InputEvent<'static>,
    overflow: Option<&'a str>,
}

/// The [`Press`] a key press becomes, or `None` for one that is not input.
///
/// - A synthetic press is dropped: X11 and Windows send one per held key on
///   focus gain, which could submit a form nobody pressed a key at.
/// - Where Option composes, the key under it is the layout's own and not the character it composed,
///   as winit's `key_without_modifiers` is there "for key-bindings"
///   ([docs](https://docs.rs/winit/0.30.13/winit/platform/modifier_supplement/trait.KeyEventExtModifierSupplement.html)),
///   with the Shift that is held, so `Alt+Shift+?` is one chord on every system; the text is still
///   the composed one. Under Cmd or Control winit leaves Option out itself, and Shift in. Refused:
///   winit's key alone, which leaves Shift out too, one chord with two meanings; a retry in
///   `Shortcut`, which cannot know the layout's letter.
/// - Text typed with Super held is cleared: Super is a command modifier
///   everywhere (Cmd on macOS reaches `Modifiers::CTRL`), and `Modifiers` has
///   no Super bit on Windows and Linux.
/// - Text past [`KeyText::CAPACITY`], as an emoji joined of several, overflows between two
///   characters into an [`InputEvent::ImeCommit`], which types it in place after the press.
fn key_down(
    facts: KeyDownFacts<'_>,
    modifiers: ModifiersState,
    platform: Platform,
) -> Option<Press<'_>> {
    if facts.is_synthetic {
        return None;
    }
    let composed = platform.option_composes()
        && modifiers.alt_key()
        && !modifiers.super_key()
        && !modifiers.control_key();
    let key = if composed {
        facts.unmodified
    } else {
        logical_key(facts.logical)
    };
    // The platform's resolution of layout, dead keys and modifiers; `logical_key`
    // holds one character where a dead-key fallback produces two.
    let mut text = KeyText::EMPTY;
    let mut overflow = None;
    if let Some(typed) = facts.text
        && !modifiers.super_key()
    {
        for (at, c) in typed.char_indices() {
            if !text.push(c) {
                overflow = Some(&typed[at..]);
                break;
            }
        }
    }
    Some(Press {
        key_down: InputEvent::KeyDown {
            key,
            repeat: facts.repeat,
            physical: physical_key(*facts.physical),
            text,
        },
        overflow,
    })
}

fn normalize_modifiers(modifiers: ModifiersState, platform: Platform) -> Modifiers {
    let mac = platform.commands_with_super();
    let mut held = Modifiers::NONE;
    held.set(Modifiers::SHIFT, modifiers.shift_key());
    held.set(
        Modifiers::CTRL,
        if mac {
            modifiers.super_key()
        } else {
            modifiers.control_key()
        },
    );
    held.set(Modifiers::ALT, modifiers.alt_key());
    held.set(Modifiers::MAC_CTRL, mac && modifiers.control_key());
    held.set(Modifiers::META, !mac && modifiers.super_key());
    held
}

#[cfg(test)]
mod tests;
