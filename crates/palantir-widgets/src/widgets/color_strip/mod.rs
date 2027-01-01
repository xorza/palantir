//! The one-axis bars of a color picker: hue, and alpha over its checker.

use glam::Vec2;

use crate::domain;
use crate::widgets::checkerboard::Checkerboard;
use crate::widgets::color_picker::color_picker_theme::ColorPickerTheme;
use crate::widgets::edit::Edit;
use crate::widgets::press_edit::PointedValue;
use crate::widgets::texel_grid;
use crate::widgets::unit_axis;
use crate::widgets::valid;
use crate::widgets::value_area::{AreaValue, HandleAt, ValueArea};
use palantir_core::widget::{AxisKeys, Recorder, Travel, Widget};
use palantir_core::{
    ColorCoords, ColorModel, Configure, Fit, Image, KeyPress, Response, RgbaF32, Shape, Size,
    SrgbaU8, Stroke,
};

/// A one-axis bar of a color picker: the hue ramp, or one color's alpha ramp over its checker. It
/// moves that part of the coordinates or the color it shows, and
/// [`on_change`](Response::on_change) hands them over.
///
/// Exact per texel, as [`ColorField`](crate::ColorField) explains.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ColorStrip<'a, T> {
    area: ValueArea<'a>,
    value: T,
}

impl ColorStrip<'_, ColorCoords> {
    /// A strip over the hue of `coords`, by default of its theme's strip size.
    #[track_caller]
    pub fn hue(coords: ColorCoords) -> Self {
        Self {
            area: ValueArea::new(AxisKeys::SLIDER.scope()),
            value: coords,
        }
    }

    /// Records the strip.
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<ColorCoords>> {
        self.area.show(ui, HueBar(self.value))
    }
}

impl ColorStrip<'_, RgbaF32> {
    /// An alpha bar over `color`, by default of its theme's strip size.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](palantir_core::widget::domain::is_color).
    #[track_caller]
    pub fn alpha(color: RgbaF32) -> Self {
        Self {
            area: ValueArea::new(AxisKeys::SLIDER.scope()),
            value: domain::color(color),
        }
    }

    /// Records the strip.
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<RgbaF32>> {
        self.area.show(ui, AlphaBar(self.value))
    }
}

impl<'a, T> ColorStrip<'a, T> {
    /// Edge of one texture texel in physical pixels, a power of two; default 4. See
    /// [`ColorField::texel_size`](crate::ColorField::texel_size).
    ///
    /// # Panics
    ///
    /// Panics unless `n` is a power of two from 1 to 16.
    #[track_caller]
    pub const fn texel_size(mut self, n: u32) -> Self {
        self.area.texel_size = domain::power_of_two_in(n, texel_grid::MAX_TEXEL_SIZE);
        self
    }

    /// Per-instance override of
    /// [`WidgetsTheme::color_picker`](crate::WidgetsTheme::color_picker).
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a ColorPickerTheme>>) -> Self {
        self.area.style = valid::style(s);
        self
    }
}

impl<T> Configure for ColorStrip<'_, T> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.area.widget.configure()
    }
}

#[derive(Debug)]
struct HueBar(ColorCoords);

impl PointedValue for HueBar {
    type Value = ColorCoords;

    fn value(&self) -> ColorCoords {
        self.0
    }

    fn set(&mut self, value: ColorCoords) {
        self.0 = value;
    }

    fn same(a: ColorCoords, b: ColorCoords) -> bool {
        a == b
    }

    fn band(&self) -> f32 {
        0.0
    }

    fn point(&mut self, at: Vec2) {
        self.0 = self.0.with_hue(at.x);
    }

    fn travel(&mut self, press: KeyPress) {
        let Some(travel) = AxisKeys::SLIDER.travel(press) else {
            return;
        };
        let mut at = unit_axis::moved(self.0.hue(), travel);
        if matches!(travel, Travel::Steps(_) | Travel::Pages(_)) && !(0.0..=1.0).contains(&at) {
            // Steps wrap round the hue circle; positions do not (drag, Home, End clamp in
            // `ColorCoords::with_hue`).
            at = at.rem_euclid(1.0);
        }
        self.0 = self.0.with_hue(at);
    }
}

impl AreaValue for HueBar {
    type Surface = ColorModel;

    fn themed(theme: &ColorPickerTheme) -> Size {
        bar_size(theme)
    }

    fn surface(&self) -> ColorModel {
        self.0.model()
    }

    fn fill(&model: &ColorModel, image: &mut Image) {
        fill_ramp(image, |along| {
            ColorCoords::new(model, along, 1.0, 1.0)
                .to_color()
                .to_srgba8()
        });
    }

    fn handle_at(&self) -> HandleAt {
        HandleAt::Across(self.0.hue())
    }

    fn handle(ui: &mut Recorder, theme: &ColorPickerTheme) {
        paint_handle(ui, theme);
    }
}

#[derive(Debug)]
struct AlphaBar(RgbaF32);

impl PointedValue for AlphaBar {
    type Value = RgbaF32;

    fn value(&self) -> RgbaF32 {
        self.0
    }

    fn set(&mut self, value: RgbaF32) {
        self.0 = value;
    }

    fn same(a: RgbaF32, b: RgbaF32) -> bool {
        a == b
    }

    fn band(&self) -> f32 {
        0.0
    }

    fn point(&mut self, at: Vec2) {
        self.0.a = at.x.clamp(0.0, 1.0);
    }

    fn travel(&mut self, press: KeyPress) {
        let Some(travel) = AxisKeys::SLIDER.travel(press) else {
            return;
        };
        self.0.a = unit_axis::moved(self.0.a, travel).clamp(0.0, 1.0);
    }
}

impl AreaValue for AlphaBar {
    /// The color with no alpha of its own.
    type Surface = RgbaF32;

    fn themed(theme: &ColorPickerTheme) -> Size {
        bar_size(theme)
    }

    fn surface(&self) -> RgbaF32 {
        self.0.with_alpha(1.0)
    }

    fn fill(color: &RgbaF32, image: &mut Image) {
        fill_ramp(image, |along| color.with_alpha(along).to_srgba8());
    }

    fn underlay(&self, ui: &mut Recorder, theme: &ColorPickerTheme) {
        Checkerboard::new(theme).paint(ui, Shape::rect());
    }

    fn handle_at(&self) -> HandleAt {
        HandleAt::Across(self.0.a)
    }

    fn handle(ui: &mut Recorder, theme: &ColorPickerTheme) {
        paint_handle(ui, theme);
    }
}

const fn bar_size(theme: &ColorPickerTheme) -> Size {
    Size::new(
        domain::length_at_least(theme.field_width, 1.0),
        domain::length_at_least(theme.bar_thickness, 1.0),
    )
}

/// Fill `image` with `color` of the way along each texel's center.
fn fill_ramp(image: &mut Image, color: impl Fn(f32) -> SrgbaU8) {
    let width = image.size().x;
    for (col, texel) in image.row_mut(0).iter_mut().enumerate() {
        *texel = color((col as f32 + 0.5) / width as f32);
    }
    image.repeat_row(0);
}

fn paint_handle(ui: &mut Recorder, theme: &ColorPickerTheme) {
    let width = domain::length_at_least(theme.handle_width, 0.0);
    for (color, width) in [
        (theme.handle_outer, width * 2.5),
        (theme.handle_inner, width),
    ] {
        let line = Shape::line(Vec2::ZERO, Vec2::Y).fit(Fit::Fill);
        ui.add_shape(line, Stroke::new(color, width));
    }
}

#[cfg(test)]
mod tests;
