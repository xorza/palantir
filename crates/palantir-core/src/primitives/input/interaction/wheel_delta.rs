//! [`WheelDelta`]: one wheel or touchpad turn, or a frame's sum of them, in each of its units.

use std::ops::{Add, AddAssign};

use glam::Vec2;

use crate::primitives::geometry::size::Size;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::math::domain;

/// A wheel or touchpad turn in each unit it scrolls by, each lane negated at ingest so `+y`
/// advances a scroll offset. A notched turn keeps its notches beside what the system's setting
/// makes of them, its lines or its pages, as a step per notch, a wheel zoom, reads the notches
/// alone: a setting that multiplies a scroll must not multiply a zoom
/// ([GTK #1408](https://gitlab.gnome.org/GNOME/gtk/issues/1408)). Turns add lane by lane, so one
/// value holds a turn, the queue's merge of two and a frame's sum alike. [`Self::pan`] folds the
/// pixels, lines and pages into a travel, and [`Self::wheel_zoom`] the notches and pixels into a zoom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelDelta {
    /// Pixel-precise travel in logical pixels, as touchpads and precision wheels report it.
    pub pixels: Vec2,
    /// Notched travel in lines under the system's scroll setting.
    pub lines: Vec2,
    /// How far a notched wheel turned, whatever the system's setting makes of it.
    pub notches: Vec2,
    /// Notched travel in pages, where the system's setting is a page per notch.
    pub pages: Vec2,
}

impl WheelDelta {
    /// No travel.
    pub const ZERO: Self = Self {
        pixels: Vec2::ZERO,
        lines: Vec2::ZERO,
        notches: Vec2::ZERO,
        pages: Vec2::ZERO,
    };

    /// Pixel-precise travel alone.
    pub const fn pixels(pixels: Vec2) -> Self {
        Self {
            pixels,
            ..Self::ZERO
        }
    }

    /// A turn of `notches` at one line a notch, where no system's setting applies.
    pub const fn notches(notches: Vec2) -> Self {
        Self {
            lines: notches,
            notches,
            ..Self::ZERO
        }
    }

    /// The travel in logical pixels: the pixels, the lines at `line_height` each and the pages of
    /// `viewport`. Each widget picks its own line height (`Scroll` the theme's, `TextEdit` its
    /// font's).
    ///
    /// # Panics
    ///
    /// Panics unless `line_height` and each side of `viewport` are a
    /// [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    pub const fn pan(self, line_height: f32, viewport: Size) -> Vec2 {
        domain::length(line_height);
        domain::length(viewport.w);
        domain::length(viewport.h);
        let Self {
            pixels,
            lines,
            pages,
            notches: _,
        } = self;
        Vec2::new(
            pixels.x + lines.x * line_height + pages.x * page_step(viewport.w),
            pixels.y + lines.y * line_height + pages.y * page_step(viewport.h),
        )
    }

    /// The vertical travel as a zoom, `step` a notch and up zooming in; a touchpad's pixels count as
    /// a notch per `line_height`, and as none where that is 0.
    ///
    /// # Panics
    ///
    /// Panics unless `step` is a valid factor, as [`ZoomFactor::new`] says, and `line_height` a
    /// [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    pub fn wheel_zoom(self, step: f32, line_height: f32) -> ZoomFactor {
        let line = domain::length(line_height);
        ZoomFactor::from_wheel(
            step,
            self.notches.y + self.pixels.y * domain::share_of(1.0, line),
        )
    }
}

/// One page's travel along a viewport `view` long: all of it but a little, so a line of context
/// stays, and at least a pixel.
const fn page_step(view: f32) -> f32 {
    (view * 0.875).max(view - 40.0).max(1.0)
}

pub fn is_finite(delta: WheelDelta) -> bool {
    delta.pixels.is_finite()
        && delta.lines.is_finite()
        && delta.notches.is_finite()
        && delta.pages.is_finite()
}

impl Add for WheelDelta {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            pixels: self.pixels + other.pixels,
            lines: self.lines + other.lines,
            notches: self.notches + other.notches,
            pages: self.pages + other.pages,
        }
    }
}

