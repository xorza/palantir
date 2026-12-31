//! One key-down as the input queue carries it: key, modifiers, repeat.

use glam::Vec2;

use crate::common::platform::PLATFORM;
use crate::primitives::input::key_class::KeyClass;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;

/// One entry of the per-frame keyboard queue. `mods` is captured when the event was pushed: key
/// and modifier events arrive interleaved, so snapshotting at drain time mis-attributes mods on
/// rapid chords.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyPress {
    /// The **logical** key, after layout and Shift (Shift+'a' arrives as `Char('A')`); for
    /// layout-independent matching use [`Self::physical`].
    pub key: Key,
    /// Modifiers when the event was pushed, not drained.
    pub mods: Modifiers,
    /// `true` for OS key-repeat re-emissions; a command that must fire once per press checks it.
    pub repeat: bool,
    /// The key at this physical position, independent of layout (`Char('z')` for the physical Z
    /// key whatever the layout maps it to); lets [`crate::Shortcut`] match a chord whose logical
    /// [`key`](Self::key) is non-Latin (`'ζ'`, see [`crate::Shortcut::matches`]).
    pub physical: Key,
    /// What this press produced to type, where `key` is what it produced to match, see
    /// [`KeyText`]; empty for a named key, a chord, or a pending dead key.
    pub text: KeyText,
    /// Where the pointer was when the event was pushed, in the window's logical pixels, for a
    /// command that acts there; `None` with no pointer over the window.
    pub pointer_pos: Option<Vec2>,
}

impl KeyPress {
    /// What kind of press this is, which decides the input scope that takes it.
    pub fn class(self) -> KeyClass {
        KeyClass::of(self)
    }

    /// A press that typed `text` and is no key (an IME commit); no modifiers and no pointer.
    pub(crate) const fn typed(text: KeyText) -> Self {
        Self {
            key: Key::Other,
            mods: Modifiers::NONE,
            repeat: false,
            physical: Key::Other,
            text,
            pointer_pos: None,
        }
    }

    /// The physical key [`Shortcut::matches`](crate::Shortcut::matches) tries a command chord
    /// against after the logical one: where that is not Latin, or where Shift turned a digit into
    /// a symbol. Dvorak and AZERTY already produce ASCII letters, so retrying those would fire the
    /// wrong chord.
    pub(crate) fn physical_retry(self) -> Option<Key> {
        let non_latin = matches!(self.key, Key::Char(c) if !c.is_ascii());
        let shifted_digit =
            self.mods.contains(Modifiers::SHIFT) && matches!(self.physical, Key::Char('0'..='9'));
        (non_latin || shifted_digit).then_some(self.physical)
    }

    /// Whether this press typed its [`Self::text`], the one rule the key classifier and text fields share.
    pub(crate) fn types_text(self) -> bool {
        !self.text.is_empty() && self.mods.compose_text(PLATFORM)
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::key_press::KeyPress;
    use crate::primitives::input::keyboard::key_text::KeyText;
    use crate::primitives::input::keyboard::modifiers::Modifiers;

    impl KeyPress {
        /// A first press of `key` under `mods`, typing what the key types on a plain layout;
        /// `physical` is [`Key::Other`] (only a chord with a command modifier consults
        /// it).
        pub fn with(key: Key, mods: Modifiers) -> Self {
            Self {
                key,
                mods,
                repeat: false,
                physical: Key::Other,
                text: KeyText::of_key(key),
                pointer_pos: None,
            }
        }
    }
}
