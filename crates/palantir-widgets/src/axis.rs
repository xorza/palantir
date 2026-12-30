//! What the widgets build along either [`Axis`] beside its own methods.

use palantir_core::{Axis, Rect, Spacing};

pub const fn other(axis: Axis) -> Axis {
    match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    }
}

/// Where a rect starts along one axis and how far it reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AxisExtent {
    pub(crate) start: f32,
    pub(crate) len: f32,
}

impl AxisExtent {
    pub(crate) const fn new(start: f32, len: f32) -> Self {
        Self { start, len }
    }
}

pub(crate) const fn compose_rect(axis: Axis, main: AxisExtent, cross: AxisExtent) -> Rect {
    match axis {
        Axis::X => Rect::new(main.start, cross.start, main.len, cross.len),
        Axis::Y => Rect::new(cross.start, main.start, cross.len, main.len),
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

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use palantir_core::{Axis, SizeSpec, Sizing};

    pub const fn compose_sizing(axis: Axis, main: Sizing, cross: Sizing) -> SizeSpec {
        match axis {
            Axis::X => SizeSpec::new(main, cross),
            Axis::Y => SizeSpec::new(cross, main),
        }
    }
}
