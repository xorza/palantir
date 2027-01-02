//! [`ContentEpoch`]: what tells every window that something it draws by name was rewritten.

use std::cell::Cell;
use std::rc::Rc;

/// Counts what was rewritten under a name a retained tree draws by: an image updated or freed, a
/// GPU painter edited, an icon set freed, or all of them gone with a lost device. Every clone is the
/// one count of its host, and every window's record baseline carries it. Refused: a count for each
/// kind, as a window has the same to do for any: record again.
#[derive(Clone, Debug, Default)]
pub struct ContentEpoch(Rc<Cell<u32>>);

impl ContentEpoch {
    pub fn get(&self) -> u32 {
        self.0.get()
    }

    pub(crate) fn advance(&self) {
        self.0.set(self.0.get().wrapping_add(1));
    }

    /// Whether `other` is the count of the same host.
    pub(crate) fn is_of(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
