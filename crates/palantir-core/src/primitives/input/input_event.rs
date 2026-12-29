//! The crate's host-facing input vocabulary.

use glam::Vec2;

use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::interaction::wheel_delta::{self, WheelDelta};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::zoom_factor::ZoomFactor;

/// Palantir-native input event, independent of any windowing toolkit. Coordinates
/// are **logical pixels**. Scalars are screened at ingress (non-finite values are
/// discarded), so a host may forward whatever its platform reported; a pinch's factor is a
/// [`ZoomFactor`], which the host builds through [`ZoomFactor::new`], refusing a factor no zoom
/// can be. The IME variants borrow the host's text; the event stays `Copy`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputEvent<'a> {
    /// Pointer position, relative to the surface origin.
    PointerMoved(Vec2),
    /// Pointer left the surface; clears `hovered`.
    PointerLeft,
    /// A button went down at the last reported position. A move and a release name no kind, as
    /// the press they belong to holds it.
    PointerPressed {
        /// Which button went down; a finger's is [`PointerButton::Left`].
        button: PointerButton,
        /// What pressed it.
        kind: PointerKind,
    },
    /// A button came back up.
    PointerReleased(PointerButton),
    /// The system took the press back, as it cancels a touch: the gesture is cut, not released
    /// ([`DragPhase::Cut`](crate::DragPhase::Cut)), and nothing is clicked.
    PointerCanceled(PointerButton),
    /// A wheel or touchpad turn: pixel-precise (`MouseScrollDelta::PixelDelta`) or notched
    /// (`MouseScrollDelta::LineDelta`), negated so positive `y` scrolls content *down*; the
    /// consuming widget applies its line and page steps.
    Scroll(WheelDelta),
    /// A pinch gesture's multiplicative step: [`ZoomFactor::ONE`] is none, `1.05` zooms in 5%.
    /// Wheel zoom is not translated into `Pinch`.
    Pinch(ZoomFactor),
    /// Logical key pressed; `repeat` reflects OS key repeat. Modifiers are not carried: read
    /// [`Modifiers`] from `Input`.
    KeyDown {
        /// The logical key, after the keyboard layout is applied.
        key: Key,
        /// The press came from OS key repeat.
        repeat: bool,
        /// Layout-independent physical key; see
        /// [`KeyPress::physical`](crate::KeyPress::physical).
        physical: Key,
        /// The text this press produced (see [`KeyText`]); empty means nothing can
        /// be typed.
        text: KeyText,
    },
    /// A key came back up. `key` is the logical key it went down as, which the host keeps
    /// per physical key: a release's own logical key can differ from its press's, as Shift
    /// pressed in between turns `a` into `A`. A host sends one for each press it reported, and
    /// none for a press it did not.
    KeyUp {
        /// The logical key of the press this release ends.
        key: Key,
    },
    /// Modifier set changed; the snapshot is the new state, not a delta.
    ModifiersChanged(Modifiers),
    /// An input method's uncommitted text changed; empty `text` ends the
    /// composition. Forwarded only while a widget asks, see
    /// [`Recorder::request_ime_area`](crate::widget::Recorder::request_ime_area).
    ImePreedit(ImePreedit<'a>),
    /// An input method committed `text`, typed in place among the key presses.
    ImeCommit(&'a str),
    /// The surface lost keyboard focus. **Everything held is no longer held:** an
    /// unfocused surface reports nothing, so a released button or dropped modifier
    /// is never seen and would stay latched.
    SurfaceFocusLost,
}

impl InputEvent<'_> {
    /// Whether this event's payload is one the pipeline can act on. **The screen on
    /// host input**, applied once by
    /// [`Input::on_input`](crate::input::Input): a
    /// non-finite scalar would poison retained state (NaN fails every hit-test; an
    /// offset holding one trips [`TranslateScale::new`](crate::TranslateScale)'s
    /// finite check later). A pinch's [`ZoomFactor`] is valid by construction.
    pub(crate) fn is_valid(&self) -> bool {
        match self {
            Self::PointerMoved(p) => p.is_finite(),
            Self::Scroll(delta) => wheel_delta::is_finite(*delta),
            Self::Pinch(_)
            | Self::PointerLeft
            | Self::PointerPressed { .. }
            | Self::PointerReleased(_)
            | Self::PointerCanceled(_)
            | Self::KeyDown { .. }
            | Self::KeyUp { .. }
            | Self::ModifiersChanged(_)
            | Self::SurfaceFocusLost
            | Self::ImeCommit(_) => true,
            Self::ImePreedit(ImePreedit { text, cursor }) => {
                cursor.is_none_or(|span| text.get(span.range()).is_some())
            }
        }
    }
}

/// The text of an input method's event, which borrows it from the host.
pub const fn text<'a>(event: &InputEvent<'a>) -> Option<&'a str> {
    match *event {
        InputEvent::ImePreedit(ImePreedit { text, .. }) | InputEvent::ImeCommit(text) => Some(text),
        _ => None,
    }
}

