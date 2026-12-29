//! Key classification: the axis input scopes arbitrate on.
//!
//! A scope declares which [`KeyClass`]es it takes via [`KeyFilter`], so a focused editor can own
//! `Ctrl+Z` while `Ctrl+S` reaches the app.

use crate::common::flag_set::flag_set;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};

/// What kind of key press this is. Exactly one class per press.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeyClass {
    /// Printable characters other than a space, and Backspace and Delete, which take them back,
    /// under any modifiers.
    Text,
    /// Space under no command modifier: what a focused button or toggle acts on, and a field
    /// types.
    Space,
    /// Enter under no command modifier: what a focused button, a field's commit or a form acts on.
    Enter,
    /// Ctrl+Z/X/C/V/A, Ctrl+Shift+Z.
    Edit,
    /// Arrows, Home and End, under any modifiers.
    Caret,
    /// PageUp and PageDown.
    Page,
    /// Tab and Shift+Tab: focus traversal.
    Focus,
    /// Tab under a command modifier (Ctrl+Tab).
    Cycle,
    /// Escape, under any modifiers. A field that yields it
    /// (`TextEdit::escape_falls_through`) drops the class.
    Escape,
    /// Command chords outside the edit family, and function keys.
    Accelerator,
}

/// The chords of [`KeyClass::Edit`], which a text field acts on; any other chord on their letters
/// is the app's. Kept in step with `EditAction::shortcut` by a test in `widgets::text_edit`.
const EDIT_CHORDS: [Shortcut; 6] = [
    Shortcut::ctrl('Z'),
    Shortcut::new(
        ShortcutMods::CTRL.union(ShortcutMods::SHIFT),
        Key::Char('Z'),
    ),
    Shortcut::ctrl('X'),
    Shortcut::ctrl('C'),
    Shortcut::ctrl('V'),
    Shortcut::ctrl('A'),
];

impl KeyClass {
    /// Classify one press; [`KeyPress::class`] is the door to it.
    ///
    /// Exhaustive over [`Key`] so a new variant must pick a class.
    pub(super) fn of(press: KeyPress) -> Self {
        // Ahead of typed text, which they carry too, so a widget can take them alone.
        match press.key {
            Key::Char(' ') if !press.mods.has_command() => return Self::Space,
            Key::Enter if !press.mods.has_command() => return Self::Enter,
            _ => {}
        }
        // Typed text wins whatever the key is called; whether modifiers
        // compose text is the platform's rule (`KeyPress::types_text`).
        if press.types_text() {
            return Self::Text;
        }
        match press.key {
            Key::Escape => Self::Escape,
            Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::Home
            | Key::End => Self::Caret,
            Key::PageUp | Key::PageDown => Self::Page,
            Key::Tab if press.mods.has_command() => Self::Cycle,
            Key::Tab => Self::Focus,
            Key::Backspace | Key::Delete => Self::Text,
            // A command modifier turns a typed key into a chord; Shift does not.
            Key::Char(_) if !press.mods.has_command() => Self::Text,
            Key::Char(_) if EDIT_CHORDS.iter().any(|chord| chord.matches(press)) => Self::Edit,
            Key::Char(_) | Key::Enter => Self::Accelerator,
            Key::F1
            | Key::F2
            | Key::F3
            | Key::F4
            | Key::F5
            | Key::F6
            | Key::F7
            | Key::F8
            | Key::F9
            | Key::F10
            | Key::F11
            | Key::F12 => Self::Accelerator,
            Key::Other => Self::Accelerator,
        }
    }
}

flag_set! {
    /// The key classes a scope takes while it is on the active path.
    ///
    /// A press goes to the deepest scope whose filter contains its class.
    pub struct KeyFilter: u16, packed {
        /// Takes [`KeyClass::Text`].
        const TEXT   = 1 << 0;
        /// Takes [`KeyClass::Edit`].
        const EDIT   = 1 << 1;
        /// Takes [`KeyClass::Caret`].
        const CARET  = 1 << 2;
        /// Takes [`KeyClass::Page`].
        const PAGE   = 1 << 3;
        /// Takes [`KeyClass::Focus`].
        const FOCUS  = 1 << 4;
        /// Takes [`KeyClass::Cycle`].
        const CYCLE  = 1 << 5;
        /// Takes [`KeyClass::Escape`].
        const ESCAPE = 1 << 6;
        /// Takes [`KeyClass::Accelerator`].
        const ACCELERATOR = 1 << 7;
        /// Takes [`KeyClass::Space`].
        const SPACE  = 1 << 8;
        /// Takes [`KeyClass::Enter`].
        const ENTER  = 1 << 9;
    }
}

