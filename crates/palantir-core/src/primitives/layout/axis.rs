//! [`Axis`]: what a layout that runs along either axis reads and builds by.

use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use glam::Vec2;

/// Which axis a layout distributes children along, or a query targets. `X` horizontal, `Y` vertical.
#[derive(
    Copy,
    Clone,
    PartialEq,
    Eq,
    Hash,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    bytemuck::NoUninit,
)]
#[repr(u8)]
pub enum Axis {
    /// Horizontal.
    X,
    /// Vertical.
    Y,
}

impl Axis {
    /// The length of `s` along this axis.
    pub const fn main(self, s: Size) -> f32 {
        match self {
            Self::X => s.w,
            Self::Y => s.h,
        }
    }

    /// The length of `s` across this axis.
    pub const fn cross(self, s: Size) -> f32 {
        match self {
            Self::X => s.h,
            Self::Y => s.w,
        }
    }

    /// How far `v` reaches along this axis.
    pub const fn main_v(self, v: Vec2) -> f32 {
        match self {
            Self::X => v.x,
            Self::Y => v.y,
        }
    }

    /// How far `v` reaches across this axis.
    pub const fn cross_v(self, v: Vec2) -> f32 {
        match self {
            Self::X => v.y,
            Self::Y => v.x,
        }
    }

    /// How a widget of `s` is sized along this axis.
    pub const fn main_sizing(self, s: SizeSpec) -> Sizing {
        match self {
            Self::X => s.w(),
            Self::Y => s.h(),
        }
    }

    /// The spacing on both sides along this axis.
    pub fn spacing(self, s: Spacing) -> f32 {
        self.main(s.sums())
    }

    /// The size of these lengths along and across this axis.
    pub const fn compose_size(self, main: f32, cross: f32) -> Size {
        match self {
            Self::X => Size::new(main, cross),
            Self::Y => Size::new(cross, main),
        }
    }

    /// The point this far along and across this axis.
    pub const fn compose_point(self, main: f32, cross: f32) -> Vec2 {
        match self {
            Self::X => Vec2::new(main, cross),
            Self::Y => Vec2::new(cross, main),
        }
    }
}
