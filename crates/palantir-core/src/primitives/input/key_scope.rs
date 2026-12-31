//! [`KeyScope`]: the keys a widget takes while the focus is in it.

use crate::primitives::input::key_class::{KeyClass, KeyFilter};
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::shortcut::Shortcut;

/// The keys an [input scope](crate::Configure::input_scope) takes while the focus is in it: whole
/// classes of them, and chords by name. So an editor owns the `Ctrl+D` it binds, and leaves
/// `Ctrl+S` to the app around it.
///
/// ```
/// # use palantir_core::{KeyFilter, KeyScope, Shortcut};
/// const KEYS: KeyScope = KeyScope::new(KeyFilter::TEXT_FIELD).with_chords(&[Shortcut::ctrl('D')]);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct KeyScope {
    filter: KeyFilter,
    chords: &'static [Shortcut],
}

/// What the keyboard brings to a scope.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Keystroke {
    Press(KeyPress),
    /// Text an input method committed, with no press of its own.
    Committed,
}

impl KeyScope {
    /// The scope that takes the classes of `filter`, and no chord by name.
    pub const fn new(filter: KeyFilter) -> Self {
        Self {
            filter,
            chords: &[],
        }
    }

    /// Takes each of `chords` too, in place of those named before.
    pub const fn with_chords(self, chords: &'static [Shortcut]) -> Self {
        Self { chords, ..self }
    }

    /// Takes the classes of `filter` too.
    pub const fn union(self, filter: KeyFilter) -> Self {
        Self {
            filter: self.filter.union(filter),
            ..self
        }
    }

    /// Whether this scope takes `press`: its class, or a chord it names. A press that types under a
    /// command modifier is text and no chord, as AltGr holds the modifiers of one.
    pub fn takes(self, press: KeyPress) -> bool {
        let composed = press.types_text() && press.mods.has_command();
        self.filter.takes(press.class())
            || (!composed && self.chords.iter().any(|chord| chord.matches(press)))
    }

    /// Whether this scope takes what the keyboard brings.
    pub(crate) fn takes_stroke(self, stroke: Keystroke) -> bool {
        match stroke {
            Keystroke::Press(press) => self.takes(press),
            Keystroke::Committed => self.takes_text(),
        }
    }

    /// Whether this scope types.
    pub(crate) const fn takes_text(self) -> bool {
        self.filter.takes(KeyClass::Text)
    }

    /// Whether this scope takes any key.
    pub(crate) const fn is_scope(self) -> bool {
        !self.filter.is_empty() || !self.chords.is_empty()
    }

    pub(crate) const fn filter(self) -> KeyFilter {
        self.filter
    }

    pub(crate) const fn named_chords(self) -> &'static [Shortcut] {
        self.chords
    }
}

impl From<KeyFilter> for KeyScope {
    fn from(filter: KeyFilter) -> Self {
        Self::new(filter)
    }
}

#[cfg(test)]
mod tests {
    use crate::common::platform::{self, PLATFORM};
    use crate::primitives::input::key_class::KeyFilter;
    use crate::primitives::input::key_scope::{KeyScope, Keystroke};
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::key_press::KeyPress;
    use crate::primitives::input::keyboard::modifiers::Modifiers;
    use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};

    /// A scope takes a chord by its modifiers too, on any class of key: another chord on one of its
    /// letters is not its own. A letter of a non-Latin layout is read by its physical key, and one
    /// typed through AltGr is no chord.
    #[test]
    fn a_scope_takes_the_chords_it_names_and_no_others() {
        const CHORDS: [Shortcut; 5] = [
            Shortcut::ctrl('Z'),
            Shortcut::ctrl('V'),
            Shortcut::new(ShortcutMods::CTRL.union(ShortcutMods::ALT), Key::Char('V')),
            Shortcut::new(ShortcutMods::CTRL, Key::ArrowUp),
            Shortcut::key(Key::Char('g')),
        ];
        let ctrl = Modifiers::CTRL;
        let ctrl_shift = ctrl | Modifiers::SHIFT;
        let ctrl_alt = ctrl | Modifiers::ALT;
        // AltGr off macOS, which types the key.
        let with_alt = platform::option_composes(PLATFORM);
        let bare = KeyScope::new(KeyFilter::NONE);
        let chords = bare.with_chords(&CHORDS);
        for (key, physical, mods, takes) in [
            (Key::Char('z'), Key::Char('z'), ctrl, true),
            (Key::Char('я'), Key::Char('z'), ctrl, true),
            (Key::Char('Z'), Key::Char('z'), ctrl_shift, false),
            (Key::Char('я'), Key::Char('z'), ctrl_shift, false),
            (Key::Char('v'), Key::Char('v'), ctrl, true),
            (Key::Char('v'), Key::Char('v'), ctrl_alt, with_alt),
            (Key::Char('z'), Key::Char('z'), Modifiers::NONE, false),
            (Key::Char('g'), Key::Char('g'), Modifiers::NONE, true),
            (Key::Char('g'), Key::Char('g'), ctrl, false),
            (Key::Char('s'), Key::Char('s'), ctrl, false),
            (Key::ArrowUp, Key::ArrowUp, ctrl, true),
            (Key::ArrowUp, Key::ArrowUp, Modifiers::NONE, false),
            (Key::ArrowDown, Key::ArrowDown, ctrl, false),
        ] {
            let press = KeyPress {
                physical,
                ..KeyPress::with(key, mods)
            };
            let label = format!("{key:?} on {physical:?} under {mods:?}");
            assert_eq!(chords.takes(press), takes, "{label}");
            assert_eq!(
                chords.takes_stroke(Keystroke::Press(press)),
                takes,
                "{label}"
            );
            assert!(!bare.takes(press), "{label}: the scope with no chords");
            let every = bare.union(KeyFilter::ALL);
            assert!(every.takes(press), "{label}: the scope of every class");
        }
    }

    /// Committed text has no press: a scope of the text class takes it, whatever its chords.
    #[test]
    fn committed_text_goes_by_its_class() {
        const CHORDS: [Shortcut; 1] = [Shortcut::ctrl('D')];
        for (scope, types, is_scope) in [
            (KeyScope::default(), false, false),
            (KeyScope::default().with_chords(&CHORDS), false, true),
            (KeyScope::from(KeyFilter::ENTER), false, true),
            (KeyScope::from(KeyFilter::TEXT), true, true),
        ] {
            assert_eq!(scope.takes_stroke(Keystroke::Committed), types, "{scope:?}");
            assert_eq!(scope.is_scope(), is_scope, "{scope:?}");
        }
    }
}