impl KeyFilter {
    /// A focused text field. `ACCELERATOR` is absent so application chords fall through while
    /// typing; `PAGE`, `FOCUS` and `CYCLE` because a field acts on none of them.
    pub const TEXT_FIELD: Self = Self::TEXT
        .union(Self::SPACE)
        .union(Self::ENTER)
        .union(Self::EDIT)
        .union(Self::CARET)
        .union(Self::ESCAPE);

    /// Whether this filter takes `class`.
    #[inline]
    pub const fn takes(self, class: KeyClass) -> bool {
        self.contains(match class {
            KeyClass::Text => Self::TEXT,
            KeyClass::Space => Self::SPACE,
            KeyClass::Enter => Self::ENTER,
            KeyClass::Edit => Self::EDIT,
            KeyClass::Caret => Self::CARET,
            KeyClass::Page => Self::PAGE,
            KeyClass::Focus => Self::FOCUS,
            KeyClass::Cycle => Self::CYCLE,
            KeyClass::Escape => Self::ESCAPE,
            KeyClass::Accelerator => Self::ACCELERATOR,
        })
    }

    /// [`Self::NONE`] stores "not a scope", fitting the filter in spare
    /// [`crate::scene::node::node_flags::NodeFlags`] bits.
    #[inline]
    pub(crate) const fn is_scope(self) -> bool {
        !self.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use crate::common::platform::{self, PLATFORM};
    use crate::primitives::input::key_class::{KeyClass, KeyFilter};
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::key_press::KeyPress;
    use crate::primitives::input::keyboard::modifiers::Modifiers;

    #[test]
    fn a_filter_takes_a_press_by_its_class() {
        let field = KeyFilter::TEXT_FIELD;
        let typed = KeyPress::with(Key::Char('a'), Modifiers::default());
        let escape = KeyPress::with(Key::Escape, Modifiers::default());

        assert!(field.takes(typed.class()), "a field takes text");
        assert!(field.takes(escape.class()), "and Escape, to cancel");

        let yields_escape = field.difference(KeyFilter::ESCAPE);
        assert!(!yields_escape.takes(escape.class()));
        assert!(yields_escape.takes(typed.class()));

        let save = KeyPress::with(Key::Char('S'), Modifiers::CTRL);
        assert_eq!(save.class(), KeyClass::Accelerator);
        assert!(!field.takes(save.class()));
        let shifted = KeyPress::with(Key::Char('S'), Modifiers::default());
        assert!(field.takes(shifted.class()));
    }

    /// Space and Enter are classes of their own under no command modifier, which a field takes
    /// beside text and a button's scope takes without it; under one they are chords. The keys that
    /// take text back are typing, under a modifier too, as they take a word back there.
    #[test]
    fn space_and_enter_split_from_text() {
        let none = Modifiers::NONE;
        let cases = [
            (Key::Char(' '), none, KeyClass::Space),
            (Key::Char(' '), Modifiers::SHIFT, KeyClass::Space),
            (Key::Char(' '), Modifiers::CTRL, KeyClass::Accelerator),
            (Key::Enter, none, KeyClass::Enter),
            (Key::Enter, Modifiers::SHIFT, KeyClass::Enter),
            (Key::Enter, Modifiers::CTRL, KeyClass::Accelerator),
            (Key::Char('f'), none, KeyClass::Text),
            (Key::Backspace, none, KeyClass::Text),
            (Key::Delete, none, KeyClass::Text),
            (Key::Backspace, Modifiers::CTRL, KeyClass::Text),
        ];
        let button = KeyFilter::SPACE.union(KeyFilter::ENTER);
        for (key, mods, class) in cases {
            let press = KeyPress::with(key, mods);
            assert_eq!(press.class(), class, "{key:?} under {mods:?}");
            let typed = matches!(class, KeyClass::Text | KeyClass::Space | KeyClass::Enter);
            assert_eq!(
                KeyFilter::TEXT_FIELD.takes(press.class()),
                typed,
                "{key:?} under {mods:?}"
            );
            assert_eq!(
                button.takes(press.class()),
                matches!(class, KeyClass::Space | KeyClass::Enter),
                "{key:?} under {mods:?}"
            );
            assert_eq!(
                KeyFilter::TEXT.takes(press.class()),
                class == KeyClass::Text
            );
        }
    }

    /// Only the chords a field acts on are edits: another chord on one of their letters reaches the
    /// app past a focused field, and a letter of a non-Latin layout is read by its physical key.
    #[test]
    fn a_chord_is_an_edit_by_its_modifiers_too() {
        let ctrl = Modifiers::CTRL;
        let ctrl_shift = ctrl | Modifiers::SHIFT;
        let ctrl_alt = ctrl | Modifiers::ALT;
        // AltGr off macOS, which types the key.
        let with_alt = if platform::option_composes(PLATFORM) {
            KeyClass::Accelerator
        } else {
            KeyClass::Text
        };
        let cases = [
            (Key::Char('z'), Key::Char('z'), ctrl, KeyClass::Edit),
            (Key::Char('Z'), Key::Char('z'), ctrl_shift, KeyClass::Edit),
            (Key::Char('я'), Key::Char('z'), ctrl, KeyClass::Edit),
            (Key::Char('я'), Key::Char('z'), ctrl_shift, KeyClass::Edit),
            (
                Key::Char('A'),
                Key::Char('a'),
                ctrl_shift,
                KeyClass::Accelerator,
            ),
            (
                Key::Char('C'),
                Key::Char('c'),
                ctrl_shift,
                KeyClass::Accelerator,
            ),
            (
                Key::Char('с'),
                Key::Char('c'),
                ctrl_shift,
                KeyClass::Accelerator,
            ),
            (Key::Char('v'), Key::Char('v'), ctrl_alt, with_alt),
            (Key::Char('b'), Key::Char('b'), ctrl, KeyClass::Accelerator),
        ];
        for (key, physical, mods, class) in cases {
            let press = KeyPress {
                physical,
                ..KeyPress::with(key, mods)
            };
            assert_eq!(
                press.class(),
                class,
                "{key:?} on {physical:?} under {mods:?}"
            );
            assert_eq!(
                KeyFilter::TEXT_FIELD.takes(press.class()),
                class != KeyClass::Accelerator
            );
        }
    }

    /// Navigation class per key, and whether a text field takes it.
    #[test]
    fn navigation_keys_split_four_ways() {
        let none = Modifiers::NONE;
        let shift = Modifiers::SHIFT;
        let ctrl = Modifiers::CTRL;
        let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
        let alt = Modifiers::ALT;
        let mac_ctrl = none | Modifiers::MAC_CTRL;
        let cases = [
            (Key::ArrowLeft, none, KeyClass::Caret, true),
            (Key::ArrowRight, shift, KeyClass::Caret, true),
            (Key::ArrowUp, ctrl, KeyClass::Caret, true),
            (Key::ArrowDown, none, KeyClass::Caret, true),
            (Key::Home, ctrl_shift, KeyClass::Caret, true),
            (Key::End, none, KeyClass::Caret, true),
            (Key::PageUp, none, KeyClass::Page, false),
            (Key::PageDown, shift, KeyClass::Page, false),
            (Key::Tab, none, KeyClass::Focus, false),
            (Key::Tab, shift, KeyClass::Focus, false),
            (Key::Tab, ctrl, KeyClass::Cycle, false),
            (Key::Tab, ctrl_shift, KeyClass::Cycle, false),
            (Key::Tab, alt, KeyClass::Cycle, false),
            (Key::Tab, mac_ctrl, KeyClass::Cycle, false),
        ];
        for (key, mods, class, field_takes) in cases {
            let press = KeyPress::with(key, mods);
            assert_eq!(press.class(), class, "{key:?} under {mods:?}");
            assert_eq!(
                KeyFilter::TEXT_FIELD.takes(press.class()),
                field_takes,
                "{key:?} under {mods:?}",
            );
        }
    }
}
