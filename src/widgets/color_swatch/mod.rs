//! A color chip over a checker for translucent colors.

use std::rc::Rc;

use crate::primitives::color::RgbaF32;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::math::domain;
use crate::primitives::paint::chrome::Chrome;
use crate::shape::Shape;
use crate::theme::color_picker::ColorPickerTheme;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::theme::selection::Selection;
use crate::ui::recorder::Recorder;
use crate::widget_core::activation::Activation;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::widget::Widget;
use crate::widgets::checkerboard::Checkerboard;

/// A chip painting one color, over a checkerboard when it is translucent.
///
/// It frames the color in [`ColorPickerTheme::chip`]'s look for its state, and lays
/// [`ColorPickerTheme::disabled_veil`] over it while disabled. Sized from
/// [`ColorPickerTheme::swatch_size`].
///
/// It writes nothing. It senses a click, taken by [`on_click()`](crate::Response::on_click), and
/// takes focus, where Space and Enter click it. Without the click sense it is display only, for the
/// keys too, and `focusable(false)` removes its Tab stop.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ColorSwatch<'a> {
    widget: Widget,
    color: RgbaF32,
    style: Option<&'a ColorPickerTheme>,
}

impl<'a> ColorSwatch<'a> {
    /// A chip showing `color`.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](crate::widget::domain::is_color).
    #[track_caller]
    pub fn new(color: RgbaF32) -> Self {
        color.validate();
        Self {
            widget: Widget::leaf().sense(Sense::CLICK).focusable(true),
            color,
            style: None,
        }
    }

    /// Per-instance override of [`Theme::color_picker`](crate::Theme::color_picker).
    pub fn style(mut self, s: impl Into<Option<&'a ColorPickerTheme>>) -> Self {
        self.style = s.into();
        self
    }

    pub(crate) const fn color(mut self, color: RgbaF32) -> Self {
        self.color = color;
        self
    }

    pub(crate) fn resolve(&mut self, ui: &mut Recorder) -> WidgetId {
        self.widget.resolve(ui)
    }

    /// Record the chip and report whether it was clicked.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        // `Rc` bump so the theme outlives the `&mut Recorder` the look's animation takes.
        let ui_theme = Rc::clone(ui.theme());
        let theme = self.style.unwrap_or(&ui_theme.color_picker);
        let side = domain::length_at_least(theme.swatch_size, 1.0);
        let mut widget = self
            .widget
            .default_size((Sizing::fixed(side), Sizing::fixed(side)));
        let response = widget.activation_response(ui, Activation::Button);
        let color = if response.disabled {
            theme.disabled_veil.over(self.color)
        } else {
            self.color
        };
        let plan = theme
            .chip
            .plan(&response, Selection::Unselected, ui_theme.text);
        let look = widget.wear(ui, plan);
        // The body paints the chrome in a closure, where a panic loses the caller's line.
        look.chrome.validate();
        let presses = widget.take_presses();
        // The body paints the look over the checker; the node keeps its corners, which the focus
        // ring follows.
        let Chrome { corners, paint } = look.chrome;
        let node = Chrome::NONE.with_corners(corners);
        widget.record(ui, Some(&node), |ui| {
            let shape = Shape::rect().corners(corners);
            if color.a < 1.0 {
                Checkerboard::new(theme).paint(ui, shape);
            }
            ui.add_shape(shape, paint.with_fill(color));
            if let Some(presses) = presses {
                presses.draw(ui, corners);
            }
        });
        response
    }
}

impl Configure for ColorSwatch<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::host::harness::Harness;
    use crate::primitives::color::rgba_f16::RgbaF16;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::shape::paint::closed_paint::ClosedPaint;
    use crate::shape::paint::lowered_brush::LoweredBrush;
    use crate::shape::record::ShapeRecord;

    /// The color the chip `id` shows, its last shape.
    pub(crate) fn color_of<A: 'static>(h: &Harness<A>, id: WidgetId) -> RgbaF16 {
        let chip = h.node_of(id).expect("the chip recorded");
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
