//! What a pass counts about itself for the tests and benches that read it: the cell behind
//! `LayoutCounters`, `DamageCounters` and `CascadeCounters`.
//!
//! [`Probe`] holds its value under `internals` alone. Its mutators are **unconditional** methods
//! with gated bodies, so a call site is a plain method call and a shipped build holds nothing.
//!
//! **A frame bumps a probe as it goes, never in a loop over items it tests**: a bench build holds
//! them too, and there a bump a test slows the loop it counts. A counter of that kind is a
//! `#[cfg(test)]` field, read by its own crate's tests (`OcclusionPruner`, `RectGrid`).
//!
//! **A probe accumulates for the life of its owner and readers subtract two readings**, which
//! survives a pass that may not run. A reading meaningless outside one pass (a `Vec` log) clears
//! at the top of it via **`begin_pass`**, as the layout and damage probes do. A log keeps its
//! allocation, so a warm frame allocates nothing in a test build either.
//!
//! Tallies read together are one plain struct in one cell, `Probe<RowTableCounts>`, copied out
//! whole as a reading.
//!
//! A store that can *refuse* work at its ceiling reports it under its own name
//! (`AtlasCounts::oversized`, `RowTableCounts::fallbacks`, `BlockArenaCounts::allocs`); a
//! workload test should assert these stay zero, since waiting won't clear them. They are gated out
//! of shipping builds.

#[cfg(not(feature = "internals"))]
use std::marker::PhantomData;

/// A value only tests and benches read, kept under `internals` alone.
#[derive(Debug, Default)]
pub struct Probe<T> {
    #[cfg(feature = "internals")]
    value: T,
    #[cfg(not(feature = "internals"))]
    _unused: PhantomData<T>,
}

impl<T> Probe<T> {
    #[inline]
    #[cfg_attr(
        not(feature = "internals"),
        expect(
            clippy::needless_pass_by_ref_mut,
            reason = "the build that keeps the value changes it"
        )
    )]
    pub fn edit(&mut self, f: impl FnOnce(&mut T)) {
        #[cfg(feature = "internals")]
        f(&mut self.value);
        #[cfg(not(feature = "internals"))]
        drop(f);
    }

    #[inline]
    pub fn reset(&mut self)
    where
        T: Default,
    {
        self.edit(|v| *v = T::default());
    }
}

/// A log, which [`Probe::reset`] would reallocate.
impl<T> Probe<Vec<T>> {
    #[inline]
    pub(crate) fn push(&mut self, item: T) {
        self.edit(move |log| log.push(item));
    }

    #[inline]
    pub(crate) fn clear(&mut self) {
        self.edit(Vec::clear);
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::common::counters::Probe;

    impl<T> Probe<T> {
        #[inline]
        pub const fn get(&self) -> &T {
            &self.value
        }
    }

    impl<T> Probe<Vec<T>> {
        pub fn as_slice(&self) -> &[T] {
            self.get()
        }
    }
}
