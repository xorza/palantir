//! One row or column of a grid.

use crate::common::hash::word::Word;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::math::domain;
use crate::primitives::math::float_hash::{self, FloatHash};
use std::hash::{self, Hash as _};

/// One row or column definition for a `Grid`: a `Sizing` with `[min, max]` clamps.
///
/// A [`Self::fixed`] track's `min` starts at its size, so it stays exact. Lowered with
/// [`Self::with_min`], `min` is how far it gives way when its line is short of room for the other
/// tracks' floors, as a [`Self::HUG`] track gives way toward its content floor. As CSS's
/// `flex: 0 1 <width>` beside a `min-width`
/// (<https://developer.mozilla.org/en-US/docs/Web/CSS/flex-shrink>).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::NoUninit)]
#[must_use]
pub struct Track {
    sizing: Sizing,
    min: f32,
    /// As set, so a `min` set later may lie past it; every read goes through [`Self::max`].
    max: f32,
}

impl Track {
    /// The Hug floor: min-content raised to `min` and capped at `max`, shared by measure, arrange
    /// and intrinsic.
    #[inline]
    pub(crate) const fn content_floor(&self, min_content: f32) -> f32 {
        min_content.max(self.min).min(self.max())
    }

    /// Unclamped, or for a fixed size pinned at it from below.
    pub const fn new(sizing: Sizing) -> Self {
        let min = match sizing.fixed_value() {
            Some(value) => value,
            None => 0.0,
        };
        Self {
            sizing,
            min,
            max: f32::INFINITY,
        }
    }

    /// [`Sizing::HUG`] as a track; the constructors mirror [`Sizing`]'s.
    pub const HUG: Self = Self::new(Sizing::HUG);

    /// An equal share of the leftover; [`Self::fill`] weights it.
    pub const FILL: Self = Self::new(Sizing::FILL);

    /// [`Sizing::fixed`] as a track.
    ///
    /// # Panics
    ///
    /// Unless `v` is a [length](crate::widget::domain::is_length).
    #[track_caller]
    pub const fn fixed(v: f32) -> Self {
        Self::new(Sizing::fixed(v))
    }

    /// [`Sizing::fill`] as a track.
    ///
    /// # Panics
    ///
    /// Unless `weight` is a [factor](crate::widget::domain::is_factor).
    #[track_caller]
    pub const fn fill(weight: f32) -> Self {
        Self::new(Sizing::fill(weight))
    }

    /// Set the lower size clamp (a *length*), which wins over a maximum below it.
    ///
    /// # Panics
    ///
    /// Panics unless `min` is a [length](crate::widget::domain::is_length).
    #[track_caller]
    pub const fn with_min(mut self, min: f32) -> Self {
        self.min = domain::length(min);
        self
    }

    /// Set the upper size clamp (an *extent*; `+inf` is unbounded). A minimum past it wins,
    /// whichever is set first.
    ///
    /// # Panics
    ///
    /// Panics unless `max` is an [extent](crate::widget::domain::is_extent).
    #[track_caller]
    pub const fn with_max(mut self, max: f32) -> Self {
        self.max = domain::extent(max);
        self
    }

    /// How the track sizes before its clamps.
    pub const fn sizing(self) -> Sizing {
        self.sizing
    }

    /// The lower size clamp, a *length*: unless set, `0`, or a fixed track's size.
    pub const fn min(self) -> f32 {
        self.min
    }

    /// The upper size clamp, an *extent* no smaller than [`Self::min`]; `+inf` unless set.
    pub const fn max(self) -> f32 {
        self.max.max(self.min)
    }

    /// A fixed track's size within its clamps, `None` for another sizing.
    #[inline]
    pub(crate) fn fixed_size(self) -> Option<f32> {
        self.sizing
            .fixed_value()
            .map(|value| value.clamp(self.min, self.max()))
    }

    /// The most the track holds before any cell: a fixed track's size, another's `min`. At its
    /// least it holds `min`, toward which a fixed one that [yields](Self::yields) gives way. A
    /// grid seeds both content ranges from them.
    #[inline]
    pub(crate) fn bare_max(self) -> f32 {
        self.fixed_size().unwrap_or(self.min)
    }

    /// Whether this is a fixed track whose `min` sits below its size.
    #[inline]
    pub(crate) fn yields(self) -> bool {
        self.fixed_size().is_some_and(|size| self.min < size)
    }

    /// The sizing exactly, as a weight is no length, then one `u64` for the two clamps under
    /// `bits`, as [`FloatHash`] writes [`glam::Vec2`].
    #[inline]
    fn hash_bits<H: hash::Hasher, F: Fn(f32) -> u32 + Copy>(&self, h: &mut H, bits: F) {
        self.sizing.hash(h);
        h.write_u64(Word::new().u32(bits(self.min)).u32(bits(self.max())).get());
    }
}

impl PartialEq for Track {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.sizing == other.sizing && self.min == other.min && self.max() == other.max()
    }
}

impl FloatHash for Track {
    #[inline]
    fn hash_eq<H: hash::Hasher>(&self, h: &mut H) {
        self.hash_bits(h, float_hash::eq_bits);
    }

    #[inline]
    fn hash_visual<H: hash::Hasher>(&self, h: &mut H) {
        self.hash_bits(h, float_hash::canon_bits);
    }
}

impl hash::Hash for Track {
    #[inline]
    fn hash<H: hash::Hasher>(&self, h: &mut H) {
        self.hash_eq(h);
    }
}

#[cfg(test)]
mod tests;
