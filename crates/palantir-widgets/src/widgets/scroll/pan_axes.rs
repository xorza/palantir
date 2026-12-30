//! [`PanAxes`]: which axes a scroll pans.

use bytemuck::NoUninit;

use palantir_core::Axis;

/// Which axes a scroll pans. As wide as a float, so the bars' layout that holds it has no padding.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, NoUninit)]
pub(crate) enum PanAxes {
    Horizontal,
    Vertical,
    Both,
}

impl PanAxes {
    pub(crate) const fn pans(self, axis: Axis) -> bool {
        match self {
            Self::Horizontal => matches!(axis, Axis::X),
            Self::Vertical => matches!(axis, Axis::Y),
            Self::Both => true,
        }
    }
}
