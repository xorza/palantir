//! [`Word`]: small values packed into one hasher write.

/// Values packed into one `u64` from the low bits up, the first lowest, so a hash takes them in
/// one `write_u64`: each write is one more multiply on `FxHasher`'s serial chain.
///
/// `AT` is the next free bit, so each field's offset is a constant of its type and every method is
/// a `const fn`. A word past bit 64 has no field methods, and its `get` fails the build. Each
/// `Word<AT>` has its own impl, written by `fields!`, as stable Rust cannot spell
/// `Word<{ AT + W }>` over a generic `AT` (`generic_const_exprs`). Built by shifts, not a byte
/// cast, so the word is the same on every byte order.
#[derive(Clone, Copy, Debug)]
#[must_use]
pub(crate) struct Word<const AT: u32>(u64);

impl Word<0> {
    #[inline]
    pub(crate) const fn new() -> Self {
        Self(0)
    }
}

impl<const AT: u32> Word<AT> {
    /// The packed word.
    ///
    /// # Panics
    ///
    /// At compile time, when the fields pass bit 64.
    #[inline]
    pub(crate) const fn get(self) -> u64 {
        const { assert!(AT <= 64, "the fields overrun the word") };
        self.0
    }
}

/// `value` widened, checked in debug to fit in `width` bits, which only `u2` and `u24` can miss.
#[inline]
const fn fits(value: u64, width: u32) -> u64 {
    debug_assert!(value >> width == 0, "the value overruns its field");
    value
}

/// Every field on each `Word<AT>`, `AT` one of `$hi + $lo` for every pair: offsets 0 to 63 from
/// sixteen numbers. A field that ends past bit 64 gives a `Word` whose `get` fails the build.
macro_rules! fields {
    ($($hi:literal)*; $lo:tt) => {
        $(fields!(@row $hi $lo);)*
    };
    (@row $hi:literal [$($lo:literal)*]) => {
        $(
            impl Word<{ $hi + $lo }> {
                #[inline]
                pub(crate) const fn bit(self, value: bool) -> Word<{ $hi + $lo + 1 }> {
                    Word(self.0 | ((value as u64) << ($hi + $lo)))
                }

                #[inline]
                pub(crate) const fn u2(self, value: u8) -> Word<{ $hi + $lo + 2 }> {
                    Word(self.0 | (fits(value as u64, 2) << ($hi + $lo)))
                }

                #[inline]
                pub(crate) const fn u8(self, value: u8) -> Word<{ $hi + $lo + 8 }> {
                    Word(self.0 | ((value as u64) << ($hi + $lo)))
                }

                #[inline]
                pub(crate) const fn u16(self, value: u16) -> Word<{ $hi + $lo + 16 }> {
                    Word(self.0 | ((value as u64) << ($hi + $lo)))
                }

                #[inline]
                pub(crate) const fn u24(self, value: u32) -> Word<{ $hi + $lo + 24 }> {
                    Word(self.0 | (fits(value as u64, 24) << ($hi + $lo)))
                }

                #[inline]
                pub(crate) const fn u32(self, value: u32) -> Word<{ $hi + $lo + 32 }> {
                    Word(self.0 | ((value as u64) << ($hi + $lo)))
                }
            }
        )*
    };
}

#[expect(
    dead_code,
    reason = "the table holds every field at every offset, and a pack uses a few"
)]
mod table {
    use crate::common::hash::word::{Word, fits};

    fields!(0 8 16 24 32 40 48 56; [0 1 2 3 4 5 6 7]);
}

#[cfg(test)]
mod tests;
