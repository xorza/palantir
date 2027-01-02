//! [`IconSetId`] — a loaded icon set's identity. Lives in `primitives` because `shape` records it
//! through an [`IconHandle`](crate::primitives::identity::icon_handle::IconHandle).

use crate::common::id_counter::IdCounter;

/// Identity of a loaded icon set: the number of its load in the process, never given again, so a
/// handle that outlives its set or crosses to another host names none. Half of an
/// [`IconHandle`](crate::IconHandle) and of the atlas cache key.
///
/// Two halves, the high one first, so it orders as its number and aligns as the icon index beside
/// it: a `u32` would pad each key and handle that holds one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IconSetId([u16; 2]);

impl IconSetId {
    /// # Panics
    ///
    /// Panics past `u32::MAX` loads in one process.
    pub(crate) fn reserve() -> Self {
        static NEXT: IdCounter = IdCounter::new();
        let number =
            u32::try_from(NEXT.reserve()).expect("fewer than 2^32 icon sets load in one process");
        Self::from_number(number)
    }

    const fn from_number(number: u32) -> Self {
        Self([(number >> 16) as u16, number as u16])
    }

    pub(crate) const fn number(self) -> u32 {
        let Self([high, low]) = self;
        ((high as u32) << 16) | low as u32
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::primitives::identity::icon_set_id::IconSetId;

    impl IconSetId {
        pub const fn fixture(number: u32) -> Self {
            Self::from_number(number)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::identity::icon_set_id::IconSetId;

    /// An id keeps all 32 bits of its number and orders as it.
    #[test]
    fn an_id_is_its_number() {
        let numbers = [1, 0xFFFF, 0x1_0000, 0x1_0001, 0x2_0000, u32::MAX];
        let ids = numbers.map(IconSetId::from_number);
        assert_eq!(ids.map(IconSetId::number), numbers);
        assert!(ids.is_sorted());
    }
}
