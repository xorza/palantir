//! [`Lerp`]: a value that blends between two of its kind.

use glam::Vec2;
use std::array;

/// A value that blends from `a` to `b`: what a theme's transition and a tween need. A spring needs
/// the arithmetic [`Animatable`](crate::widget::Animatable) adds on top.
///
/// `#[derive(Lerp)]` blends a struct field by field; a type with no blend of its own switches
/// halfway, as `#[animate(snap)]` makes a field do.
pub trait Lerp: Sized {
    /// Interpolate from `a` to `b` at phase `t`, normally `0.0..=1.0`, returning `a` at 0 and
    /// `b` at 1 exactly, so a tween ends on its target. A curve may overshoot, so
    /// implementations must not clamp to the ends; a value with a floor, as a width at zero,
    /// coerces the blend to it, as CSS clamps an interpolated value into its property's range
    /// (CSS Values 4, "Range Checking").
    ///
    /// The ends are borrowed, so a blend of heavy values clones neither.
    fn lerp(a: &Self, b: &Self, t: f32) -> Self;

    /// [`Self::lerp`] written into `out`, bit for bit: a derived `Lerp` blends field by field in
    /// place, so a large value, as a whole theme, moves none of its parts through a return.
    #[inline]
    fn lerp_into(a: &Self, b: &Self, t: f32, out: &mut Self) {
        *out = Self::lerp(a, b, t);
    }
}

/// `a + (b − a)·t`, which can miss `b` at `t = 1` by a rounding, so both ends and an equal pair
/// return an end. An infinite end, the "no bound" of an extent, has no blend: it switches at
/// `t = 0.5`, as a type with none does.
impl Lerp for f32 {
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        let (a, b) = (*a, *b);
        let gap = b - a;
        if t == 0.0 {
            a
        } else if t == 1.0 || a == b {
            b
        } else if gap.is_infinite() {
            if t < 0.5 { a } else { b }
        } else {
            a + gap * t
        }
    }
}

impl Lerp for Vec2 {
    /// Per axis, as `f32` blends.
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        Self::new(f32::lerp(&a.x, &b.x, t), f32::lerp(&a.y, &b.y, t))
    }
}

/// Element by element.
impl<T: Lerp, const N: usize> Lerp for [T; N] {
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        array::from_fn(|i| T::lerp(&a[i], &b[i], t))
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::math::lerp::Lerp;
    use glam::Vec2;

    /// `0.32 + (1.32 − 0.32)·1` rounds to `1.3199999`, one ulp short of `1.32`, so the end needs
    /// its own case; an infinite end would make `∞ − ∞ = NaN`, so it switches halfway. Between the
    /// ends the blend is linear.
    #[test]
    fn scalars_end_exactly_and_an_infinite_end_switches() {
        assert_ne!(0.32_f32 + (1.32_f32 - 0.32) * 1.0, 1.32);
        assert_eq!(f32::lerp(&0.32, &1.32, 1.0), 1.32);
        assert_eq!(f32::lerp(&0.32, &1.32, 0.0), 0.32);
        assert_eq!(
            f32::lerp(&f32::INFINITY, &f32::INFINITY, 0.3),
            f32::INFINITY
        );
        for (a, b) in [(f32::INFINITY, 200.0), (200.0, f32::INFINITY)] {
            assert_eq!([0.49, 0.5].map(|t| f32::lerp(&a, &b, t)), [a, b]);
        }
        // 2 + (10 − 2)·¼ = 4.
        assert_eq!(f32::lerp(&2.0, &10.0, 0.25), 4.0);
        // Through the trait: `Vec2::lerp(a, b, t)` by value is glam's own, which is not exact
        // at the end.
        assert_eq!(
            <Vec2 as Lerp>::lerp(&Vec2::new(0.32, 2.0), &Vec2::new(1.32, 10.0), 1.0),
            Vec2::new(1.32, 10.0)
        );
        assert_eq!(
            <Vec2 as Lerp>::lerp(&Vec2::new(0.0, 2.0), &Vec2::new(4.0, 10.0), 0.25),
            Vec2::new(1.0, 4.0)
        );
    }
}
