//! A widget's two sizings, composed along either [`Axis`].

use palantir_core::{Axis, SizeSpec, Sizing};

pub(crate) const fn compose(axis: Axis, main: Sizing, cross: Sizing) -> SizeSpec {
    match axis {
        Axis::X => SizeSpec::new(main, cross),
        Axis::Y => SizeSpec::new(cross, main),
    }
}
