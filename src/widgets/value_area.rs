//! The shared scaffold behind the color picker's value areas: the field and the strips.

use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::paint::image::Image;
use crate::shape::Shape;
use crate::shape::image_paint::ImagePaint;
use crate::theme::color_picker::ColorPickerTheme;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::{Configure, ConfigureDefaults};
use crate::widget_core::value_response::ValueResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::axis_keys::AxisKeys;
use crate::widgets::color_surface;
use crate::widgets::color_surface::ColorSurface;
use crate::widgets::press_point;
use crate::widgets::press_start;
use glam::Vec2;
use std::rc::Rc;

/// What [`ColorField`](crate::ColorField) and [`ColorStrip`](crate::ColorStrip) share: a
/// focusable box that a press, a drag or the arrow keys write a value through, painted with a
/// texture of its value space. Each widget owns one and finishes through [`Self::show`] with its
/// [`AreaValue`].
#[derive(Debug)]
pub(crate) struct ValueArea<'a> {
    pub(crate) widget: Widget,
    /// Texel edge in physical pixels.
    pub(crate) texel_size: u32,
    pub(crate) style: Option<&'a ColorPickerTheme>,
}

/// What sets one value area apart: the value it writes, the keys that move it, the texture of
/// its value space and its handle.
pub(crate) trait AreaValue {
    /// Everything the texture fill reads, compared exactly; a change refills it.
    type Surface: Copy + PartialEq + 'static;
    /// The value the area writes, compared exactly; a release that leaves it where the press
    /// found it commits nothing.
    type Value: Copy + PartialEq + 'static;
    /// What one frame's keys ask for, along each axis the area has.
    type Keys;
    fn themed(theme: &ColorPickerTheme) -> Size;
    /// Writes the value under a press at `at`, a fraction of the area from its top left, and
    /// reports whether it moved.
    fn press(&mut self, at: Vec2) -> bool;
    /// This frame's keys, read through `widget`.
    fn read_keys(widget: &mut Widget, ui: &mut Recorder) -> Self::Keys;
    /// Moves the value by `keys` and reports whether it moved.
    fn travel(&mut self, keys: Self::Keys) -> bool;
    fn value(&self) -> Self::Value;
    fn surface(&self) -> Self::Surface;
    /// Fills the texture for `surface`, sRGB-encoded.
    fn fill(surface: Self::Surface, image: &mut Image);
    /// Paints under the texture; nothing by default.
    fn underlay(&self, _ui: &mut Recorder, _theme: &ColorPickerTheme) {}
    /// Where the value's handle stands.
    fn handle_at(&self) -> HandleAt;
    /// Paints the handle over the texture, around the node at [`Self::handle_at`].
    fn handle(ui: &mut Recorder, theme: &ColorPickerTheme);
}

/// Where a handle stands in its area, in fractions from the top left. Layout places it, so it
/// stands right on an area's first frame and as the area is resized.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum HandleAt {
    /// On a node of no width and the area's height, this far across.
    Across(f32),
    /// On a node of no size at this point.
    Point(Vec2),
}

impl HandleAt {
    /// Record the handle's node in the area `id`, `paint` painting it.
    fn record(self, ui: &mut Recorder, id: WidgetId, paint: impl FnOnce(&mut Recorder)) {
        let spacer = |ui: &mut Recorder, name: &'static str, size: (Sizing, Sizing)| {
            Widget::leaf()
                .id(id.with(name))
                .size(size)
                .record(ui, None, |_| {});
        };
        let row = |ui: &mut Recorder, across: f32, height: Sizing| {
            let [before, after] = Sizing::split(across);
            Widget::hstack()
                .id(id.with("handle-row"))
                .size((Sizing::FILL, height))
                .record(ui, None, |ui| {
                    spacer(ui, "handle-before", (before, height));
                    Widget::leaf()
                        .id(id.with("handle"))
                        .size((Sizing::fixed(0.0), height))
                        .record(ui, None, paint);
                    spacer(ui, "handle-after", (after, height));
                });
        };
        match self {
            Self::Across(across) => row(ui, across, Sizing::FILL),
            Self::Point(at) => {
                let [above, below] = Sizing::split(at.y);
                Widget::vstack()
                    .id(id.with("handle-column"))
                    .size((Sizing::FILL, Sizing::FILL))
                    .record(ui, None, |ui| {
                        spacer(ui, "handle-above", (Sizing::FILL, above));
                        row(ui, at.x, Sizing::fixed(0.0));
                        spacer(ui, "handle-below", (Sizing::FILL, below));
                    });
            }
        }
    }
}

