//! Axis enum and axis-symmetric helpers for the panels, intrinsics and cache keys.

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
    pub(crate) const fn main(self, s: Size) -> f32 {
        match self {
            Self::X => s.w,
            Self::Y => s.h,
        }
    }
    pub(crate) const fn cross(self, s: Size) -> f32 {
        match self {
            Self::X => s.h,
            Self::Y => s.w,
        }
    }
    pub(crate) const fn main_v(self, v: Vec2) -> f32 {
        match self {
            Self::X => v.x,
            Self::Y => v.y,
        }
    }
    pub(crate) const fn cross_v(self, v: Vec2) -> f32 {
        match self {
            Self::X => v.y,
            Self::Y => v.x,
        }
    }
    pub(crate) const fn main_sizing(self, s: SizeSpec) -> Sizing {
        match self {
            Self::X => s.w(),
            Self::Y => s.h(),
        }
    }
    /// Total spacing along this axis (left+right for X, top+bottom for Y).
    pub(crate) fn spacing(self, s: Spacing) -> f32 {
        self.main(s.sums())
    }
    /// Build a `Size` from main- and cross-axis lengths.
    pub(crate) const fn compose_size(self, main: f32, cross: f32) -> Size {
        match self {
            Self::X => Size::new(main, cross),
            Self::Y => Size::new(cross, main),
        }
    }
    /// Build a `Vec2` from main- and cross-axis positions.
    pub(crate) const fn compose_point(self, main: f32, cross: f32) -> Vec2 {
        match self {
            Self::X => Vec2::new(main, cross),
            Self::Y => Vec2::new(cross, main),
        }
    }
}
