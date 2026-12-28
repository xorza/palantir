//! Build-gated observability primitives behind the per-pass probes (`LayoutCounters`,
//! `DamageCounters`, `CascadeCounters`).
//!
//! One cell type owns the gate: it holds its value only when the gate is on, and its mutators are
//! **unconditional** methods with gated bodies, so call sites are plain method calls and the type
//! is zero-sized when off. Only read accessors carry a `#[cfg]`.
//!
//! - [`TestOnly`] (`cfg(test)`): for counters nothing benches and for anything that allocates,
//!   which the allocation suite (`examples/palantir-showcase/tests/alloc`) would otherwise measure instead
//!   of the frame. The default unless a benchmark reads the counter.
//! - [`BenchOnly`] (`cfg(feature = "internals")`): for counters a benchmark reads; they never
//!   allocate, so the allocation suite, which builds with `internals`, measures the frame alone.
//!
//! **A probe accumulates for the life of its owner and readers subtract two readings**, which
//! survives a pass that may not run. A reading meaningless outside one pass (a `Vec` log) clears
//! at the top of it via **`begin_pass`**, as the layout and damage probes do.
//!
//! Tallies read together are one plain struct in one cell, `BenchOnly<RowTableCounts>`, copied out
//! whole as a reading.
//!
//! A store that can *refuse* work at its ceiling reports it under its own name
//! (`AtlasCounts::oversized`, `RowTableCounts::fallbacks`, `BlockArenaCounts::allocs`); a
//! workload test should assert these stay zero, since waiting won't clear them. They are gated out
//! of shipping builds.

use std::cell::Cell;
#[cfg(not(all(feature = "suite-internals", feature = "internals")))]
use std::marker::PhantomData;

/// Retained only in `cfg(test)` builds; the default, and required for anything that allocates.
#[derive(Debug, Default)]
pub struct TestOnly<T> {
    #[cfg(feature = "suite-internals")]
    value: T,
    #[cfg(not(feature = "suite-internals"))]
    _unused: PhantomData<T>,
}

#[doc(hidden)]
impl<T> TestOnly<T> {
    #[inline]
    #[cfg_attr(
        not(feature = "suite-internals"),
        expect(
            clippy::needless_pass_by_ref_mut,
            reason = "the build that keeps the value changes it"
        )
    )]
    pub fn edit(&mut self, f: impl FnOnce(&mut T)) {
        #[cfg(feature = "suite-internals")]
        f(&mut self.value);
        #[cfg(not(feature = "suite-internals"))]
        drop(f);
    }

    #[inline]
    pub fn reset(&mut self)
    where
        T: Default,
    {
        self.edit(|v| *v = T::default());
    }

    #[cfg(feature = "suite-internals")]
    #[inline]
    pub const fn get(&self) -> &T {
        &self.value
    }
}

/// Retained in test and bench builds, for counters a benchmark asserts on.
#[derive(Debug, Default)]
pub struct BenchOnly<T> {
    #[cfg(feature = "internals")]
    value: T,
    #[cfg(not(feature = "internals"))]
    _unused: PhantomData<T>,
}

#[doc(hidden)]
impl<T> BenchOnly<T> {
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

    #[cfg(feature = "internals")]
    #[inline]
    pub const fn get(&self) -> &T {
        &self.value
    }
}

/// Log conveniences for [`TestOnly`] alone: a cell that allocates must not be live in a non-test
/// build.
impl<T> TestOnly<Vec<T>> {
    #[inline]
    pub(crate) fn push(&mut self, item: T) {
        self.edit(move |log| log.push(item));
    }

    #[inline]
    pub(crate) fn clear(&mut self) {
        self.edit(Vec::clear);
    }
}

#[doc(hidden)]
impl TestOnly<Cell<u32>> {
    #[inline]
    #[cfg_attr(
        not(feature = "suite-internals"),
        expect(
            clippy::missing_const_for_fn,
            reason = "the test build's body calls `Cell::set`, which is not const"
        )
    )]
    pub fn bump_shared(&self) {
        #[cfg(feature = "suite-internals")]
        self.value.set(self.value.get().saturating_add(1));
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::common::counters::TestOnly;
    use std::cell::Cell;

    impl<T> TestOnly<Vec<T>> {
        pub fn as_slice(&self) -> &[T] {
            self.get()
        }
    }

    impl TestOnly<Cell<u32>> {
        pub const fn count(&self) -> u32 {
            self.value.get()
        }
    }
}
