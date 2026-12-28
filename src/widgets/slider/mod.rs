//! The horizontal value slider and what a frame of it reports.

use std::ops::RangeInclusive;
use std::rc::Rc;

use glam::Vec2;

use crate::primitives::geometry::corners::Corners;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::VAlign;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::math::domain;
use crate::primitives::paint::chrome::Chrome;
use crate::theme::slider::SliderTheme;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::ui::routing::route::On;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::widget::Widget;
use crate::widgets::axis_keys::{AxisKeys, Travel};
use crate::widgets::bound_num::{self, BoundNum, MAX_DECIMALS, Numeric, StoreRule, TravelRule};
use crate::widgets::press_edit::{PointedValue, PressEdit};

/// Horizontal slider of a number the app keeps, over a range. Where a press or a drag points, and
/// where an arrow takes it, is what [`on_change`](crate::Response::on_change) hands over; the
/// release and each key are a commit ([`Edit`]):
///
/// ```
/// # use palantir::{Slider, Ui};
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
/// `id.with("rest")`, the unfilled remainder, which wears the track's color. Visuals come from
/// [`crate::SliderTheme`] (slot `slider`).
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Slider<'a, T> {
    widget: Widget,
    value: T,
    range: SliderRange,
    decimals: usize,
    style: Option<&'a SliderTheme>,
}

impl<'a, T: Numeric> Slider<'a, T> {
    /// `range` is required (a slider maps a track position onto its bounds);
    /// [`DragValue::range`](crate::DragValue::range) is a builder step.
    ///
    /// # Panics
    ///
    /// Panics unless both ends of `range` are finite.
    #[track_caller]
    pub fn new(value: T, range: RangeInclusive<f64>) -> Self {
        // An infinite end would make a click store `+inf`.
        let range = domain::f64::range(range);
        Self {
            widget: Widget::hstack()
                .sense(Sense::CLICK | Sense::DRAG)
                .focusable(true)
                .input_scope(AxisKeys::SCOPE),
            value,
            range: SliderRange {
                min: *range.start(),
                max: *range.end(),
                step: None,
            },
            decimals: 2,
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

    /// Digits after the decimal point a float target keeps when committed; ignored
    /// by the integer target. Default `2`. `n` is coerced to at most 15, the digits an `f64`
    /// holds.
    pub const fn decimals(mut self, n: usize) -> Self {
        self.decimals = if n < MAX_DECIMALS { n } else { MAX_DECIMALS };
        self
    }

    /// Per-instance override of [`Theme::slider`](crate::Theme::slider).
    pub fn style(mut self, s: impl Into<Option<&'a SliderTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Record the slider.
    pub fn show(mut self, ui: &mut Recorder) -> Response<Edit<T>> {
        let response = self.widget.response(ui);
        let ui_theme = Rc::clone(ui.theme());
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
        ui.handle(
            On::Input(id),
            id,
            PressEdit { id, value: moves },
            PressEdit::update,
        );
        record(self.widget, ui, theme, &response, fraction);
        response.making()
    }
}

/// Record the slider's parts with the knob `fraction` of the way along, whatever its number is.
fn record(
    mut widget: Widget,
    ui: &mut Recorder,
    theme: &SliderTheme,
    response: &Response,
    fraction: f32,
) {
    let id = response.id;
    let knob = domain::length_at_least(theme.knob_diameter, 1.0);
    let track_h = domain::length_at_least(theme.track_thickness, 0.0);
    let colors = if response.disabled {
        &theme.disabled
    } else {
        &theme.enabled
    };
    let pill = Corners::all(track_h * 0.5);
    let fill_chrome = Chrome::rounded(colors.fill, pill);
    let track_chrome = Chrome::rounded(colors.track, pill);
    let knob_chrome = Chrome::rounded(colors.knob, knob * 0.5);

    widget
        .configure()
        .default_size((Sizing::FILL, knob))
        .default_child_align(VAlign::Center);

    let [filled, remainder] = Sizing::split(fraction);
    widget.record(ui, None, |ui| {
        let track = Sizing::fixed(track_h);
        Widget::leaf()
            .id(id.with("fill"))
            .size((filled, track))
            .record(ui, Some(&fill_chrome), |_| {});
        let knob = Sizing::fixed(knob);
        Widget::leaf()
            .id(id.with("knob"))
            .size((knob, knob))
            .record(ui, Some(&knob_chrome), |_| {});
        Widget::leaf()
            .id(id.with("rest"))
            .size((remainder, track))
            .record(ui, Some(&track_chrome), |_| {});
    });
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
        let travel = Travel::of(press, AxisKeys::SLIDER);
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
