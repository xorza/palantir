use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::ColorModel;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::paint::image::Image;
use crate::ui::edit::Edit;
use crate::widget_core::configure::Configure;
use crate::widgets::color_strip::{AlphaBar, ColorStrip, HueBar};
use crate::widgets::value_area::AreaValue;

const BAR: UVec2 = UVec2::new(208, 14);

fn harness<T: 'static>() -> Harness<Edit<T>> {
    Harness::acting(BAR)
}

/// A frame of an app that takes each hue the bar gives.
fn hue_frame(h: &mut Harness<Edit<ColorCoords>>, id: WidgetId, coords: &mut ColorCoords) {
    h.frame_live(coords, |ui, &coords| {
        ColorStrip::hue(coords)
            .id(id)
            .show(ui)
            .on_event(ui, |edit| *edit);
    });
}

/// A frame of an app that takes each opacity the bar gives.
fn alpha_frame(h: &mut Harness<Edit<RgbaF32>>, id: WidgetId, color: &mut RgbaF32) {
    h.frame_live(color, |ui, &color| {
        ColorStrip::alpha(color)
            .id(id)
            .show(ui)
            .on_event(ui, |edit| *edit);
    });
}

/// The bar writes only its own axis; an alpha bar that wrote the color would undo picks.
#[test]
fn the_alpha_bar_writes_only_alpha() {
    let id = WidgetId::from_hash("strip-alpha-writes");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x4cd3ff).with_alpha(1.0);
    let before = color;
    alpha_frame(&mut h, id, &mut color);
    h.press(Vec2::new(52.0, 7.0), PointerButton::Left);
    alpha_frame(&mut h, id, &mut color);
    assert_eq!(color.a, 0.25, "a quarter along the bar");
    assert_eq!((color.r, color.g, color.b), (before.r, before.g, before.b));
}

#[test]
fn the_hue_bar_writes_only_the_hue() {
    let id = WidgetId::from_hash("strip-hue-writes");
    let mut h = harness();
    let mut coords = ColorCoords::from_color(RgbaF32::hex(0x4cd3ff), ColorModel::Okhsv, 0.0);
    let (saturation, value) = (coords.saturation(), coords.value());
    hue_frame(&mut h, id, &mut coords);
    h.press(Vec2::new(156.0, 7.0), PointerButton::Left);
    hue_frame(&mut h, id, &mut coords);
    assert_eq!(coords.hue(), 0.75, "three quarters along the bar");
    assert_eq!(coords.saturation(), saturation);
    assert_eq!(coords.value(), value);
    assert_eq!(coords.model(), ColorModel::Okhsv);
}

/// The alpha bar's texture keeps straight alpha for the GPU to composite over the checker.
#[test]
fn the_alpha_texture_is_the_color_at_every_alpha() {
    let color = RgbaF32::hex(0x4cd3ff);
    let want = color.to_srgba8();
    let mut image = Image::blank(UVec2::new(4, 2));
    AlphaBar::fill(color, &mut image);
    let texels = image.texels();
    for texel in texels {
        assert_eq!(
            (texel.r, texel.g, texel.b),
            (want.r, want.g, want.b),
            "color held"
        );
    }
    let alphas: Vec<u8> = texels.iter().take(4).map(|t| t.a).collect();
    assert_eq!(alphas, vec![32, 96, 159, 223]);
}

#[test]
fn every_row_of_a_bar_is_the_first_row() {
    let size = UVec2::new(6, 3);
    let mut image = Image::blank(size);
    HueBar::fill(ColorModel::Okhsv, &mut image);
    let texels = image.texels();
    let row = size.x as usize;
    assert_eq!(texels.len(), row * size.y as usize);
    assert_eq!(&texels[..row], &texels[row..row * 2]);
    assert_eq!(&texels[..row], &texels[row * 2..]);
}

