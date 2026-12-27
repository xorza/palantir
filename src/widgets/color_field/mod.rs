//! The saturation/value area of a color picker, and the texture it paints itself with.

use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::{ColorModel, HUE_BLOCK};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::input::keyboard::key::Key;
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
use crate::widgets::axis_keys::{AxisKeys, KeyPair, Travel, UNIT_PAGE, UNIT_STEP};
use crate::widgets::color_surface;
use crate::widgets::value_area::{AreaValue, HandleAt, ValueArea};
use glam::Vec2;

/// The two-axis area of a color picker: saturation left to right, value bottom to top, at the
/// bound hue. Exact per texel: a CPU texture refreshed in place when hue or model moves, since a
/// gradient stack interpolates in linear light and a vertex-colored mesh crushes the darks.
/// Returns [`ValueResponse`].
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ColorField<'a> {
    area: ValueArea<'a>,
    coords: &'a mut ColorCoords,
}

const ACROSS: AxisKeys = AxisKeys {
    steps: &[KeyPair {
        back: Key::ArrowLeft,
        forward: Key::ArrowRight,
    }],
    page: None,
    ends: Some(KeyPair {
        back: Key::Home,
        forward: Key::End,
    }),
};

const UP: AxisKeys = AxisKeys {
    steps: &[KeyPair {
        back: Key::ArrowDown,
        forward: Key::ArrowUp,
    }],
    page: Some(KeyPair {
        back: Key::PageDown,
        forward: Key::PageUp,
    }),
    ends: None,
};

impl<'a> ColorField<'a> {
    /// A field driving `coords`.
    #[track_caller]
    pub fn new(coords: &'a mut ColorCoords) -> Self {
        Self {
            area: ValueArea::new(),
            coords,
        }
    }

    /// The edge of one texture texel in physical pixels, as a power of two. Default 4. Worst error
    /// against the exact color in 8-bit sRGB units
    /// (`tests::texel_size_four_tracks_the_exact_color`):
    ///
    /// | texel size | Okhsv | HSV | texels to convert |
    /// |---|---|---|---|
    /// | 1 | 0 | 0 | 74 880 |
    /// | 2 | 4 | 1 | 18 720 |
    /// | **4** | **9** | **3** | **4 680** |
    /// | 8 | 16 | 6 | 1 170 |
    /// | 16 | 25 | 14 | 293 |
    ///
    /// Four costs a sixteenth of the conversions for an error nobody reads off a picker.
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

    /// Record the field and report what the gesture did to the coordinates.
    pub fn show(self, ui: &mut Recorder) -> ValueResponse {
        self.area.show(ui, Field(self.coords))
    }
}

impl Configure for ColorField<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.area.widget.configure()
    }
}

#[derive(Debug)]
struct Field<'a>(&'a mut ColorCoords);

impl Field<'_> {
    fn write(&mut self, saturation: f32, value: f32) -> bool {
        let before = *self.0;
        *self.0 = self.0.with_saturation(saturation).with_value(value);
        *self.0 != before
    }
}

/// One frame's keys along the field's axes.
#[derive(Clone, Copy, Debug)]
struct FieldKeys {
    across: Travel,
    up: Travel,
}

impl AreaValue for Field<'_> {
    type Surface = (ColorModel, f32);
    type Value = ColorCoords;
    type Keys = FieldKeys;

    fn themed(theme: &ColorPickerTheme) -> Size {
        Size::new(
            domain::length_at_least(theme.field_width, 1.0),
            domain::length_at_least(theme.field_height, 1.0),
        )
    }

    fn press(&mut self, at: Vec2) -> bool {
        self.write(at.x, 1.0 - at.y)
    }

    fn read_keys(widget: &mut Widget, ui: &mut Recorder) -> FieldKeys {
        FieldKeys {
            across: ACROSS.read(widget, ui),
            up: UP.read(widget, ui),
        }
    }

    fn travel(&mut self, FieldKeys { across, up }: FieldKeys) -> bool {
        let saturation = across.on_unit_axis(self.0.saturation(), UNIT_STEP, UNIT_PAGE);
        let value = up.on_unit_axis(self.0.value(), UNIT_STEP, UNIT_PAGE);
        self.write(saturation, value)
    }

    fn value(&self) -> ColorCoords {
        *self.0
    }

    fn surface(&self) -> Self::Surface {
        (self.0.model(), self.0.hue())
    }

    fn fill((model, hue): Self::Surface, image: &mut Image) {
        fill(image, model, hue);
    }

    fn handle_at(&self) -> HandleAt {
        HandleAt::Point(Vec2::new(self.0.saturation(), 1.0 - self.0.value()))
    }

    fn handle(ui: &mut Recorder, theme: &ColorPickerTheme) {
        let radius = domain::length_at_least(theme.handle_radius, 1.0);
        let width = domain::length_at_least(theme.handle_width, 0.0);
        let inner = domain::length_at_least(radius - width, 0.0);
        for (radius, color) in [(radius, theme.handle_outer), (inner, theme.handle_inner)] {
            let ring = Rect::from_center_size(Vec2::ZERO, Size::from(2.0 * radius));
            ui.add_shape(Shape::circle().at(ring), Stroke::new(color, width));
        }
    }
}

// Every texel shares the hue, so its gamut solve belongs outside the loop, and every texel of a
// column its saturation, so that column's solve belongs outside the rows.
fn fill(image: &mut Image, model: ColorModel, hue: f32) {
    let slice = model.slice(hue);
    let size = image.size().as_vec2();
    let width = image.size().x as usize;
    let texels = image.texels_mut();
    for start in (0..width).step_by(HUE_BLOCK) {
        let cols = start..width.min(start + HUE_BLOCK);
        let block = slice.block(cols.clone().map(|col| (col as f32 + 0.5) / size.x));
        for (row, line) in texels.chunks_exact_mut(width).enumerate() {
            block.row(1.0 - (row as f32 + 0.5) / size.y, &mut line[cols.clone()]);
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod bench;

#[cfg(test)]
mod tests;