impl ValueArea<'_> {
    #[track_caller]
    pub(crate) fn new() -> Self {
        Self {
            widget: Widget::zstack()
                .sense(Sense::CLICK | Sense::DRAG)
                .focusable(true)
                .input_scope(AxisKeys::SCOPE),
            texel_size: color_surface::TEXEL_SIZE,
            style: None,
        }
    }

    /// Records the area for `value`. A press writes on every gesture frame and commits on the
    /// release that leaves the value apart from where the press found it; a key that moves it
    /// writes and commits at once.
    pub(crate) fn show<V: AreaValue>(self, ui: &mut Recorder, mut value: V) -> ValueResponse {
        let Self {
            widget,
            texel_size,
            style,
        } = self;
        // An `Rc` bump, so the theme outlives the `&mut Recorder` the record takes.
        let ui_theme = Rc::clone(ui.theme());
        let theme = style.unwrap_or(&ui_theme.color_picker);
        let themed = V::themed(theme);
        // The value space spans the whole box, so a padding insets no handle.
        let mut widget = widget
            .default_size((Sizing::fixed(themed.w), Sizing::fixed(themed.h)))
            .padding(Spacing::ZERO);
        let response = widget.response(ui);
        let id = response.id;
        let size = ui.tracked_size(id).unwrap_or(themed);

        let before = value.value();
        let pressed = press_point::pointed(ui, &response, 0.0).is_some_and(|at| value.press(at));
        let keyed = !response.disabled && ui.holds_keys(id) && {
            let keys = V::read_keys(&mut widget, ui);
            // A held press owns the value: its next frame would take the step back.
            !response.left.held() && value.travel(keys)
        };
        let release_moved = press_start::moved_since_press(ui, &response, before, value.value());

        let texels = color_surface::texture_size(size, texel_size, ui);
        let surface = value.surface();
        widget.record(ui, None, |ui| {
            value.underlay(ui, theme);
            let image = ui.with_state::<ColorSurface<V::Surface>, _>(id, |ui, built| {
                built
                    .ensure(ui, texels, surface, |image| V::fill(surface, image))
                    .clone()
            });
            ui.add_shape(Shape::rect(), ImagePaint::new(image).fit(Fit::Fill));
            value.handle_at().record(ui, id, |ui| V::handle(ui, theme));
            if response.disabled {
                ui.add_shape(Shape::rect(), theme.disabled_veil);
            }
        });
        ValueResponse::gesture(response, pressed, keyed, release_moved)
    }
}

#[cfg(test)]
mod tests {
    use crate::host::harness::Harness;
    use crate::primitives::color::RgbaF32;
    use crate::primitives::color::color_coords::ColorCoords;
    use crate::primitives::color::color_model::ColorModel;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::pointer::PointerButton;
    use crate::primitives::math::domain::test_internals::assert_close;
    use crate::scene::layer::Layer;
    use crate::ui::internals::Ui;
    use crate::widget_core::configure::Configure;
    use crate::widget_core::value_response::ValueResponse;
    use crate::widgets::color_field::ColorField;
    use crate::widgets::color_strip::ColorStrip;
    use crate::widgets::color_surface::ColorSurface;
    use glam::UVec2;

    /// One area of `surface` over `value`, shown by `show` (disabled when its flag is set) and
    /// read by `read`: Home moves the value to 0 and commits in that one frame, a second Home
    /// moves nothing and reports nothing, and a disabled area takes no press at its center and
    /// lays the veil over its colors, one shape past the enabled area's.
    fn check<T>(
        label: &str,
        surface: UVec2,
        mut value: T,
        show: fn(&mut Ui, &mut T, bool) -> ValueResponse,
        read: fn(&T) -> f32,
    ) {
        let id = WidgetId::from_hash("value-area");
        let mut h = Harness::mono(surface);
        let frame = |h: &mut Harness, value: &mut T, disabled: bool| {
            h.frame_value(|ui| show(ui, value, disabled))
        };
        frame(&mut h, &mut value, false);
        h.ui_mut().set_focus(id);
        frame(&mut h, &mut value, false);
        h.key(Key::Home);
        frame(&mut h, &mut value, false).assert_signals(true, true, &format!("{label}: Home"));
        assert_eq!(read(&value), 0.0, "{label}: Home");
        h.key(Key::Home);
        frame(&mut h, &mut value, false).assert_signals(
            false,
            false,
            &format!("{label}: a key that moves nothing"),
        );

        let shapes = |h: &Harness| {
            let node = h.node_of(id).expect("the area recorded").node;
            h.ui().tree(Layer::Main).shapes_of(node).count()
        };
        let enabled = shapes(&h);
        let before = read(&value);
        h.press(surface.as_vec2() / 2.0, PointerButton::Left);
        frame(&mut h, &mut value, true).assert_signals(false, false, &format!("{label}: disabled"));
        assert_eq!(
            read(&value),
            before,
            "{label}: a disabled area writes nothing"
        );
        assert_eq!(shapes(&h), enabled + 1, "{label}: the veil");
    }

