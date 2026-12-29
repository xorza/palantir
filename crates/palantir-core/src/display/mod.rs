//! The surface a frame paints onto: physical size, the two logical-to-physical
//! factors, and the refresh rate the wake scheduler paces against.
//!
//! [`Display::system_scale`] is what the platform reported and
//! [`Display::user_scale`] what the application chose on top. Rasterizing
//! multiplies by [`Display::scale_factor`], their product; anything talking
//! back to the window manager (a saved window size, a size handed to winit)
//! uses `system_scale` alone, via [`Display::system_logical_size`]. Each factor
//! carries its range in its type, and the two ranges keep the product finite and at
//! least `1e-4`.

pub(crate) mod frame_pacing;
pub(crate) mod frame_stamp;
pub(crate) mod system_scale;
pub(crate) mod user_scale;

use std::num::NonZeroU32;

use glam::{UVec2, Vec2};

use crate::display::system_scale::SystemScale;
use crate::display::user_scale::UserScale;
use crate::primitives::geometry::rect::{EdgeRounding, Rect};
use crate::primitives::geometry::size::Size;
use crate::primitives::math::num;

/// Display state for the current output, read by the renderer at submit, by hosts computing the
/// logical surface rect, and by the repaint scheduler.
///
/// A host's window driver mints it each frame from the frame's target, scale and refresh rate, and
/// the host-wide user scale and pixel snapping. Changes to rasterized output are detected by
/// `raster_eq`; the refresh rate is pacing-only and never forces a repaint. Handed out read-only.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Display {
    pub(crate) facts: DisplayFacts,
}

/// What a host fills a [`Display`] with; each field is the read of its name there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayFacts {
    /// [`Display::physical_size`].
    pub physical: UVec2,
    pub system_scale: SystemScale,
    pub user_scale: UserScale,
    pub pixel_snap: bool,
    pub refresh_millihertz: Option<NonZeroU32>,
}

impl Default for DisplayFacts {
    fn default() -> Self {
        Self {
            physical: UVec2::ZERO,
            system_scale: SystemScale::ONE,
            user_scale: UserScale::ONE,
            pixel_snap: true,
            refresh_millihertz: None,
        }
    }
}

impl DisplayFacts {
    /// The display these describe.
    pub const fn display(self) -> Display {
        Display { facts: self }
    }
}

impl Display {
    /// Physical surface size in pixels, as in `wgpu::SurfaceConfiguration`.
    #[inline]
    pub const fn physical_size(&self) -> UVec2 {
        self.facts.physical
    }

    /// The device pixel ratio the platform reported (`2.0` on a 2× display). For the window
    /// manager's space; paint with [`Self::scale_factor`].
    #[inline]
    pub const fn system_scale(&self) -> SystemScale {
        self.facts.system_scale
    }

    /// The application's own scale, multiplied onto [`Self::system_scale`]. Set through
    /// [`WindowSettings::user_scale`](crate::WindowSettings::user_scale).
    #[inline]
    pub const fn user_scale(&self) -> UserScale {
        self.facts.user_scale
    }

    /// Whether the composer snaps painted geometry edges (quads, shadows, images, text bounds, clip
    /// scissors) to integer physical pixels, each scaled by its transform and before its translation, and a
    /// scroll lands its pan on them. Mesh, curve and polyline vertices and corner radii never snap.
    /// Damage scissors always snap, as `set_scissor_rect` takes `u32`.
    #[inline]
    pub const fn pixel_snap(&self) -> bool {
        self.facts.pixel_snap
    }

    /// Monitor refresh rate in millihertz, or `None` when unknown (headless, unmapped window, VRR).
    /// Read only by wake pacing; it never forces a relayout.
    #[inline]
    pub const fn refresh_millihertz(&self) -> Option<NonZeroU32> {
        self.facts.refresh_millihertz
    }

    /// `translation`, in logical px, landed where an edge lands: on whole physical px where
    /// [`Self::pixel_snap`] holds, else as it is. For a pan or a scroll offset kept exact and drawn
    /// landed, as Blink keeps a scroll offset on whole pixels.
    pub fn land_translation(&self, translation: Vec2) -> Vec2 {
        match edge_rounding(self) {
            EdgeRounding::WholePixels => {
                let scale = self.scale_factor();
                num::fast_round(translation * scale) / scale
            }
            EdgeRounding::Exact => translation,
        }
    }

    /// Logical to physical for everything the application draws: the system factor times the
    /// user's.
    #[inline]
    pub const fn scale_factor(&self) -> f32 {
        user_scale::applied_to(self.facts.user_scale, self.facts.system_scale)
    }

    /// Logical surface size the UI is laid out in: physical / [`Self::scale_factor`].
    pub fn logical_size(&self) -> Size {
        self.divided_by(self.scale_factor())
    }

    /// Surface size in the window manager's logical pixels: physical / [`Self::system_scale`]. What
    /// winit's `LogicalSize` and
    /// [`WindowConfig::with_inner_size`](crate::WindowConfig::with_inner_size) read; round-tripping
    /// through [`Self::logical_size`] would shrink the window by the user scale each launch.
    pub fn system_logical_size(&self) -> Size {
        self.divided_by(self.facts.system_scale.get())
    }

    fn divided_by(&self, scale: f32) -> Size {
        Size::new(
            self.facts.physical.x as f32 / scale,
            self.facts.physical.y as f32 / scale,
        )
    }

    /// Logical surface rect at the origin, used by layout and damage.
    pub fn logical_rect(&self) -> Rect {
        Rect {
            min: Vec2::ZERO,
            size: self.logical_size(),
        }
    }

    /// True when `other` rasterizes identically: same physical size, scales and pixel snapping.
    /// `logical_rect` equality is not enough, since a DPI-monitor move leaves it bit-identical
    /// while the swapchain resizes. `refresh_millihertz` is excluded. The scales are compared as
    /// themselves, as the product cannot tell a 2× monitor from a 1× one at 200%.
    pub(crate) fn raster_eq(&self, other: &Self) -> bool {
        self.facts.physical == other.facts.physical
            && self.facts.system_scale == other.facts.system_scale
            && self.facts.user_scale == other.facts.user_scale
            && self.facts.pixel_snap == other.facts.pixel_snap
    }
}

/// Where the composer lands painted geometry edges, per [`Display::pixel_snap`].
pub const fn edge_rounding(display: &Display) -> EdgeRounding {
    if display.pixel_snap() {
        EdgeRounding::WholePixels
    } else {
        EdgeRounding::Exact
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::display::system_scale::SystemScale;
    use crate::display::user_scale::UserScale;
    use crate::display::{Display, DisplayFacts};
    use glam::UVec2;

    impl Display {
        /// Build from physical size and system scale, with no user scale,
        /// snapping on and no refresh rate.
        ///
        /// # Panics
        ///
        /// Panics outside [`SystemScale`]'s range.
        #[track_caller]
        pub fn from_physical(physical: UVec2, system_scale: f32) -> Self {
            DisplayFacts {
                physical,
                system_scale: SystemScale::new(system_scale).unwrap_or_else(|| {
                    panic!(
                        "a system scale must be from {:e} to {:e}, not {system_scale}",
                        SystemScale::MIN,
                        SystemScale::MAX
                    )
                }),
                user_scale: UserScale::ONE,
                pixel_snap: true,
                refresh_millihertz: None,
            }
            .display()
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::display::{Display, DisplayFacts};

    impl DisplayFacts {
        pub const fn of(display: &Display) -> &Self {
            &display.facts
        }
    }
}

#[cfg(test)]
mod tests;
