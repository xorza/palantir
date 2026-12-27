//! [`Keyboard`]: the keys down, this frame's presses and releases, and the modifiers.

use crate::input::watches::Watches;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::key_text::KeyText;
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

/// What the keyboard leaves behind between events, and this frame's edges.
#[derive(Debug, Default)]
pub(super) struct Keyboard {
    pub(super) presses: Vec<KeyPress>,
    /// The keys down now, as the logical and physical keys of each press: two physical keys can
    /// share one logical key, as both Enter keys do, so each holds its own entry. A second press
    /// of one pair is a lost release and holds nothing more, so a host that drops releases
    /// cannot grow the list past its keyboard. Persists across frames.
    pub(super) held: Vec<HeldKey>,
    /// This frame's releases of the keys watched: a release no one watches wakes no frame, so kept
    /// it would read as one of some later frame.
    pub(super) released: Vec<Key>,
    /// Persists across frames; updated only on `ModifiersChanged` and a focus loss.
    pub(super) modifiers: Modifiers,
}

impl Keyboard {
    /// Note `held` down, unless the press repeats or the pair is down already.
    pub(super) fn hold(&mut self, held: HeldKey, repeat: bool) {
        if !repeat && !self.held.iter().any(|other| other.same_keys(held)) {
            self.held.push(held);
        }
    }

    /// End one hold of `key`, whatever Shift did to its letter since the press, and say whether that
    /// made an edge: it was held, and `watches` names it.
    pub(super) fn release(&mut self, key: Key, watches: &Watches) -> bool {
        let Some(idx) = self.held.iter().position(|held| held.key.same_key(key)) else {
            return false;
        };
        self.held.swap_remove(idx);
        let watched = watches.watches_key(key);
        if watched {
            self.released.push(key);
        }
        watched
    }

    /// The surface lost the keyboard: no modifier is down, and every held key ends, as Bevy's
    /// `ButtonInput` reports it. Says whether that made an edge, as [`Self::release`] does.
    pub(super) fn lose_surface(&mut self, watches: &Watches) -> bool {
        self.modifiers = Modifiers::NONE;
        let before = self.released.len();
        let ended = self.held.drain(..).map(|held| held.key);
        self.released
            .extend(ended.filter(|&key| watches.watches_key(key)));
        self.released.len() > before
    }

    /// Type `text` in place among the presses as if each character had its own key, a piece of
    /// a key's text at a time; no modifiers.
    pub(super) fn type_text(&mut self, text: &str) {
        let mut piece = KeyText::EMPTY;
        for c in text.chars() {
            if !piece.push(c) {
                self.presses.push(KeyPress::typed(piece));
                piece = KeyText::EMPTY;
                piece.push(c);
            }
        }
        if !piece.is_empty() {
            self.presses.push(KeyPress::typed(piece));
        }
    }

    pub(super) const fn holds_any(&self) -> bool {
        !self.held.is_empty()
    }

    pub(super) fn is_held(&self, key: Key) -> bool {
        self.held.iter().any(|held| held.key.same_key(key))
    }

    pub(super) fn was_released(&self, key: Key) -> bool {
        self.released.iter().any(|released| released.same_key(key))
    }

    pub(super) fn end_frame(&mut self) {
        self.presses.clear();
        self.released.clear();
    }
}
