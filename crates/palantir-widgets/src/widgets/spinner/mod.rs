//! The indeterminate activity spinner, rotating on the paint clock.

pub(crate) mod spinner_theme;

use glam::Vec2;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::spinner::spinner_theme::SpinnerTheme;
use crate::widgets::valid;
use palantir_core::widget::domain::is_invisible;
use palantir_core::widget::{ConfigureDefaults, Leaf, Recorder, Widget};
use palantir_core::{
    ColorRamp, Configure, LineCap, MotionRole, PaintAnimation, Rect, Response, RgbaF32, Shape,
    Size, Sizing, Stroke,
};

/// Indeterminate activity spinner: a rounded arc rotating with the frame clock, its tail fading
/// out. The recorded [`Shape::arc`] is identical every frame (phase 0), so measure and cascade skip
/// the subtree and the composer shifts the angles; the spin's wake keeps the host repainting only
/// while recorded.
///
/// Sized as any leaf: a [fixed](palantir_core::Sizing::fixed) [`size`](Configure::size) on both
/// axes draws the arc across its shorter side, centered; otherwise the arc takes the theme's
/// diameter, and so does the node unless the caller sizes it.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Spinner<'a> {
    widget: Widget,
    color: Option<RgbaF32>,
    width: Option<f32>,
    style: Option<&'a SpinnerTheme>,
}

impl<'a> Spinner<'a> {
    #[track_caller]
    /// A spinner, by default of its theme's diameter; one side set alone sizes the other.
    pub fn new() -> Self {
        Self {
            widget: Widget::new(),
            color: None,
            width: None,
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::spinner`]; [`Self::color`],
    /// [`Self::stroke_width`] and a fixed size still win.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a SpinnerTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Arc color (the comet's head), defaulting to the theme's.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](palantir_core::widget::domain::is_color).
    #[track_caller]
    pub const fn color(mut self, color: RgbaF32) -> Self {
        self.color = Some(domain::color(color));
        self
    }

    /// Stroke width in logical px, defaulting to a diameter-derived width.
    ///
    /// # Panics
    ///
    /// Panics unless `px` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn stroke_width(mut self, px: f32) -> Self {
        self.width = Some(domain::length(px));
        self
    }

    /// Records the spinner.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        let theme = ui.theme_part::<WidgetsTheme>();
        let theme = self.style.unwrap_or(&theme.spinner);
        let authored = self.widget.authored();
        let w = authored.width().and_then(Sizing::fixed_value);
        let h = authored.height().and_then(Sizing::fixed_value);
        // One side set alone sizes the other, so the circle is as large as the room it is given.
        let side = match (w, h) {
            (Some(w), Some(h)) => w.min(h),
            (one, other) => one.or(other).unwrap_or(theme.diameter),
        };
        let diameter = domain::length_at_least(side, 1.0);
        let extent = Vec2::new(w.unwrap_or(diameter), h.unwrap_or(diameter));
        // The arc draws in a closure, where a panic loses the caller's line.
        let width = domain::length(
            self.width
                .unwrap_or_else(|| (diameter * theme.width_ratio).max(theme.min_stroke_width)),
        );
        let stroke = Stroke::new(domain::color(self.color.unwrap_or(theme.color)), width)
            .with_ramp(comet())
            .with_cap(LineCap::Round);
        let sweep = theme.sweep;
        let period = theme.period;
        self.widget
            .default_size(diameter)
            .show(ui, None, Leaf, |ui| {
                let SpinnerCircle { center, radius } = SpinnerCircle::new(extent, diameter, width);
                // An arc of no sweep or no radius paints only its cap dot, in the transparent tail:
                // nothing to see, yet it would turn forever, so it is not drawn.
                if is_invisible(radius) || is_invisible(sweep.abs()) {
                    return;
                }
                let circle = Rect::from_center_size(center, Size::from(2.0 * radius));
                ui.add_shape(Shape::arc(0.0, sweep).at(circle), stroke)
                    .animate(
                        PaintAnimation::turn(0.0, 1.0)
                            .with_period(period)
                            .with_motion(MotionRole::Essential),
                    );
            })
    }
}

impl Configure for Spinner<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[derive(Debug, PartialEq)]
struct SpinnerCircle {
    center: Vec2,
    radius: f32,
}

impl SpinnerCircle {
    /// A circle of `diameter` centered in `extent`, its trace inset by half the stroke width so
    /// round caps stay inside.
    fn new(extent: Vec2, diameter: f32, width: f32) -> Self {
        Self {
            center: extent * 0.5,
            radius: (diameter - width).max(0.0) * 0.5,
        }
    }
}

/// Comet-trail ramp, transparent at the tail and opaque at the head. White, so
/// it multiplies the stroke color; shared across themes.
fn comet() -> ColorRamp {
    ColorRamp::from([RgbaF32::WHITE.with_alpha(0.0), RgbaF32::WHITE])
}

#[cfg(test)]
mod tests;
