//! What a color field's texture is filled with, and what a change of its hue repaints.

use glam::{UVec2, Vec2};
use palantir_core::internals::Ui;
use palantir_core::parts::Damage;
use palantir_core::widget::TexelSurface;
use palantir_core::{ColorCoords, ColorModel, Configure, Image, PointerButton, RgbaF32, WidgetId};
use palantir_host::Harness;
use palantir_widgets::{ColorButton, ColorField, ColorPicker, Edit};

/// The texture of the field `id`.
fn surface<A: 'static>(h: &Harness<A>, id: WidgetId) -> &TexelSurface<(ColorModel, f32)> {
    h.state(id).expect("the field built its texture")
}

fn texels<A: 'static>(h: &Harness<A>, id: WidgetId) -> Option<UVec2> {
    surface(h, id).filled_image().map(Image::size)
}

#[test]
fn a_hue_change_repaints_the_whole_field() {
    let id = WidgetId::from_hash("field-repaint");
    let mut h = Harness::mono(UVec2::new(800, 600));
    let state = ColorCoords::default()
        .with_hue(0.3)
        .with_saturation(0.5)
        .with_value(0.5);
    h.prime(2, |ui| {
        ColorField::new(state).id(id).show(ui);
    });
    let report = h.frame_recorded(|ui| {
        ColorField::new(state.with_hue(0.9)).id(id).show(ui);
    });
    let field = h.rect(id).expect("the field was laid out");
    let Some(Damage::Partial(damage)) = report.damage else {
        panic!(
            "a hue change must damage part of the frame, got {:?}",
            report.damage
        );
    };
    let covered = damage.region.iter_rects().any(|r| {
        r.min.x <= field.min.x
            && r.min.y <= field.min.y
            && r.max().x >= field.max().x
            && r.max().y >= field.max().y
    });
    assert!(
        covered,
        "the field {field:?} is not inside the damage {damage:?}"
    );
}

/// The texture has the texels of the size the area takes in that same frame, one for each 4 px,
/// on its first frame and on one that resizes it.
#[test]
fn a_texture_fits_the_area_of_its_own_frame() {
    let id = WidgetId::from_hash("value-area");
    let mut h = Harness::mono(UVec2::new(400, 200));
    for (size, want) in [
        ((200.0, 100.0), UVec2::new(50, 25)),
        ((400.0, 200.0), UVec2::new(100, 50)),
        ((80.0, 40.0), UVec2::new(20, 10)),
    ] {
        let report = h.frame(|ui| {
            ColorField::new(ColorCoords::default())
                .id(id)
                .size(size)
                .show(ui);
        });
        assert!(!report.repaint_requested, "{size:?}");
        assert_eq!(texels(&h, id), Some(want), "{size:?}");
    }
}

/// A color button hands its picker's `texel_size` on to the field: one texel for each `n` px,
/// rounded up, 4 where the picker names none.
#[test]
fn a_buttons_picker_sets_the_texels_of_its_field() {
    type Set = fn(ColorPicker<'_>) -> ColorPicker<'_>;
    let id = WidgetId::from_hash("button-texels");
    let field = id.with("picker").with("field");
    let rows: [(Set, f32); 2] = [(|picker| picker, 4.0), (|picker| picker.texel_size(1), 1.0)];
    for (set, px) in rows {
        let mut h = Harness::mono(UVec2::new(420, 560));
        let show = |ui: &mut Ui| {
            let picker = set(ColorPicker::new(RgbaF32::hex(0x4cd3ff)));
            ColorButton::new(picker).id(id).show(ui);
        };
        h.frame(show);
        h.command(|commands| ColorButton::open(commands, id));
        h.frame(show);
        let size = h.rect(field).expect("the field").size;
        let want = (Vec2::new(size.w, size.h) / px).ceil().as_uvec2();
        assert_eq!(texels(&h, field), Some(want), "{px} px: field {size:?}");
    }
}

/// The field records before the hue bar, and a press on the bar fills it at the new hue in the same
/// frame, for an app that takes each color and one that waits for the commit.
#[test]
fn a_press_on_the_hue_fills_the_field_in_its_frame() {
    let id = WidgetId::from_hash("field-hue");
    for waits in [false, true] {
        let start = RgbaF32::hex(0x4cd3ff);
        let mut color = start;
        let mut h = Harness::acting(UVec2::new(320, 460));
        let mut frame = |h: &mut Harness<Edit<RgbaF32>>| {
            h.frame_over(
                &mut color,
                |(Edit::Changed(to) | Edit::Committed(to)), color| *color = *to,
                |ui, &color| {
                    let picker = ColorPicker::new(if waits { start } else { color });
                    picker.id(id).show(ui).on_event(ui, |edit| edit);
                },
            );
            let key = surface(h, id.with("field")).filled_key();
            key.expect("a filled texture").1
        };
        assert_ne!(frame(&mut h), 0.5, "premise");
        h.press(id.with("hue"), PointerButton::Left);
        assert_eq!(frame(&mut h), 0.5, "waits: {waits}");
    }
}
