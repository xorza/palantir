//! [`Word`]: small values packed into one hasher write.

/// Values packed into one `u64` from the low bits up, the first lowest, so a hash takes them in
/// one `write_u64`: each write is one more multiply on `FxHasher`'s serial chain.
///
/// Built by shifts, not a byte cast, so the word is the same on every byte order. Every method is
/// inlined and each field's offset a constant, so a word compiles to its shifts alone. Refused: the
/// offset as a const parameter of the type, which finds an overrun at compile time but needs an
/// impl for each of the 64 offsets, as stable Rust cannot spell `Word<{ AT + W }>`.
#[derive(Clone, Copy, Debug)]
#[must_use]
pub(crate) struct Word {
    bits: u64,
    /// The next free bit.
    at: u32,
}

impl Word {
    #[inline]
    pub(crate) const fn new() -> Self {
        Self { bits: 0, at: 0 }
    }

    /// The packed word.
    #[inline]
    pub(crate) const fn get(self) -> u64 {
        self.bits
    }

    #[inline]
    pub(crate) const fn bit(self, value: bool) -> Self {
        self.field(value as u64, 1)
    }

    #[inline]
    pub(crate) const fn u2(self, value: u8) -> Self {
        self.field(value as u64, 2)
    }

    #[inline]
    pub(crate) const fn u8(self, value: u8) -> Self {
        self.field(value as u64, 8)
    }

    #[inline]
    pub(crate) const fn u16(self, value: u16) -> Self {
        self.field(value as u64, 16)
    }

    #[inline]
    pub(crate) const fn u24(self, value: u32) -> Self {
        self.field(value as u64, 24)
    }

    #[inline]
    pub(crate) const fn u32(self, value: u32) -> Self {
        self.field(value as u64, 32)
    }

    #[inline]
    const fn field(self, value: u64, width: u32) -> Self {
        debug_assert!(self.at + width <= u64::BITS, "the fields overrun the word");
        debug_assert!(value >> width == 0, "the value overruns its field");
        Self {
            bits: self.bits | (value << self.at),
            at: self.at + width,
        }
    }
}

#[cfg(test)]
mod tests;