/// The hue ramp is each hue's most saturated color, sRGB-encoded; the texture must match Okhsv's bytes at hue 0.5.
#[test]
fn the_hue_texture_follows_the_model() {
    for model in ColorModel::ALL {
        let size = UVec2::new(8, 1);
        let mut image = Image::blank(size);
        HueBar::fill(model, &mut image);
        let texels = image.texels();
        for col in 0..size.x {
            let hue = (col as f32 + 0.5) / size.x as f32;
            let want = model.slice(hue).color(1.0, 1.0).to_srgba8();
            assert_eq!(texels[col as usize], want, "{model:?} at hue {hue}");
        }
    }
}

/// The hue bar's right end is hue 1, not 0: a drag past the edge and End store 1, Home 0; steps past either end wrap.
#[test]
fn the_hue_bar_keeps_both_ends() {
    use crate::primitives::input::keyboard::key::Key;

    let id = WidgetId::from_hash("strip-hue-ends");
    let mut h = harness();
    let mut coords = ColorCoords::from_color(RgbaF32::hex(0x4cd3ff), ColorModel::Okhsv, 0.0);
    hue_frame(&mut h, id, &mut coords);
    h.press(Vec2::new(BAR.x as f32 - 8.0, 7.0), PointerButton::Left);
    hue_frame(&mut h, id, &mut coords);
    h.drag_to(Vec2::new(BAR.x as f32 + 40.0, 7.0));
    hue_frame(&mut h, id, &mut coords);
    h.release(PointerButton::Left);
    hue_frame(&mut h, id, &mut coords);
    assert_eq!(coords.hue(), 1.0, "past the right edge");

    h.ui_mut().set_focus(id);
    for (key, hue) in [(Key::Home, 0.0), (Key::End, 1.0)] {
        h.key(key);
        hue_frame(&mut h, id, &mut coords);
        assert_eq!(coords.hue(), hue, "{key:?}");
    }
    h.key(Key::ArrowRight);
    hue_frame(&mut h, id, &mut coords);
    assert_eq!(
        coords.hue(),
        (1.0f32 + 0.005).rem_euclid(1.0),
        "a step wraps"
    );
    h.key(Key::PageDown);
    hue_frame(&mut h, id, &mut coords);
    let paged = (1.0f32 + 0.005).rem_euclid(1.0) - 0.1;
    assert_eq!(coords.hue(), paged.rem_euclid(1.0), "so does a page");
}

/// Page Up and Down step an alpha bar by 0.1, and Up and Down by 0.005, as a slider's keys do,
/// clamping at the ends.
#[test]
fn page_and_arrow_keys_step_the_alpha_bar() {
    use crate::primitives::input::keyboard::key::Key;

    let id = WidgetId::from_hash("strip-alpha-page");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x4cd3ff).with_alpha(0.5);
    alpha_frame(&mut h, id, &mut color);
    h.ui_mut().set_focus(id);
    let steps = [
        (Key::PageUp, 0.5 + 0.1),
        (Key::PageDown, 0.5 + 0.1 - 0.1),
        (Key::End, 1.0),
        (Key::PageUp, 1.0),
        (Key::Home, 0.0),
        (Key::PageDown, 0.0),
        (Key::ArrowUp, 0.005),
        (Key::ArrowDown, 0.0),
    ];
    for (key, alpha) in steps {
        h.key(key);
        alpha_frame(&mut h, id, &mut color);
        assert_eq!(color.a, alpha, "{key:?}");
    }
}

/// The bar's texture and backdrop image live on its own id and leave with it.
#[test]
fn the_surface_leaves_with_the_bar() {
    use crate::widgets::color_surface::ColorSurface;

    let id = WidgetId::from_hash("leaving-bar");
    let coords = ColorCoords::default();
    let mut h = Harness::mono(BAR);
    h.frame(|ui| {
        ColorStrip::hue(coords).id(id).show(ui);
    });
    let surface = |h: &Harness| h.ui().state::<ColorSurface<ColorModel>>(id).is_some();
    assert!(surface(&h), "built while the bar records");
    h.frame(|_| {});
    assert!(!surface(&h), "swept with the bar");
}
