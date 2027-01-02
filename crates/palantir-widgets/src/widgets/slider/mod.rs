//! The horizontal value slider and what a frame of it reports.

pub(crate) mod slider_theme;

use crate::layouts::stack::Stack;
use std::ops::RangeInclusive;

use glam::Vec2;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::bound_num::{
    self, BoundNum, Fractional, MAX_DECIMALS, Numeric, StoreRule, TravelRule,
};
use crate::widgets::edit::Edit;
use crate::widgets::press_edit::{PointedValue, PressEdit};
use crate::widgets::slider::slider_theme::SliderTheme;
use crate::widgets::valid;
use palantir_core::widget::{AxisKeys, ConfigureDefaults, Leaf, On, Recorder, Widget};
use palantir_core::{
    Chrome, Configure, Corners, KeyPress, Response, Sense, Sizing, Spacing, VAlign,
};

/// Horizontal slider of a number the app keeps, over a range. Where a press or a drag points, and
/// where an arrow takes it, is what [`on_change`](palantir_core::Response::on_change) hands over;
/// the release and each key are a commit ([`Edit`]):
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::Slider;
/// enum Action { Gamma(f32) }
///
/// fn gamma(ui: &mut Ui<Action>, gamma: f32) {
///     Slider::new(gamma, 0.0..=4.0).show(ui).on_change(ui, Action::Gamma);
/// }
/// ```
///
/// The knob sits between two `Fill` leaves weighted `fraction`
/// and `1 − fraction`, so it tracks the resolved width without knowing it at record time; a
/// press reads the width on the screen. The parts are `id.with("fill")`, `id.with("knob")` and
/// `id.with("rest")`, the unfilled remainder, which wears the track's color; one that
/// [fills from inside its range](Self::fill_from) has `id.with("lead")` too, the track before the
/// fill. Visuals come from [`crate::SliderTheme`] (slot `slider`).
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Slider<'a, T> {
    widget: Widget,
    value: T,
    range: SliderRange,
    decimals: usize,
    fill_from: Option<f64>,
    style: Option<&'a SliderTheme>,
}

impl<T: Fractional> Slider<'_, T> {
    /// Digits after the decimal point the value keeps when committed. Default `2`. `n` is coerced to
    /// at most 15, the digits an `f64` holds.
    pub const fn decimals(mut self, n: usize) -> Self {
        self.decimals = if n < MAX_DECIMALS { n } else { MAX_DECIMALS };
        self
    }
}

impl<'a, T: Numeric> Slider<'a, T> {
    /// `range` is required (a slider maps a track position onto its bounds);
    /// [`DragValue::range`](crate::DragValue::range) is a builder step. By default it fills the
    /// width and is as high as its theme's knob.
    ///
    /// # Panics
    ///
    /// Panics unless both ends of `range` are finite.
    #[track_caller]
    pub fn new(value: T, range: RangeInclusive<f64>) -> Self {
        // An infinite end would make a click store `+inf`.
        let range = domain::f64::range(range);
        Self {
            widget: Widget::new()
                .sense(Sense::CLICK | Sense::DRAG)
                .focusable(true)
                .input_scope(AxisKeys::SLIDER.scope()),
            value,
            range: SliderRange {
                min: *range.start(),
                max: *range.end(),
                step: None,
            },
            decimals: 2,
            fill_from: None,
            style: None,
        }
    }

    /// Snap the value to multiples of `step` from the range's `min`, or from zero while `min` is
    /// too large for an `f64` to hold a step from it. An arrow with no grid value ahead of it
    /// moves nothing. Continuous by default.
    ///
    /// # Panics
    ///
    /// Panics unless `step` is finite and greater than zero.
    #[track_caller]
    pub const fn step(mut self, step: f64) -> Self {
        self.range.step = Some(domain::f64::positive(step));
        self
    }

    /// Fill the track from `value` to the knob, on either side of it, in place of from the range's
    /// `min`: for a setting that rests inside its range, as an exposure at 0 of `-3.0..=3.0`. A
    /// `value` outside the range fills from its nearer end, and a NaN from `min`.
    pub const fn fill_from(mut self, value: f64) -> Self {
        self.fill_from = Some(value);
        self
    }

