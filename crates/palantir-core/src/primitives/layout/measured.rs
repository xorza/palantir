//! [`Measured`]: what a child answers a measure with, and what a panel does.

use crate::primitives::geometry::size::Size;
use glam::BVec2;

/// A size, and the least of it that holds the content: what a child of a
/// [`Layout`](crate::widget::Layout) measured to, margin included, and what the layout answers for
/// its widget, less the padding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    /// The size it asks for.
    pub size: Size,
    /// What it can be squeezed to before its content overflows, never above `size`.
    pub floor: Size,
}

impl Measured {
    /// No size at all, the measure of a panel whose children add nothing.
    pub const ZERO: Self = Self {
        size: Size::ZERO,
        floor: Size::ZERO,
    };

    /// This measure as a parent places by it. **Width in, height out:** a child's width is decided
    /// before it measures, so arrange never takes a width back or text would paint shaped for a
    /// wider box. Only a height gives way after measure.
    pub(crate) const fn with_width_kept(self) -> Self {
        Self {
            size: self.size,
            floor: Size::new(self.size.w, self.floor.h),
        }
    }

    pub(crate) const fn rigid_on(self, rigid: BVec2) -> Self {
        Self {
            size: self.size,
            floor: self.size.select(rigid, self.floor),
        }
    }
}

impl From<Size> for Measured {
    /// `size`, with none of it to give way.
    fn from(size: Size) -> Self {
        Self { size, floor: size }
    }
}
