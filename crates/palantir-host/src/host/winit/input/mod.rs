//! Translation from winit events into Palantir's native input vocabulary.

use glam::Vec2;
use winit::event::{Ime, TouchPhase, WindowEvent};
use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

use crate::host::winit::input::wheel_steps::{WheelSteps, WheelTravel};
use palantir_core::parts::{key_text, platform};
use palantir_core::{ImePreedit, InputEvent, Key, KeyText, Modifiers, Platform, Span, WheelDelta};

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

/// What a wheel turn of `notches` scrolls under `steps`.
const fn wheel_lines(notches: Vec2, steps: WheelSteps) -> WheelDelta {
    let WheelTravel { lines, pages } = steps.travel(notches);
    WheelDelta {
        pixels: Vec2::ZERO,
        lines,
        notches,
        pages,
    }
}

/// `delta` all along x, each lane by the sum of its axes: AppKit has turned a wheel already, a
/// touchpad's swipe moves both axes a little, and the turns of one swipe add up as the swipe does.
fn sideways(delta: WheelDelta) -> WheelDelta {
    let turn = |lane: Vec2| Vec2::new(lane.x + lane.y, 0.0);
    WheelDelta {
        pixels: turn(delta.pixels),
        lines: turn(delta.lines),
        notches: turn(delta.notches),
        pages: turn(delta.pages),
    }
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

/// Whether the app or a widget may move the focus as it answers `event`: a click, a tap or a key's
/// press. Not a finger's travel or a key held down, which share a frame where frames are slow.
pub(super) fn may_move_focus(event: &WindowEvent) -> bool {
    match event {
        WindowEvent::MouseInput { .. } => true,
        WindowEvent::Touch(touch) => touch.phase != TouchPhase::Moved,
        WindowEvent::KeyboardInput { event, .. } => event.state.is_pressed() && !event.repeat,
        _ => false,
    }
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

/// What one key press becomes: its `KeyDown`, and the text the `KeyDown` cannot carry, which follows
/// it as committed text.
#[derive(Clone, Copy, Debug)]
struct Press<'a> {
    key_down: InputEvent<'static>,
    committed: Option<&'a str>,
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
/// - Text past [`KeyText::CAPACITY`], as an emoji joined of several, goes whole into an
///   [`InputEvent::ImeCommit`], which types it in place after a press with none. Refused: the press
///   carrying what fits, which hands a field half an emoji to judge.
fn key_down(
    facts: KeyDownFacts<'_>,
    modifiers: ModifiersState,
    platform: Platform,
) -> Option<Press<'_>> {
    if facts.is_synthetic {
        return None;
    }
    let composed = platform::option_composes(platform)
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
    let typed = facts
        .text
        .filter(|_| !modifiers.super_key())
        .unwrap_or_default();
    let mut text = KeyText::EMPTY;
    let fits = typed.chars().all(|c| key_text::push(&mut text, c));
    let (text, committed) = if fits {
        (text, None)
    } else {
        (KeyText::EMPTY, Some(typed))
    };
    Some(Press {
        key_down: InputEvent::KeyDown {
            key,
            repeat: facts.repeat,
            physical: physical_key(*facts.physical),
            text,
        },
        committed,
    })
}

fn normalize_modifiers(modifiers: ModifiersState, platform: Platform) -> Modifiers {
    let mac = platform::commands_with_super(platform);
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
