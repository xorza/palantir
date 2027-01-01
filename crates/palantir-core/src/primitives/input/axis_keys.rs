//! [`AxisKeys`]: how a key press moves a value along one axis.

use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};

/// How many steps one under Shift counts.
const SHIFT_STEPS: i32 = 10;

/// The keys that move a value along one axis, by pairs. The constants are the sets the shipped
/// widgets take; one of your own names its pairs.
///
/// ```
/// use palantir_core::widget::{AxisKeys, Travel, WidgetInput};
///
/// /// A dial of 0 to 100 by 5, whose page is a quarter.
/// fn turn(value: &mut i32, input: WidgetInput<'_>) {
///     let WidgetInput::Key(&press) = input else { return };
///     let Some(travel) = AxisKeys::SLIDER.travel(press) else { return };
///     *value = match travel {
///         Travel::Steps(steps) => (*value + 5 * steps).clamp(0, 100),
///         Travel::Pages(pages) => (*value + 25 * pages).clamp(0, 100),
///         Travel::Start => 0,
///         Travel::End => 100,
///     };
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisKeys {
    /// The pairs that move a step, or ten under Shift.
    pub steps: &'static [KeyPair],
    /// The pair that moves a page.
    pub page: Option<KeyPair>,
    /// The pair that jumps to either end.
    pub ends: Option<KeyPair>,
}

/// Two keys that move one value apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPair {
    /// The key that moves it toward the start.
    pub back: Key,
    /// The key that moves it toward the end.
    pub forward: Key,
}

/// What a key asks of a value, counted and not scaled: each widget moves by a unit of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Travel {
    /// To move this many steps toward the end, or toward the start where negative.
    Steps(i32),
    /// To move this many pages toward the end, or toward the start where negative.
    Pages(i32),
    /// To jump to where the axis starts: a slider's least value.
    Start,
    /// To jump to where it ends.
    End,
}

const HORIZONTAL: KeyPair = KeyPair {
    back: Key::ArrowLeft,
    forward: Key::ArrowRight,
};
const VERTICAL: KeyPair = KeyPair {
    back: Key::ArrowUp,
    forward: Key::ArrowDown,
};
/// Up for more, as a number grows.
const RISING: KeyPair = KeyPair {
    back: Key::ArrowDown,
    forward: Key::ArrowUp,
};
const PAGES_RISING: KeyPair = KeyPair {
    back: Key::PageDown,
    forward: Key::PageUp,
};
const HOME_END: KeyPair = KeyPair {
    back: Key::Home,
    forward: Key::End,
};

impl AxisKeys {
    /// A slider's keys: Right and Up step toward the end, Left and Down toward the start, Page Up
    /// and Page Down move a page, Home and End jump to the ends
    /// ([WAI-ARIA](https://www.w3.org/WAI/ARIA/apg/patterns/slider/)).
    pub const SLIDER: Self = Self {
        steps: &[HORIZONTAL, RISING],
        page: Some(PAGES_RISING),
        ends: Some(HOME_END),
    };

    /// A spin button's keys: Up and Down step, Page Up and Page Down move a page, Home and End
    /// jump to the ends; Left and Right stay with its text
    /// ([WAI-ARIA](https://www.w3.org/WAI/ARIA/apg/patterns/spinbutton/)).
    pub const SPIN_BUTTON: Self = Self {
        steps: &[RISING],
        page: Some(PAGES_RISING),
        ends: Some(HOME_END),
    };

    /// The keys of a divider between two panes side by side: Left and Right step, Home and End
    /// jump to the ends ([WAI-ARIA](https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/)).
    pub const SPLITTER_X: Self = Self {
        steps: &[HORIZONTAL],
        page: None,
        ends: Some(HOME_END),
    };

    /// [`Self::SPLITTER_X`] for stacked panes: Up and Down step, Down toward the end.
    pub const SPLITTER_Y: Self = Self {
        steps: &[VERTICAL],
        page: None,
        ends: Some(HOME_END),
    };

    /// What `press` asks of the value; `None` for a key that is none of these, and for one held
    /// with Ctrl, Alt or the command key, which is the app's. Shift makes a step ten, and is no
    /// part of a page or an end. Where the key types a character, the modifiers that type it ask
    /// nothing more: Shift+= is one step of `+`.
    pub fn travel(self, press: KeyPress) -> Option<Travel> {
        let plain = press.types_text() || Shortcut::key(press.key).matches(press);
        let shifted = !plain && Shortcut::new(ShortcutMods::SHIFT, press.key).matches(press);
        if !plain && !shifted {
            return None;
        }
        let sign = |pair: &KeyPair| pair.sign_of(press.key);
        if let Some(sign) = self.steps.iter().find_map(sign) {
            return Some(Travel::Steps(if shifted {
                sign * SHIFT_STEPS
            } else {
                sign
            }));
        }
        if shifted {
            return None;
        }
        if let Some(sign) = self.page.as_ref().and_then(sign) {
            return Some(Travel::Pages(sign));
        }
        let sign = self.ends.as_ref().and_then(sign)?;
        Some(if sign < 0 { Travel::Start } else { Travel::End })
    }