/// `event` with its input method's text replaced by `text`; an event without one stays as it is.
pub const fn with_text<'a>(event: InputEvent<'_>, text: &'a str) -> InputEvent<'a> {
    match event {
        InputEvent::ImePreedit(ImePreedit { cursor, .. }) => {
            InputEvent::ImePreedit(ImePreedit { text, cursor })
        }
        InputEvent::ImeCommit(_) => InputEvent::ImeCommit(text),
        InputEvent::PointerMoved(p) => InputEvent::PointerMoved(p),
        InputEvent::PointerLeft => InputEvent::PointerLeft,
        InputEvent::PointerPressed { button, kind } => InputEvent::PointerPressed { button, kind },
        InputEvent::PointerReleased(button) => InputEvent::PointerReleased(button),
        InputEvent::PointerCanceled(button) => InputEvent::PointerCanceled(button),
        InputEvent::Scroll(delta) => InputEvent::Scroll(delta),
        InputEvent::Pinch(factor) => InputEvent::Pinch(factor),
        InputEvent::KeyDown {
            key,
            repeat,
            physical,
            text: key_text,
        } => InputEvent::KeyDown {
            key,
            repeat,
            physical,
            text: key_text,
        },
        InputEvent::KeyUp { key } => InputEvent::KeyUp { key },
        InputEvent::ModifiersChanged(mods) => InputEvent::ModifiersChanged(mods),
        InputEvent::SurfaceFocusLost => InputEvent::SurfaceFocusLost,
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::primitives::input::input_event::InputEvent;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::key_text::KeyText;

    impl InputEvent<'_> {
        /// A first press of `key`, typing what it types on a plain layout;
        /// `physical` is [`Key::Other`], read only for a non-ASCII `Char` under a
        /// command modifier.
        pub fn key_down(key: Key) -> Self {
            Self::KeyDown {
                key,
                repeat: false,
                physical: Key::Other,
                text: KeyText::of_key(key),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::common::span::Span;
    use crate::primitives::input::ime_preedit::ImePreedit;
    use crate::primitives::input::input_event::InputEvent;
    use crate::primitives::input::interaction::wheel_delta::WheelDelta;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::key_text::KeyText;
    use crate::primitives::input::keyboard::modifiers::Modifiers;
    use crate::primitives::input::pointer::{PointerButton, PointerKind};
    use crate::primitives::input::zoom_factor::ZoomFactor;
    use glam::Vec2;

    /// Every scalar-carrying variant is screened and the rest pass; payload-free
    /// arms are listed so a new variant has to be answered here.
    #[test]
    fn ingress_screens_every_scalar_payload_and_admits_the_rest() {
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        for value in bad {
            for axis in [Vec2::new(value, 0.0), Vec2::new(0.0, value)] {
                for event in [
                    InputEvent::PointerMoved(axis),
                    InputEvent::Scroll(WheelDelta::pixels(axis)),
                    InputEvent::Scroll(WheelDelta::notches(axis)),
                    InputEvent::Scroll(WheelDelta {
                        lines: axis,
                        ..WheelDelta::ZERO
                    }),
                    InputEvent::Scroll(WheelDelta {
                        pages: axis,
                        ..WheelDelta::ZERO
                    }),
                ] {
                    assert!(!event.is_valid(), "{event:?}");
                }
            }
        }

        let ok: &[InputEvent<'_>] = &[
            InputEvent::PointerMoved(Vec2::new(-3.5, 12.0)),
            InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, -40.0))),
            InputEvent::Scroll(WheelDelta::notches(Vec2::ZERO)),
            InputEvent::Pinch(ZoomFactor::new(f32::MIN_POSITIVE).unwrap()),
            InputEvent::Pinch(ZoomFactor::new(1.05).unwrap()),
            InputEvent::PointerLeft,
            InputEvent::PointerPressed {
                button: PointerButton::Left,
                kind: PointerKind::Mouse,
            },
            InputEvent::PointerReleased(PointerButton::Right),
            InputEvent::PointerCanceled(PointerButton::Left),
            InputEvent::KeyDown {
                key: Key::Char('a'),
                repeat: false,
                physical: Key::Char('a'),
                text: KeyText::from_char('a'),
            },
            InputEvent::KeyUp {
                key: Key::Char('a'),
            },
            InputEvent::ModifiersChanged(Modifiers::default()),
            InputEvent::SurfaceFocusLost,
            InputEvent::ImePreedit(ImePreedit {
                text: "かな",
                cursor: Some(Span::new(3, 3)),
            }),
            InputEvent::ImeCommit("かな"),
        ];
        for cursor in [Span::new(3, 4), Span::new(1, 2)] {
            let event = InputEvent::ImePreedit(ImePreedit {
                text: "かな",
                cursor: Some(cursor),
            });
            assert!(!event.is_valid(), "{event:?}");
        }
        // No `_` arm: a new variant fails to compile until indexed, and the count
        // fails until it has a case.
        let mut covered = [false; 13];
        for event in ok {
            assert!(event.is_valid(), "{event:?}");
            let idx = match event {
                InputEvent::PointerMoved(_) => 0,
                InputEvent::PointerLeft => 1,
                InputEvent::PointerPressed { .. } => 2,
                InputEvent::PointerReleased(_) => 3,
                InputEvent::Scroll(_) => 4,
                InputEvent::Pinch(_) => 5,
                InputEvent::KeyDown { .. } => 6,
                InputEvent::ModifiersChanged(_) => 7,
                InputEvent::SurfaceFocusLost => 8,
                InputEvent::ImePreedit(_) => 9,
                InputEvent::ImeCommit(_) => 10,
                InputEvent::KeyUp { .. } => 11,
                InputEvent::PointerCanceled(_) => 12,
            };
            covered[idx] = true;
        }
        assert!(
            covered.iter().all(|&c| c),
            "a variant has no valid case: {covered:?}"
        );
    }
}