    /// Per-instance override of [`WidgetsTheme::slider`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a SliderTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Record the slider.
    pub fn show(mut self, ui: &mut Recorder) -> Response<Edit<T>> {
        // The track spans the whole box, so a press on it lands under the pointer.
        self.widget.configure().padding(Spacing::ZERO);
        let response = self.widget.response(ui);
        let ui_theme = ui.theme_part::<WidgetsTheme>();
        let theme = self.style.unwrap_or(&ui_theme.slider);
        let knob = domain::length_at_least(theme.knob_diameter, 1.0);
        let mut moves = SliderValue {
            value: self.value,
            range: self.range,
            decimals: self.decimals,
            knob,
        };
        let id = response.id;
        if !response.disabled {
            PressEdit::show_held(ui, id, &mut moves);
        }
        let fraction = self.range.fraction_of(moves.value.bind().read().widen());
        let parts = match self.fill_from {
            None => Parts::from_start(fraction),
            Some(value) => {
                // A resize records once more, so no frame shows the parts of another width.
                let width = ui.tracked_size(id).map_or(0.0, |size| size.w);
                Parts::from_inside(width, knob, fraction, self.range.fraction_of(value))
            }
        };
        record(self.widget, ui, theme, &response, parts);
        let moves = PressEdit { id, value: moves };
        response
            .making()
            .handle(ui, On::Input(id), moves, PressEdit::update)
    }
}

/// The widths of a slider's parts, from the left, as shares of what the knob leaves.
#[derive(Clone, Copy, Debug)]
struct Parts {
    /// The track before the fill; `None` where the fill begins the slider.
    lead: Option<Sizing>,
    fill: Sizing,
    /// The fill stands after the knob.
    fill_trails: bool,
    rest: Sizing,
}

impl Parts {
    const fn from_start(fraction: f32) -> Self {
        let [fill, rest] = Sizing::split(fraction);
        Self {
            lead: None,
            fill,
            fill_trails: false,
            rest,
        }
    }

    /// The parts of a slider `width` px wide whose fill ends under the middle of a knob at `from`, or
    /// at the end of the track where `from` is one.
    fn from_inside(width: f32, knob: f32, fraction: f32, from: f32) -> Self {
        let travel = (width - knob).max(0.0);
        let (left, right) = (fraction * travel, (1.0 - fraction) * travel);
        let origin = if from <= 0.0 {
            0.0
        } else if from >= 1.0 {
            travel + knob
        } else {
            from * travel + 0.5 * knob
        };
        let after = (origin - left - knob).max(0.0);
        let lead = origin.min(left);
        Self {
            lead: Some(Sizing::fill(lead)),
            fill: Sizing::fill(if after > 0.0 { after } else { left - lead }),
            fill_trails: after > 0.0,
            rest: Sizing::fill((right - after).max(0.0)),
        }
    }
}

/// Record the slider's `parts` around its knob, whatever its number is.
fn record(
    mut widget: Widget,
    ui: &mut Recorder,
    theme: &SliderTheme,
    response: &Response,
    parts: Parts,
) {
    let id = response.id;
    let knob = domain::length_at_least(theme.knob_diameter, 1.0);
    let track_h = domain::length_at_least(theme.track_thickness, 0.0);
    let colors = if response.disabled {
        &theme.disabled
    } else {
        &theme.enabled
    };
    let round = track_h * 0.5;
    let bar = |ui: &mut Recorder, name: &'static str, width: Sizing, color, corners: Corners| {
        Widget::new()
            .id(id.with(name))
            .size((width, Sizing::fixed(track_h)))
            .record(ui, Some(&Chrome::rounded(color, corners)), Leaf, |_| {});
    };
    // Two parts that meet away from the knob meet square, so the track reads as one.
    let ends_square = Corners::new(round, 0.0, 0.0, round);
    let starts_square = Corners::new(0.0, round, round, 0.0);
    let all = Corners::all(round);
    let has_fill = is_wide(parts.fill);
    let after_lead = has_fill && !parts.fill_trails && parts.lead.is_some_and(is_wide);
    let before_rest = has_fill && parts.fill_trails && is_wide(parts.rest);

    widget.configure().default_size((Sizing::FILL, knob));

    widget.record(ui, None, Stack::row().child_align(VAlign::Center), |ui| {
        if let Some(lead) = parts.lead {
            let corners = if after_lead { ends_square } else { all };
            bar(ui, "lead", lead, colors.track, corners);
        }
        if !parts.fill_trails {
            let corners = if after_lead { starts_square } else { all };
            bar(ui, "fill", parts.fill, colors.fill, corners);
        }
        let chrome = Chrome::rounded(colors.knob, knob * 0.5);
        Widget::new()
            .id(id.with("knob"))
            .size((Sizing::fixed(knob), Sizing::fixed(knob)))
            .record(ui, Some(&chrome), Leaf, |_| {});
        if parts.fill_trails {
            let corners = if before_rest { ends_square } else { all };
            bar(ui, "fill", parts.fill, colors.fill, corners);
        }
        let corners = if before_rest { starts_square } else { all };
        bar(ui, "rest", parts.rest, colors.track, corners);
    });
}

