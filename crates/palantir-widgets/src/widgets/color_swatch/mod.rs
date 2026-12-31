//! A color chip over a checker for translucent colors.

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::checkerboard::Checkerboard;
use crate::widgets::color_picker::color_picker_theme::ColorPickerTheme;
use crate::widgets::valid;
use palantir_core::widget::{Activation, ConfigureDefaults, Leaf, Recorder, Selection, Widget};
use palantir_core::{Chrome, Configure, Layers, Response, RgbaF32, Sense, Shape, WidgetId};

/// A chip painting one color, over a checkerboard when it is translucent.
///
/// It frames the color in [`ColorPickerTheme::chip`]'s look for its state, and lays
/// [`ColorPickerTheme::disabled_veil`] over it while disabled. Sized from
/// [`ColorPickerTheme::swatch_size`].
///
/// It writes nothing. It senses a click, taken by
/// [`on_click()`](palantir_core::Response::on_click), and takes focus, where Space and Enter click
/// it. Without the click sense it is display only, for the keys too, and `focusable(false)` removes
/// its Tab stop.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ColorSwatch<'a> {
    widget: Widget,
    color: RgbaF32,
    style: Option<&'a ColorPickerTheme>,
}

impl<'a> ColorSwatch<'a> {
    /// A chip showing `color`, by default a square of its theme's swatch size.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](palantir_core::widget::domain::is_color).
    #[track_caller]
    pub fn new(color: RgbaF32) -> Self {
        Self {
            widget: Widget::new().sense(Sense::CLICK).focusable(true),
            color: domain::color(color),
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::color_picker`].
    pub fn style(mut self, s: impl Into<Option<&'a ColorPickerTheme>>) -> Self {
        self.style = s.into();
        self
    }

    pub(crate) const fn color(mut self, color: RgbaF32) -> Self {
        self.color = color;
        self
    }

    /// The node that paints the color of the chip `id`.
    pub(crate) fn face_id(id: WidgetId) -> WidgetId {
        id.with("face")
    }

    pub(crate) fn resolve(&mut self, ui: &mut Recorder) -> WidgetId {
        self.widget.resolve(ui)
    }

    /// Record the chip and report whether it was clicked.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        // `Rc` bump so the theme outlives the `&mut Recorder` the look's animation takes.
        let ui_theme = ui.theme_part::<WidgetsTheme>();
        let theme = self.style.unwrap_or(&ui_theme.color_picker);
        let side = domain::length_at_least(theme.swatch_size, 1.0);
        let mut widget = self.widget.default_size(side);
        let response = widget.activation_response(ui, Activation::Button);
        let color = if response.disabled {
            theme.disabled_veil.over(self.color)
        } else {
            self.color
        };
        let plan = theme
            .chip
            .plan(&response, Selection::Unselected, ui.theme().text);
        let look = widget.wear(ui, plan);
        // The body paints the chrome in a closure, where a panic loses the caller's line.
        valid::chrome(&look.chrome);
        // The frame paints the look over the checker; the widget over it keeps its corners, which the
        // focus ring follows, and draws its presses over both.
        let Chrome { corners, paint } = look.chrome;
        let node = Chrome::NONE.with_corners(corners);
        let frame = widget.split_frame(Self::face_id(response.id));
        frame.record(ui, None, Layers::new(), |ui| {
            let shape = Shape::rect().corners(corners);
            if color.a < 1.0 {
                Checkerboard::new(theme).paint(ui, shape);
            }
            ui.add_shape(shape, paint.with_fill(color));
            widget.record(ui, Some(&node), Leaf, |_| {});
        });
        response
    }
}

impl Configure for ColorSwatch<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::widgets::color_swatch::ColorSwatch;
    use palantir_core::WidgetId;
    use palantir_core::parts::{ClosedPaint, LoweredBrush, RgbaF16, ShapeRecord};
    use palantir_host::Harness;

    /// The color the chip `id` shows, its last shape.
    pub(crate) fn color_of<A: 'static>(h: &Harness<A>, id: WidgetId) -> RgbaF16 {
        let chip = h
            .node_of(ColorSwatch::face_id(id))
            .expect("the chip recorded");
        let tree = h.ui().tree(chip.plane.layer);
        let Some(ShapeRecord::Closed {
            paint: ClosedPaint::Fill(paint),
            ..
        }) = tree.shapes_of(chip.node).last()
        else {
            panic!("a chip's last shape is its color");
        };
        let LoweredBrush::Solid(color) = paint.fill else {
            panic!("a chip shows one color");
        };
        color
    }
}

#[cfg(test)]
mod tests;
