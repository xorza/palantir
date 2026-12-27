//! The one-axis bars of a color picker: hue, and alpha over its checker.

use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::ColorModel;
use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::size::Size;
use crate::primitives::math::domain;
use crate::primitives::paint::image::Image;
use crate::primitives::paint::stroke::Stroke;
use crate::shape::Shape;
use crate::theme::color_picker::ColorPickerTheme;
use crate::ui::recorder::Recorder;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::axis_keys::{AxisKeys, Travel, UNIT_PAGE, UNIT_STEP};
use crate::widgets::checkerboard::Checkerboard;
use crate::widgets::color_surface;
use crate::widgets::value_area::{AreaValue, HandleAt, ValueArea};
use glam::Vec2;

/// A one-axis bar of a color picker: the hue ramp, or one color's alpha ramp over its checker.
///
/// Exact per texel, as [`ColorField`](crate::ColorField) explains.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ColorStrip<'a> {
    area: ValueArea<'a>,
    kind: StripKind<'a>,
}

#[derive(Debug)]
enum StripKind<'a> {
    Hue(&'a mut ColorCoords),
    Alpha(&'a mut RgbaF32),
}

impl<'a> ColorStrip<'a> {
    /// A strip over the hue of `coords`.
    #[track_caller]
    pub fn hue(coords: &'a mut ColorCoords) -> Self {
        Self::new(StripKind::Hue(coords))
    }

    /// An alpha bar over `color`.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](crate::widget::domain::is_color).
    #[track_caller]
    pub fn alpha(color: &'a mut RgbaF32) -> Self {
        color.validate();
        Self::new(StripKind::Alpha(color))
    }

    #[track_caller]
    fn new(kind: StripKind<'a>) -> Self {
        Self {
            area: ValueArea::new(),
            kind,
        }
    }

    /// Edge of one texture texel in physical pixels, a power of two; default 4. See
    /// [`ColorField::texel_size`](crate::ColorField::texel_size).
    ///
    /// # Panics
    ///
    /// Panics unless `n` is a power of two from 1 to 16.
    #[track_caller]
    pub const fn texel_size(mut self, n: u32) -> Self {
        self.area.texel_size = domain::power_of_two_in(n, color_surface::MAX_TEXEL_SIZE);
        self
    }

    /// Per-instance override of [`Theme::color_picker`](crate::Theme::color_picker).
    pub fn style(mut self, s: impl Into<Option<&'a ColorPickerTheme>>) -> Self {
        self.area.style = s.into();
        self
    }

    /// Records the strip.
    pub fn show(self, ui: &mut Recorder) -> ValueResponse {
        self.area.show(ui, self.kind)
    }
}

impl Configure for ColorStrip<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.area.widget.configure()
    }
}

impl StripKind<'_> {
    const fn read(&self) -> f32 {
        match self {
            Self::Hue(coords) => coords.hue(),
            Self::Alpha(color) => color.a,
        }
    }

    fn write(&mut self, at: f32) -> bool {
        let before = self.read();
        match self {
            Self::Hue(coords) => **coords = coords.with_hue(at),
            Self::Alpha(color) => color.a = at.clamp(0.0, 1.0),
        }
        self.read() != before
    }

    const fn paint(&self) -> StripPaint {
        match self {
            Self::Hue(coords) => StripPaint::Hue(coords.model()),
            Self::Alpha(color) => StripPaint::Alpha(color.with_alpha(1.0)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum StripPaint {
    Hue(ColorModel),
    Alpha(RgbaF32),
}

impl StripPaint {
    const fn wants_checker(self) -> bool {
        matches!(self, Self::Alpha(_))
    }

    fn fill(self, image: &mut Image) {
        let width = image.size().x;
        for (col, texel) in image.row_mut(0).iter_mut().enumerate() {
            let along = (col as f32 + 0.5) / width as f32;
            *texel = match self {
                Self::Hue(model) => model.slice(along).color(1.0, 1.0).to_srgba8(),
                Self::Alpha(color) => color.with_alpha(along).to_srgba8(),
            };
        }
        image.repeat_row(0);
    }
}

impl AreaValue for StripKind<'_> {
    type Surface = StripPaint;
    type Value = f32;
    type Keys = Travel;

    fn themed(theme: &ColorPickerTheme) -> Size {
        Size::new(
            domain::length_at_least(theme.field_width, 1.0),
            domain::length_at_least(theme.bar_thickness, 1.0),
        )
    }

    fn press(&mut self, at: Vec2) -> bool {
        self.write(at.x)
    }

    fn read_keys(widget: &mut Widget, ui: &mut Recorder) -> Travel {
        AxisKeys::SLIDER.read(widget, ui)
    }

    fn travel(&mut self, travel: Travel) -> bool {
        let mut at = travel.on_unit_axis(self.read(), UNIT_STEP, UNIT_PAGE);
        if travel.end.is_none() && matches!(self, Self::Hue(_)) && !(0.0..=1.0).contains(&at) {
            // Steps wrap round the hue circle; positions do not (drag, Home, End clamp in
            // `ColorCoords::with_hue`).
            at = at.rem_euclid(1.0);
        }
        self.write(at)
    }

    fn value(&self) -> f32 {
        self.read()
    }

    fn surface(&self) -> StripPaint {
        self.paint()
    }

    fn fill(surface: StripPaint, image: &mut Image) {
        surface.fill(image);
    }

    fn underlay(&self, ui: &mut Recorder, theme: &ColorPickerTheme) {
        if self.paint().wants_checker() {
            Checkerboard::new(theme).paint(ui, Shape::rect());
        }
    }

    fn handle_at(&self) -> HandleAt {
        HandleAt::Across(self.read())
    }

    fn handle(ui: &mut Recorder, theme: &ColorPickerTheme) {
        let width = domain::length_at_least(theme.handle_width, 0.0);
        for (color, width) in [
            (theme.handle_outer, width * 2.5),
            (theme.handle_inner, width),
        ] {
            let line = Shape::line(Vec2::ZERO, Vec2::Y).fit(Fit::Fill);
            ui.add_shape(line, Stroke::new(color, width));
        }
    }
}

#[cfg(test)]
mod tests;
