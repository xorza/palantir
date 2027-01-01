//! The shared scaffold behind the color picker's value areas: the field and the strips.

use crate::layouts::stack::Stack;

use glam::Vec2;

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::color_picker::color_picker_theme::ColorPickerTheme;
use crate::widgets::edit::Edit;
use crate::widgets::press_edit::{PointedValue, PressEdit};
use crate::widgets::texel_grid;
use palantir_core::widget::{ConfigureDefaults, Leaf, On, Recorder, TexelSurface, Widget};
use palantir_core::{
    Configure, Fit, Image, ImagePaint, KeyFilter, Layers, Recording, Response, Sense, Shape, Size,
    Sizing, Spacing, WidgetId,
};

/// What [`ColorField`](crate::ColorField) and [`ColorStrip`](crate::ColorStrip) share: a
/// focusable box that a press, a drag or the arrow keys move a value on, painted with a
/// texture of its value space. Each widget owns one and finishes through [`Self::show`] with its
/// [`AreaValue`].
#[derive(Debug)]
pub(crate) struct ValueArea<'a> {
    pub(crate) widget: Widget,
    /// Texel edge in physical pixels.
    pub(crate) texel_size: u32,
    pub(crate) style: Option<&'a ColorPickerTheme>,
}

/// What sets one value area apart: the value it moves, the texture of its value space and its
/// handle.
pub(crate) trait AreaValue: PointedValue {
    /// Everything the texture fill reads, compared exactly; a change refills it.
    type Surface: Copy + PartialEq + 'static;
    fn themed(theme: &ColorPickerTheme) -> Size;
    fn surface(&self) -> Self::Surface;
    /// Fills the texture for `surface`, sRGB-encoded.
    fn fill(surface: &Self::Surface, image: &mut Image);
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
            Widget::new()
                .id(id.with(name))
                .size(size)
                .record(ui, None, Leaf, |_| {});
        };
        let row = |ui: &mut Recorder, across: f32, height: Sizing| {
            let [before, after] = Sizing::split(across);
            Widget::new()
                .id(id.with("handle-row"))
                .size((Sizing::FILL, height))
                .record(ui, None, Stack::row(), |ui| {
                    spacer(ui, "handle-before", (before, height));
                    Widget::new()
                        .id(id.with("handle"))
                        .size((0.0, height))
                        .record(ui, None, Leaf, paint);
                    spacer(ui, "handle-after", (after, height));
                });
        };
        match self {
            Self::Across(across) => row(ui, across, Sizing::FILL),
            Self::Point(at) => {
                let [above, below] = Sizing::split(at.y);
                Widget::new()
                    .id(id.with("handle-column"))
                    .size(Sizing::FILL)
                    .record(ui, None, Stack::col(), |ui| {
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
    /// An area that takes the keys of `scope`.
    pub(crate) fn new(scope: KeyFilter) -> Self {
        Self {
            widget: Widget::new()
                .sense(Sense::CLICK | Sense::DRAG)
                .focusable(true)
                .input_scope(scope),
            texel_size: texel_grid::TEXEL_SIZE,
            style: None,
        }
    }

    /// Records the area for `value`, which it moves as a [`PressEdit`] does.
    pub(crate) fn show<V: AreaValue>(
        self,
        ui: &mut Recorder,
        mut value: V,
    ) -> Response<Edit<V::Value>> {
        let Self {
            widget,
            texel_size,
            style,
        } = self;
        // An `Rc` bump, so the theme outlives the `&mut Recorder` the record takes.
        let ui_theme = ui.theme_part::<WidgetsTheme>();
        let theme = style.unwrap_or(&ui_theme.color_picker);
        let themed = V::themed(theme);
        // The value space spans the whole box, so a padding insets no handle.
        let mut widget = widget
            .default_size((themed.w, themed.h))
            .padding(Spacing::ZERO);
        let response = widget.response(ui);
        let id = response.id;
        let size = ui.tracked_size(id).unwrap_or(themed);
        if !response.disabled {
            PressEdit::show_held(ui, id, &mut value);
        }

        let texels = texel_grid::texture_size(size, texel_size, ui);
        let surface = value.surface();
        widget.record(ui, None, Layers::new(), |ui| {
            value.underlay(ui, theme);
            let image = ui.with_state::<TexelSurface<V::Surface>, _>(id, |ui, built| {
                built.fill(ui, texels, surface, V::fill).clone()
            });
            ui.add_shape(Shape::rect(), ImagePaint::new(image).fit(Fit::Fill));
            value.handle_at().record(ui, id, |ui| V::handle(ui, theme));
            if response.disabled {
                ui.add_shape(Shape::rect(), theme.disabled_veil);
            }
        });
        let moves = PressEdit { id, value };
        response
            .making()
            .handle(ui, On::Input(id), moves, PressEdit::update)
    }
}

#[cfg(test)]
mod tests {
    use crate::tests_kit::face::Face;
    use crate::tests_kit::given::Given;
    use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
    use crate::tests_kit::numbers;
    use crate::widgets::color_field::ColorField;
    use crate::widgets::color_strip::ColorStrip;
    use crate::widgets::edit::Edit;
    use glam::{UVec2, Vec2};
    use palantir_core::{
        ColorCoords, Configure, Key, PointerButton, Rect, Response, RgbaF32, Size, WidgetId,
    };
    use palantir_host::Harness;

    type Show<T> = fn(&mut Ui<Edit<T>>, &T, bool) -> Response<Edit<T>>;

    /// One area of `surface` over `value`, shown by `show` (disabled when its flag is set) and
    /// read by `read`: Home moves the value to 0 and commits in that one frame, a second Home
    /// moves nothing and reports nothing, and a disabled area takes no press at its center and
    /// lays the veil over its colors, which the enabled one does not.
    fn check<T: Clone + 'static>(
        label: &str,
        surface: UVec2,
        mut value: T,
        show: Show<T>,
        read: fn(&T) -> f32,
    ) {
        let id = WidgetId::from_hash("value-area");
        let mut h = harness_kit::acting(surface);
        let frame = |h: &mut Harness<Edit<T>>, value: &mut T, disabled: bool| {
            Given::live(h, value, |ui, value| {
                show(ui, value, disabled).on_event(ui, |edit| edit);
            })
        };
        frame(&mut h, &mut value, false);
        h.focus(id);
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

        let veil = harness_kit::theme().widgets.color_picker.disabled_veil;
        let veiled = |h: &Harness<Edit<T>>| {
            let drawn = h.drawn_by(id);
            let last = drawn.last().and_then(Face::read);
            last.is_some_and(|face| face.fill == veil.to_srgba8())
        };
        assert!(!veiled(&h), "{label}: enabled");
        let before = read(&value);
        frame(&mut h, &mut value, true);
        h.press(surface.as_vec2() / 2.0, PointerButton::Left);
        frame(&mut h, &mut value, true).assert_signals(false, false, &format!("{label}: disabled"));
        assert_eq!(
            read(&value),
            before,
            "{label}: a disabled area writes nothing"
        );
        assert!(veiled(&h), "{label}: the veil");
    }

    /// Both values the color picker's areas write keep the area's protocol, each from 0.5.
    #[test]
    fn a_key_commits_at_once_and_a_disabled_area_takes_no_press() {
        let coords = ColorCoords::default().with_saturation(0.5);
        check(
            "field",
            UVec2::new(208, 160),
            coords,
            |ui, &coords, disabled| {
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
            |ui, &color, disabled| {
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
        let mut h = harness_kit::mono(UVec2::new(400, 200));
        for (width, x) in [(162.0, 145.8), (300.0, 270.0)] {
            h.frame(|ui| {
                ColorStrip::hue(hue)
                    .id(id)
                    .size((width, 14.0))
                    .padding(5.0)
                    .show(ui);
            });
            let rect = handle(&h);
            numbers::assert_close(rect.min.x, x, 1e-3, "the handle");
            assert_eq!((rect.min.y, rect.size), (0.0, Size::new(0.0, 14.0)));
        }

        let at = ColorCoords::default()
            .with_saturation(0.25)
            .with_value(0.75);
        let mut h = harness_kit::mono(UVec2::new(400, 200));
        h.frame(|ui| {
            ColorField::new(at).id(id).size((200.0, 100.0)).show(ui);
        });
        assert_eq!(handle(&h), Rect::new(50.0, 25.0, 0.0, 0.0));
    }

    /// The handle follows the press for an app that takes the commits alone, from the frame of the
    /// press to the release, though the app still holds the start. Disabled under the press, the
    /// area shows the app's value again.
    #[test]
    fn a_handle_follows_a_press_the_app_has_not_taken() {
        let id = WidgetId::from_hash("value-area");
        let start = ColorCoords::default()
            .with_saturation(0.25)
            .with_value(0.75);
        for cut in [false, true] {
            let mut h = harness_kit::acting(UVec2::new(200, 100));
            let mut value = start;
            let mut frame = |h: &mut Harness<Edit<ColorCoords>>, disabled: bool| {
                Given::deferred(h, &mut value, |ui, &coords| {
                    let field = ColorField::new(coords).id(id).size((200.0, 100.0));
                    let response = field.disabled(disabled).show(ui);
                    response.on_event(ui, |edit| edit);
                });
                let at = h.layout_rect(id.with("handle")).expect("a handle").min;
                (at, value)
            };
            let at_start = Vec2::new(50.0, 25.0);
            assert_eq!(frame(&mut h, false), (at_start, start));
            let (pressed, dragged) = (Vec2::new(100.0, 50.0), Vec2::new(150.0, 75.0));
            h.press(pressed, PointerButton::Left);
            assert_eq!(frame(&mut h, false), (pressed, start), "the press");
            h.drag_to(dragged);
            assert_eq!(frame(&mut h, false), (dragged, start), "a drag");
            if cut {
                assert_eq!(frame(&mut h, true), (at_start, start), "disabled");
            } else {
                h.release(PointerButton::Left);
                let taken = start.with_saturation(0.75).with_value(0.25);
                assert_eq!(frame(&mut h, false), (dragged, taken), "the release");
            }
        }
    }
}
