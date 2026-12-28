//! [`Keyboard`]: the keys down and the modifiers.

use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;

/// One press held down: the logical key it reported and the physical key it came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HeldKey {
    pub(super) key: Key,
    pub(super) physical: Key,
}

impl HeldKey {
    fn same_keys(self, other: Self) -> bool {
        self.physical == other.physical && self.key.same_key(other.key)
    }
}

/// What the keyboard leaves behind between events.
#[derive(Debug, Default)]
pub(super) struct Keyboard {
    /// The keys down now, as the logical and physical keys of each press: two physical keys can
    /// share one logical key, as both Enter keys do, so each holds its own entry. A second press
    /// of one pair is a lost release and holds nothing more, so a host that drops releases
    /// cannot grow the list past its keyboard. Persists across frames.
    pub(super) held: Vec<HeldKey>,
    /// Updated only on `ModifiersChanged` and a focus loss.
    pub(super) modifiers: Modifiers,
}

impl Keyboard {
    /// Note `held` down, unless the press repeats or the pair is down already.
    pub(super) fn hold(&mut self, held: HeldKey, repeat: bool) {
        if !repeat && !self.held.iter().any(|other| other.same_keys(held)) {
            self.held.push(held);
        }
    }

    /// End one hold of `key`, whatever Shift did to its letter since the press, and say whether it
    /// was held.
    pub(super) fn release(&mut self, key: Key) -> bool {
        let Some(idx) = self.held.iter().position(|held| held.key.same_key(key)) else {
            return false;
        };
        self.held.swap_remove(idx);
        true
    }

    /// End one hold with no release, as the surface lost the keyboard: each held key ends then, as
    /// Bevy's `ButtonInput` reports it.
    pub(super) fn lose_hold(&mut self) -> Option<Key> {
        self.held.pop().map(|held| held.key)
    }

    pub(super) const fn holds_any(&self) -> bool {
        !self.held.is_empty()
    }

    pub(super) fn is_held(&self, key: Key) -> bool {
        self.held.iter().any(|held| held.key.same_key(key))
    }
}
