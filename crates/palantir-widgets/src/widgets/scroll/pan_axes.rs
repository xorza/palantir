//! [`PanAxes`]: which axes a scroll pans.

use bytemuck::{Pod, Zeroable};

use palantir_core::Axis;

/// Which axes a scroll pans, in the bytes the bars are placed by.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub(crate) struct PanAxes(u32);

impl PanAxes {
    pub(crate) const HORIZONTAL: Self = Self(0b01);
    pub(crate) const VERTICAL: Self = Self(0b10);
    pub(crate) const BOTH: Self = Self(0b11);

    pub(crate) const fn pans(self, axis: Axis) -> bool {
        let bit = match axis {
            Axis::X => Self::HORIZONTAL.0,
            Axis::Y => Self::VERTICAL.0,
        };
        self.0 & bit != 0
    }
}