    /// Both values the color picker's areas write keep the area's protocol, each from 0.5.
    #[test]
    fn a_key_commits_at_once_and_a_disabled_area_takes_no_press() {
        let mut coords = ColorCoords::default();
        coords = coords.with_saturation(0.5);
        check(
            "field",
            UVec2::new(208, 160),
            coords,
            |ui, coords, disabled| {
                ColorField::new(coords)
                    .id(WidgetId::from_hash("value-area"))
                    .disabled(disabled)
                    .show(ui)
            },
            |coords| coords.saturation(),
        );
        check(
            "alpha bar",
            UVec2::new(208, 14),
            RgbaF32::hex(0x4cd3ff).with_alpha(0.5),
            |ui, color, disabled| {
                ColorStrip::alpha(color)
                    .id(WidgetId::from_hash("value-area"))
                    .disabled(disabled)
                    .show(ui)
            },
            |color| color.a,
        );
    }

    /// A handle stands on its value in the frame that shows it, whatever the area's last size: a
    /// hue of 0.9 at 0.9 · 162 = 145.8 on the strip's first frame and at 0.9 · 300 = 270 on the
    /// frame it becomes 300 px wide, a field's 0.25 across and 0.75 up at (50, 25) of 200 x 100. A
    /// padding insets none.
    #[test]
    fn a_handle_stands_on_its_value_from_the_first_frame() {
        let id = WidgetId::from_hash("value-area");
        let handle = |h: &Harness| h.layout_rect(id.with("handle")).expect("a handle");
        let hue = ColorCoords::default().with_hue(0.9);
        let mut h = Harness::mono(UVec2::new(400, 200));
        for (width, x) in [(162.0, 145.8), (300.0, 270.0)] {
            h.frame(|ui| {
                ColorStrip::hue(&mut { hue })
                    .id(id)
                    .size((width, 14.0))
                    .padding(5.0)
                    .show(ui);
            });
            let rect = handle(&h);
            assert_close(rect.min.x, x, 1e-3, "the handle");
            assert_eq!((rect.min.y, rect.size), (0.0, Size::new(0.0, 14.0)));
        }

        let at = ColorCoords::default()
            .with_saturation(0.25)
            .with_value(0.75);
        let mut h = Harness::mono(UVec2::new(400, 200));
        h.frame(|ui| {
            ColorField::new(&mut { at })
                .id(id)
                .size((200.0, 100.0))
                .show(ui);
        });
        assert_eq!(handle(&h), Rect::new(50.0, 25.0, 0.0, 0.0));
    }

    /// The texture has the texels of the size the area takes in that same frame, one for each 4 px,
    /// on its first frame and on one that resizes it.
    #[test]
    fn a_texture_fits_the_area_of_its_own_frame() {
        let id = WidgetId::from_hash("value-area");
        let mut h = Harness::mono(UVec2::new(400, 200));
        for (size, texels) in [
            ((200.0, 100.0), UVec2::new(50, 25)),
            ((400.0, 200.0), UVec2::new(100, 50)),
            ((80.0, 40.0), UVec2::new(20, 10)),
        ] {
            let report = h.step(|ui| {
                ColorField::new(&mut ColorCoords::default())
                    .id(id)
                    .size(size)
                    .show(ui);
            });
            assert!(!report.repaint_requested, "{size:?}");
            let surface = h.state::<ColorSurface<(ColorModel, f32)>>(id);
            assert_eq!(
                surface.and_then(ColorSurface::built_size),
                Some(texels),
                "{size:?}"
            );
        }
    }
}