impl AddAssign for WheelDelta {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

#[cfg(test)]
mod tests {
    use crate::internals::panic_probe;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::input::interaction::wheel_delta::{self, WheelDelta};
    use crate::primitives::math::domain;
    use glam::Vec2;

    /// A notched turn scrolls a line a notch; two turns add lane by lane.
    #[test]
    fn turns_add_lane_by_lane() {
        let turn = WheelDelta::notches(Vec2::new(0.0, 2.0));
        assert_eq!(
            turn,
            WheelDelta {
                lines: Vec2::new(0.0, 2.0),
                notches: Vec2::new(0.0, 2.0),
                ..WheelDelta::ZERO
            }
        );
        let mut sum = turn + WheelDelta::pixels(Vec2::new(3.0, -1.0));
        sum += WheelDelta {
            pages: Vec2::new(0.0, 1.0),
            ..WheelDelta::ZERO
        };
        assert_eq!(
            sum,
            WheelDelta {
                pixels: Vec2::new(3.0, -1.0),
                lines: Vec2::new(0.0, 2.0),
                notches: Vec2::new(0.0, 2.0),
                pages: Vec2::new(0.0, 1.0),
            }
        );
        assert!(wheel_delta::is_finite(sum));
        assert!(!wheel_delta::is_finite(WheelDelta::pixels(Vec2::new(
            f32::NAN,
            0.0
        ))));
    }

    /// A page keeps 40 px or an eighth of the view, whichever keeps less, and never reaches 0.
    #[test]
    fn a_page_is_most_of_the_view() {
        // 0.875 × 800 = 700 against 800 − 40 = 760.
        assert_eq!(wheel_delta::page_step(800.0), 760.0);
        // 0.875 × 100 = 87.5 against 100 − 40 = 60.
        assert_eq!(wheel_delta::page_step(100.0), 87.5);
        assert_eq!(wheel_delta::page_step(0.0), 1.0);
    }

    /// A notch and one line's pixels zoom alike, and the two add: 1.25 a notch, up in, so a notch
    /// down is 1 / 1.25 = 0.8 and two notches' travel up 1.5625. The other lanes, the x axis and a
    /// line of no height add nothing.
    #[test]
    fn a_wheel_zoom_folds_notches_and_pixels() {
        let zoom = |notches: f32, pixels: f32, line_height: f32| {
            let delta = WheelDelta {
                pixels: Vec2::new(700.0, pixels),
                lines: Vec2::splat(9.0),
                notches: Vec2::new(-50.0, notches),
                pages: Vec2::splat(3.0),
            };
            delta.wheel_zoom(1.25, line_height).get()
        };
        assert_eq!(zoom(1.0, 0.0, 16.0), 0.8);
        assert_eq!(zoom(0.0, 16.0, 16.0), 0.8);
        assert_eq!(zoom(-1.0, -16.0, 16.0), 1.5625);
        assert_eq!(zoom(-1.0, 16.0, 16.0), 1.0);
        assert_eq!(zoom(1.0, 16.0, 0.0), 0.8);
        for line_height in [f32::NAN, f32::INFINITY, -1.0] {
            panic_probe::assert_panics_with(domain::LENGTH_RULE, || zoom(1.0, 16.0, line_height));
        }
    }

    /// Each lane adds its own step, and `notches` moves nothing.
    #[test]
    fn a_pan_folds_pixels_lines_and_pages() {
        let delta = WheelDelta {
            pixels: Vec2::new(1.0, 2.0),
            lines: Vec2::new(3.0, 4.0),
            notches: Vec2::new(100.0, 100.0),
            pages: Vec2::new(0.0, 2.0),
        };
        // x: 1 + 3 × 20 + 0 = 61. y: 2 + 4 × 20 + 2 × 760 = 1602.
        assert_eq!(
            delta.pan(20.0, Size::new(100.0, 800.0)),
            Vec2::new(61.0, 1602.0)
        );
        for (line_height, viewport) in [
            (f32::NAN, Size::new(100.0, 800.0)),
            (20.0, Size::INF),
            (20.0, Size::new(f32::INFINITY, 800.0)),
            (20.0, Size::new(100.0, f32::INFINITY)),
        ] {
            panic_probe::assert_panics_with(domain::LENGTH_RULE, || {
                delta.pan(line_height, viewport)
            });
        }
    }
}
