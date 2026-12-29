//! What a widget laid out along either [`Axis`] reads and builds by it.

use glam::Vec2;
use palantir_core::{Axis, Size, Spacing};

pub(crate) const fn main(axis: Axis, size: Size) -> f32 {
    match axis {
        Axis::X => size.w,
        Axis::Y => size.h,
    }
}

pub(crate) const fn other(axis: Axis) -> Axis {
    match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    }
}

pub(crate) const fn cross(axis: Axis, size: Size) -> f32 {
    match axis {
        Axis::X => size.h,
        Axis::Y => size.w,
    }
}

pub(crate) const fn main_v(axis: Axis, v: Vec2) -> f32 {
    match axis {
        Axis::X => v.x,
        Axis::Y => v.y,
    }
}

pub(crate) const fn compose_point(axis: Axis, main: f32, cross: f32) -> Vec2 {
    match axis {
        Axis::X => Vec2::new(main, cross),
        Axis::Y => Vec2::new(cross, main),
    }
}

/// `main` on the two sides across `axis`, `cross` on the two along it.
pub(crate) fn compose_spacing(axis: Axis, main: f32, cross: f32) -> Spacing {
    match axis {
        Axis::X => Spacing::new(main, cross, main, cross),
        Axis::Y => Spacing::new(cross, main, cross, main),
    }
}

/// A main/cross pair as grid APIs take it, `[rows, cols]`: `Axis::X` distributes along columns, so
/// its main list is the column list.
pub(crate) const fn rows_cols<T: Copy>(axis: Axis, main: T, cross: T) -> [T; 2] {
    match axis {
        Axis::X => [cross, main],
        Axis::Y => [main, cross],
    }
}
