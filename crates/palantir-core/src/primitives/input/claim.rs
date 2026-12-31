//! [`Claim`]: what an overlay takes from the planes below it.

/// What a key scope takes from the planes below its own: an overlay's barrier, as its flags carry it
/// ([`OverlayScope::claim`](crate::widget::OverlayScope::claim)).
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Claim {
    /// Nothing: a widget's own scope, as a button's Space and Enter, says only which keys it takes.
    #[default]
    None = 0,
    /// The keys and the pointer. Tab walks the stops of the overlay alone.
    Keys = 1,
    /// The focus too, as the overlay becomes the topmost that takes it.
    KeysAndFocus = 2,
}

impl Claim {
    /// Whether the planes below are cut off.
    #[inline]
    pub(crate) const fn blocks_below(self) -> bool {
        !matches!(self, Self::None)
    }
}
