//! [`TabKey`]: a tab's stable identity within its strip.

use palantir_core::WidgetId;
use std::hash::Hash;

/// A tab's stable identity within one strip, from a value the caller names the tab by, so hover,
/// animation and drag follow the tab when tabs close or reorder. Every id the strip derives for a
/// chip comes from it. Refused: a raw `u64`, which invited hand-picked numbers that collide; a bare
/// [`WidgetId`], which the compiler would take for a chip's id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabKey(WidgetId);

impl TabKey {
    /// The key of `value`, by its hash: equal values give equal keys.
    pub fn from_hash(value: impl Hash) -> Self {
        Self(WidgetId::from_hash(value))
    }
}