const fn is_wide(width: Sizing) -> bool {
    width.fill_weight().is_some()
}

/// The slider's number, with what a place on the track and a key make of it.
#[derive(Debug)]
struct SliderValue<T> {
    value: T,
    range: SliderRange,
    decimals: usize,
    knob: f32,
}

impl<T: Numeric> PointedValue for SliderValue<T> {
    type Value = T;

    fn value(&self) -> T {
        self.value
    }

    fn set(&mut self, value: T) {
        self.value = value;
    }

    fn same(mut a: T, mut b: T) -> bool {
        a.bind().stored() == b.bind().stored()
    }

    fn band(&self) -> f32 {
        self.knob
    }

    fn point(&mut self, at: Vec2) {
        let rule = self.range.rule(self.decimals);
        self.value
            .bind()
            .commit_value(self.range.value_at(at.x), rule);
    }

    fn travel(&mut self, press: KeyPress) {
        self.range
            .travel(&mut self.value.bind(), press, self.decimals);
    }
}

impl<T> Configure for Slider<'_, T> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

/// The values a slider's track spans, `min` at the left even when it is above `max`,
/// and the step of the grid its values snap to.
#[derive(Clone, Copy, Debug)]
struct SliderRange {
    min: f64,
    max: f64,
    step: Option<f64>,
}

impl SliderRange {
    const fn rule(self, decimals: usize) -> StoreRule {
        StoreRule::new(self.min, self.max, decimals).step(self.step)
    }

    fn travel(self, value: &mut BoundNum<'_>, press: KeyPress, decimals: usize) {
        let Some(travel) = AxisKeys::SLIDER.travel(press) else {
            return;
        };
        // With no step a hundredth of the range in whole units of the last digit, at least one, so
        // an integer slider over a range under 100 still moves. Blink's page too is a tenth, and at
        // least a step, or one over a coarse grid would round back to where it began.
        let span = self.max - self.min;
        let step = value.arrow_step(self.step, span.abs() / 100.0, decimals);
        let page = match self.step {
            Some(step) => (span.abs() / 10.0).max(step),
            None => value.whole_units(span.abs() / 10.0, decimals),
        };
        // Signed to the range's direction, so a reversed one steps the same way along the track.
        let keys = TravelRule {
            step: step.copysign(span),
            page: page.copysign(span),
            min: self.min,
            max: self.max,
        };
        value.commit_travel(travel, keys, self.rule(decimals));
    }

    /// Fraction (0..1) of the way from `min` to `max` that `value` sits; the exact inverse of
    /// [`Self::value_at`].
    fn fraction_of(self, value: f64) -> f32 {
        bound_num::share_of(value, self.min, self.max)
    }

    /// Inverse of [`Self::fraction_of`], in `f64` to keep the bound value's precision.
    fn value_at(self, fraction: f32) -> f64 {
        self.min + f64::from(fraction.clamp(0.0, 1.0)) * (self.max - self.min)
    }
}

#[cfg(test)]
mod tests;
