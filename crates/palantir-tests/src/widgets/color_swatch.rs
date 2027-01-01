//! The corners of the two draws of a chip whose public record leaves them out.

use glam::{UVec2, Vec2};
use palantir_core::internals::{BoxOutline, ClosedGeometry, Ui};
use palantir_core::parts::{PlacedBox, PlacedClosed, ShapeRecord};
use palantir_core::{
    AnimationSpec, ColorScheme, Configure, Corners, EffectName, Layer, PointerButton, PressEffect,
    Rect, RgbaF32, WidgetId,
};
use palantir_host::Harness;
use palantir_render::internals::PaintCall;
use palantir_widgets::{ColorPickerTheme, ColorSwatch, Theme};
use std::time::Duration;

const CHIP: WidgetId = WidgetId::named("chip");

/// The stock picker's theme, its chips rounded by `corners`.
fn rounded(corners: Corners) -> ColorPickerTheme {
    let mut style = Theme::stock(ColorScheme::Dark).widgets.color_picker;
    for look in style.chip.unselected.each_mut() {
        look.chrome.corners = corners;
    }
    style
}

/// The checker behind a translucent color, its ground and its squares, rounds with the chip.
#[test]
fn a_checker_rounds_with_its_chip() {
    let corners = Corners::all(6.0);
    let style = rounded(corners);
    let mut h = Harness::mono(UVec2::new(100, 100));
    h.frame(|ui| {
        let chip = ColorSwatch::new(RgbaF32::WHITE.with_alpha(0.5)).id(CHIP);
        chip.style(&style).show(ui);
    });
    let shapes = &h.ui().tree(Layer::Main).shapes;
    let outlines = shapes.iter().map(|shape| match shape {
        ShapeRecord::Closed {
            geometry: ClosedGeometry::Box(geometry),
            ..
        } => geometry.outline,
        other => panic!("a chip draws boxes alone: {other:?}"),
    });
    assert_eq!(
        outlines.collect::<Vec<_>>(),
        [BoxOutline::Rect(corners); 3],
        "the ground, the squares and the color"
    );
}

/// A press effect runs inside the chip's corners.
#[test]
fn a_press_effect_rounds_with_its_chip() {
    let corners = Corners::all(6.0);
    let mut style = rounded(corners);
    style.chip.defaults.transition = AnimationSpec::SNAP;
    style.chip.defaults.press = Some(PressEffect {
        effect: EffectName::RIPPLE,
        color: RgbaF32::WHITE,
        highlight: RgbaF32::WHITE,
        enter: Duration::from_millis(225),
        exit: Duration::from_millis(150),
    });
    let mut h = Harness::mono(UVec2::new(100, 100));
    let record = |ui: &mut Ui| {
        let chip = ColorSwatch::new(RgbaF32::WHITE).id(CHIP);
        chip.style(&style).size((80.0, 30.0)).show(ui);
    };
    h.prime(2, record);
    h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
    h.frame(record);
    let paint = h.encode_paint();
    let Some(PaintCall::Effect(effect, _)) = paint.calls.last() else {
        panic!("the effect is drawn last");
    };
    let rect = Rect::new(0.0, 0.0, 80.0, 30.0);
    assert_eq!(
        effect.geometry,
        PlacedClosed::Box(PlacedBox { rect, corners })
    );
}
