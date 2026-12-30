//! [`NonMaxU32`]: an unsigned index that is never its type's maximum, so `Option<Self>` is as wide
//! as the integer.
//!
//! The value is stored inverted, so `None` takes the niche of the maximum and a column of `None` is
//! zeroed memory.

use std::num::NonZeroU32;

/// A four-byte index below `u32::MAX`.
///
/// No `Ord`: the stored order is the reverse of the value order, so compare [`Self::get`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NonMaxU32(NonZeroU32);

impl NonMaxU32 {
    const LAST: u32 = u32::MAX - 1;

    #[inline]
    pub(crate) const fn new(value: u32) -> Option<Self> {
        match NonZeroU32::new(!value) {
            Some(inverted) => Some(Self(inverted)),
            None => None,
        }
    }

    /// The row `idx` of a table.
    ///
    /// # Panics
    ///
    /// Panics if `idx` is past [`Self::LAST`], at the caller's site, which names the table that
    /// filled.
    #[inline]
    #[track_caller]
    pub(crate) fn from_idx(idx: usize) -> Self {
        match u32::try_from(idx).ok().and_then(Self::new) {
            Some(idx) => idx,
            None => panic!("index {idx} is past the index ceiling {}", Self::LAST),
        }
    }

    #[inline]
    pub(crate) const fn get(self) -> u32 {
        !self.0.get()
    }

    #[inline]
    pub const fn idx(self) -> usize {
        self.get() as usize
    }
}

#[cfg(test)]
mod tests {
    use crate::common::non_max::NonMaxU32;

    /// Zero and `LAST` round-trip; the maximum is the `None` niche, stored as zero bits.
    #[test]
    fn non_max_keeps_every_value_below_max() {
        let zero = NonMaxU32::new(0).unwrap();
        let last = NonMaxU32::new(NonMaxU32::LAST).unwrap();
        assert_eq!(zero.get(), 0);
        assert_eq!(last.get(), u32::MAX - 1);
        assert_eq!(NonMaxU32::new(u32::MAX), None);
        assert_eq!(NonMaxU32::from_idx(41).idx(), 41);
        assert_eq!(size_of::<Option<NonMaxU32>>(), 4);
    }

    #[test]
    #[should_panic(expected = "index 4294967295 is past the index ceiling 4294967294")]
    fn non_max_rejects_the_reserved_maximum() {
        let _ = NonMaxU32::from_idx(u32::MAX as usize);
    }
}