    /// The classes of these keys: what the widget they move takes as its
    /// [input scope](crate::Configure::input_scope).
    pub fn scope(self) -> KeyFilter {
        let pairs = self.steps.iter().chain(&self.page).chain(&self.ends);
        pairs
            .flat_map(|pair| [pair.back, pair.forward])
            .fold(KeyFilter::NONE, |scope, key| {
                let plain = KeyPress {
                    key,
                    ..KeyPress::typed(KeyText::EMPTY)
                };
                scope.union(plain.class().filter())
            })
    }
}

impl KeyPair {
    /// -1 for the key back, 1 for the one forward.
    fn sign_of(self, key: Key) -> Option<i32> {
        if key.same_key(self.back) {
            Some(-1)
        } else {
            key.same_key(self.forward).then_some(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::common::platform::{PLATFORM, Platform};
    use crate::primitives::input::axis_keys::*;
    use crate::primitives::input::keyboard::modifiers::Modifiers;

    /// Each role's keys, by what they ask: an arrow a step and ten under Shift, Page Up and Down a
    /// page, Home and End an end; any other key, and any under a command modifier, nothing.
    #[test]
    fn a_press_asks_by_the_roles_keys() {
        let none = Modifiers::NONE;
        let shift = Modifiers::SHIFT;
        let step = |steps| Some(Travel::Steps(steps));
        let page = |pages| Some(Travel::Pages(pages));
        let (start, end) = (Some(Travel::Start), Some(Travel::End));
        for (key, mods, [slider, spin, across, down]) in [
            (Key::ArrowLeft, none, [step(-1), None, step(-1), None]),
            (Key::ArrowRight, none, [step(1), None, step(1), None]),
            (Key::ArrowUp, none, [step(1), step(1), None, step(-1)]),
            (Key::ArrowDown, none, [step(-1), step(-1), None, step(1)]),
            (Key::ArrowUp, shift, [step(10), step(10), None, step(-10)]),
            (Key::ArrowLeft, shift, [step(-10), None, step(-10), None]),
            (Key::PageUp, none, [page(1), page(1), None, None]),
            (Key::PageDown, none, [page(-1), page(-1), None, None]),
            (Key::PageUp, shift, [None; 4]),
            (Key::Home, none, [start; 4]),
            (Key::End, none, [end; 4]),
            (Key::End, shift, [None; 4]),
            (Key::Tab, none, [None; 4]),
            (Key::Char('a'), none, [None; 4]),
            (Key::ArrowUp, Modifiers::CTRL, [None; 4]),
            (Key::ArrowUp, Modifiers::ALT, [None; 4]),
            (Key::ArrowUp, Modifiers::META, [None; 4]),
            (Key::ArrowUp, shift | Modifiers::CTRL, [None; 4]),
            (Key::End, Modifiers::CTRL, [None; 4]),
        ] {
            let asked = [
                AxisKeys::SLIDER,
                AxisKeys::SPIN_BUTTON,
                AxisKeys::SPLITTER_X,
                AxisKeys::SPLITTER_Y,
            ]
            .map(|keys| keys.travel(KeyPress::with(key, mods)));
            assert_eq!(asked, [slider, spin, across, down], "{mods:?} {key:?}");
        }
    }

    /// A scope takes the classes of its own keys: the pages' where it has pages, and text for
    /// characters.
    #[test]
    fn a_scope_takes_the_classes_of_its_keys() {
        let caret = KeyFilter::CARET;
        assert_eq!(AxisKeys::SLIDER.scope(), caret | KeyFilter::PAGE);
        assert_eq!(AxisKeys::SPIN_BUTTON.scope(), caret | KeyFilter::PAGE);
        assert_eq!(AxisKeys::SPLITTER_X.scope(), caret);

        let brackets = AxisKeys {
            steps: &[KeyPair {
                back: Key::Char('['),
                forward: Key::Char(']'),
            }],
            page: None,
            ends: None,
        };
        assert_eq!(brackets.scope(), KeyFilter::TEXT);
    }

    /// A pair of characters moves by what is typed, however the layout types it: Shift over `=`
    /// and AltGr over a digit are part of the character, and Caps Lock changes only its case. A
    /// chord on the same key is still the app's.
    #[test]
    fn a_typed_pair_moves_one_step_a_character() {
        const SIGNS: AxisKeys = AxisKeys {
            steps: &[KeyPair {
                back: Key::Char('-'),
                forward: Key::Char('+'),
            }],
            page: Some(KeyPair {
                back: Key::Char('a'),
                forward: Key::Char('d'),
            }),
            ends: None,
        };
        let alt_gr = match PLATFORM {
            Platform::Mac => Modifiers::ALT,
            Platform::Windows | Platform::Linux => Modifiers::CTRL | Modifiers::ALT,
        };
        for (c, mods, asked) in [
            ('-', Modifiers::NONE, Some(Travel::Steps(-1))),
            ('+', Modifiers::NONE, Some(Travel::Steps(1))),
            ('+', Modifiers::SHIFT, Some(Travel::Steps(1))),
            ('+', alt_gr, Some(Travel::Steps(1))),
            ('D', Modifiers::NONE, Some(Travel::Pages(1))),
            ('A', Modifiers::SHIFT, Some(Travel::Pages(-1))),
            ('b', Modifiers::NONE, None),
            ('+', Modifiers::CTRL, None),
            ('+', Modifiers::CTRL | Modifiers::SHIFT, None),
        ] {
            let press = KeyPress::with(Key::Char(c), mods);
            assert_eq!(SIGNS.travel(press), asked, "{mods:?} {c}");
        }
    }
}
