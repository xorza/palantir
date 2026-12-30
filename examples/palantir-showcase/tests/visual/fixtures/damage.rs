//! DamageEngine visualization: a static scene rendered twice into one VisualRig (so
//! `DamageEngine.prev` carries over), the second with
//! `DebugOverlayConfig::dim_undamaged`. Magenta is the clear color of **both**
//! frames, so a pixel reads magenta only if the scene left it uncovered. A failing
//! test writes its second frame under `tests/visual/output/damage_<name>/`.

use palantir::Image;
use palantir::glam::{IVec2, UVec2, Vec2};
use palantir::internals::Ui;
use palantir::{
    Block, Button, Canvas, Chrome, Configure, DebugOverlayConfig, FramePaint, Panel, Rect, RgbaF32,
    SizeSpec, SrgbaU8,
};

use crate::fixtures;
use crate::goldens;
use crate::kept_on_failure::KeptOnFailure;
use crate::visual_rig::VisualRig;

const VIS_CLEAR: RgbaF32 = RgbaF32::srgb(1.0, 0.0, 1.0);

const DIM_UNDAMAGED: DebugOverlayConfig = DebugOverlayConfig {
    dim_undamaged: true,
    damage_rect: false,
    frame_stats: false,
};

const DAMAGE_RECT: DebugOverlayConfig = DebugOverlayConfig {
    dim_undamaged: false,
    damage_rect: true,
    frame_stats: false,
};

const fn is_magenta(SrgbaU8 { r, g, b, .. }: SrgbaU8) -> bool {
    r > 240 && g < 16 && b > 240
}

const fn is_red(SrgbaU8 { r, g, b, .. }: SrgbaU8) -> bool {
    r > 240 && g < 16 && b < 16
}

/// Pixels of `image` that read as [`VIS_CLEAR`], which no scene paints.
fn magenta_pixels(image: &Image) -> usize {
    image
        .texels()
        .iter()
        .filter(|&&texel| is_magenta(texel))
        .count()
}

/// Physical px of the damage overlay's border and gap at scale 1
/// (`DAMAGE_OVERLAY_BORDER_WIDTH`, `DAMAGE_OVERLAY_GAP`).
const BORDER: i32 = 2;
const GAP: i32 = 1;

/// A damage rect in physical pixels, `max` exclusive.
#[derive(Clone, Copy, Debug)]
struct PxRect {
    min: IVec2,
    max: IVec2,
}

impl PxRect {
    fn new(min: IVec2, size: IVec2) -> Self {
        Self {
            min,
            max: min + size,
        }
    }

    fn outline_covers(self, p: IVec2) -> bool {
        let outer_min = self.min - GAP;
        let outer_max = self.max + GAP;
        let inside = p.cmpge(outer_min).all() && p.cmplt(outer_max).all();
        let interior = p.cmpge(outer_min + BORDER).all() && p.cmplt(outer_max - BORDER).all();
        inside && !interior
    }
}

fn assert_outlines_exactly(image: &Image, damage: &[PxRect]) {
    for (UVec2 { x, y }, p) in image.enumerate_texels() {
        let (x, y) = (x as i32, y as i32);
        let expected = damage
            .iter()
            .any(|rect| rect.outline_covers(IVec2::new(x, y)));
        assert_eq!(
            is_red(p),
            expected,
            "pixel ({x}, {y}) {p:?}: outline of {damage:?} expected {expected}",
        );
    }
}

/// The rect the red pixels bracket, for a damage rect the fixture cannot derive.
fn outlined_rect(image: &Image) -> PxRect {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for (UVec2 { x, y }, p) in image.enumerate_texels() {
        if is_red(p) {
            let (x, y) = (x as i32, y as i32);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    assert!(x0 <= x1, "no red pixel at all: the overlay drew nothing");
    PxRect {
        min: IVec2::new(x0, y0) + GAP,
        max: IVec2::new(x1, y1) + 1 - GAP,
    }
}

fn button_scene(id_salt: &'static str, label: &'static str) -> impl FnMut(&mut Ui) + Copy {
    move |ui: &mut Ui| {
        Panel::vstack()
            .auto_id()
            .padding(12.0)
            .gap(8.0)
            .size(SizeSpec::FILL)
            .chrome(Chrome::new(RgbaF32::srgb(0.15, 0.15, 0.18)))
            .show(ui, |ui| {
                Button::new().id_salt(id_salt).label(label).show(ui);
            });
    }
}

const TOP_LEFT: RgbaF32 = RgbaF32::srgb(0.2, 0.7, 0.4);
const BOTTOM_RIGHT: RgbaF32 = RgbaF32::srgb(0.7, 0.3, 0.2);

/// Two 20 px blocks in opposite corners, whose ids change with `salt`.
fn corner_pair_scene(salt: &'static str) -> impl FnMut(&mut Ui) + Copy {
    move |ui: &mut Ui| {
        Canvas::new()
            .auto_id()
            .size(SizeSpec::FILL)
            .chrome(Chrome::new(RgbaF32::srgb(0.15, 0.15, 0.18)))
            .show(ui, |ui, canvas| {
                canvas.at(ui, Vec2::new(0.0, 0.0), |ui| {
                    Block::new()
                        .id_salt(("tl", salt))
                        .size(20.0)
                        .chrome(Chrome::new(TOP_LEFT))
                        .show(ui)
                });
                canvas.at(ui, Vec2::new(180.0, 180.0), |ui| {
                    Block::new()
                        .id_salt(("br", salt))
                        .size(20.0)
                        .chrome(Chrome::new(BOTTOM_RIGHT))
                        .show(ui)
                });
            });
    }
}

/// Two identical frames of a static scene: frame 2's diff is empty, so the renderer
/// gets no plan and the target must read back as frame 1. Zero magenta shows the
/// scene covered every pixel.
#[test]
fn static_scene_repeats_clean() {
    let mut h = VisualRig::new(UVec2::new(160, 96));
    let scene = button_scene("hi", "hello");

    let f1 = h.clear(VIS_CLEAR).frame(scene).image;
    let repeat = h.overlay(DIM_UNDAMAGED).frame(scene);
    assert_eq!(repeat.paint, FramePaint::Skip);
    let f2 = repeat.image;
    let _kept = KeptOnFailure::new("damage_static_scene_repeats_clean", &f2);

    assert_eq!(
        magenta_pixels(&f2),
        0,
        "the scene covers the surface, so no pixel may read as the clear color",
    );
    goldens::assert_same("damage_static_repeat", &f2, &f1);
}

/// A button label flips from "a" to "b": the damage stays the button's rect, so the
/// frame repaints partially (target loaded, not cleared).
#[test]
fn single_button_change_repaints_partially() {
    let mut h = VisualRig::new(UVec2::new(160, 96));

    h.clear(VIS_CLEAR).frame(button_scene("b", "a"));
    let changed = h.overlay(DIM_UNDAMAGED).frame(button_scene("b", "b"));
    assert_eq!(changed.paint, FramePaint::Partial);
    let f2 = changed.image;
    let _kept = KeptOnFailure::new("damage_single_button_change_repaints_partially", &f2);

    assert_eq!(
        magenta_pixels(&f2),
        0,
        "a partial frame loads the target, so nothing reads as the clear color",
    );
}

/// Smoke pin: `DebugOverlayConfig::damage_rect` puts red border pixels on the
/// swapchain; no other test exercises the post-copy pass.
#[test]
fn damage_rect_overlay_strokes_dirty_region() {
    let mut h = VisualRig::new(UVec2::new(160, 96));
    h.frame(button_scene("c", "a"));
    let f2 = h.overlay(DAMAGE_RECT).frame(button_scene("c", "b")).image;
    let _kept = KeptOnFailure::new("damage_rect_overlay_strokes_dirty_region", &f2);

    // The label width sets the damage rect's size, so read it back; its corner is
    // the 12 px padding.
    let damage = outlined_rect(&f2);
    assert_eq!(
        damage.min,
        IVec2::splat(12),
        "the button sits at the padding"
    );
    assert_outlines_exactly(&f2, &[damage]);
}

/// The workload multi-rect damage exists for: two tiny corner blocks change in a
/// static canvas. A single union rect would span the canvas and escalate to
/// `Damage::Full`; multiple rects stay disjoint, each scissored to its own pass.
/// With `dim_undamaged` the center reads as frame 1 darkened, never the clear
/// color, and each corner reads its block's fill.
#[test]
fn corner_pair_change_keeps_center_unpainted() {
    let mut h = VisualRig::new(UVec2::new(200, 200));
    let f1 = h.clear(VIS_CLEAR).frame(corner_pair_scene("a")).image;
    let f2 = h.overlay(DIM_UNDAMAGED).frame(corner_pair_scene("b")).image;
    let _kept = KeptOnFailure::new("damage_corner_pair_change_keeps_center_unpainted", &f2);

    let center = Rect::new(50.0, 50.0, 100.0, 100.0);
    let (before, after) = (goldens::crop(&f1, center), goldens::crop(&f2, center));
    let brightness = |image: &Image| -> u64 {
        image
            .texels()
            .iter()
            .map(|texel| u64::from(texel.r) + u64::from(texel.g) + u64::from(texel.b))
            .sum()
    };
    assert_eq!(
        magenta_pixels(&after),
        0,
        "the center 100×100 must be free of magenta — dim_undamaged no longer fires \
         LoadOp::Clear, only a translucent dim pass",
    );
    assert!(
        brightness(&after) < brightness(&before),
        "the dim pre-pass darkens the center",
    );

    // Each corner is a damaged pass of its own, repainted in full: a later
    // pass's clear would wipe the other's paint.
    for (x, y, fill) in [(5, 5, TOP_LEFT), (195, 195, BOTTOM_RIGHT)] {
        let fill = fill.to_srgba8();
        fixtures::assert_px(
            f2.texel(UVec2::new(x, y)),
            fill,
            format_args!("({x}, {y}) is its corner block's fill"),
        );
    }
}

/// With `damage_rect` and a multi-rect region the overlay strokes *each* damage
/// rect: red in both corners, none in the center.
#[test]
fn corner_pair_overlay_strokes_each_rect() {
    let mut h = VisualRig::new(UVec2::new(200, 200));
    h.frame(corner_pair_scene("a"));
    let f2 = h.overlay(DAMAGE_RECT).frame(corner_pair_scene("b")).image;
    let _kept = KeptOnFailure::new("damage_corner_pair_overlay_strokes_each_rect", &f2);

    // Each 20 px corner block is its own damage rect; the top-left outline hangs a
    // pixel off the surface.
    assert_outlines_exactly(
        &f2,
        &[
            PxRect::new(IVec2::ZERO, IVec2::splat(20)),
            PxRect::new(IVec2::splat(180), IVec2::splat(20)),
        ],
    );
}

/// Regression for the blinking-caret bug: a damage rect thinner than twice the
/// overlay gap (a 2px sliver) must still get an outline; the overlay *outsets* the
/// rect, and an inset would collapse it.
#[test]
fn damage_rect_overlay_outlines_thin_sliver() {
    let mut h = VisualRig::new(UVec2::new(120, 80));
    let sliver = |on: bool| {
        move |ui: &mut Ui| {
            Canvas::new()
                .auto_id()
                .size(SizeSpec::FILL)
                .chrome(Chrome::new(RgbaF32::srgb(0.12, 0.12, 0.15)))
                .show(ui, |ui, canvas| {
                    canvas.at(ui, Vec2::new(60.0, 20.0), |ui| {
                        Block::new()
                            .id_salt("sliver")
                            .size((2.0, 40.0))
                            .chrome(Chrome::new(if on {
                                RgbaF32::srgb(0.9, 0.5, 0.2)
                            } else {
                                RgbaF32::srgb(0.2, 0.3, 0.7)
                            }))
                            .show(ui)
                    });
                });
        }
    };

    h.frame(sliver(false));
    let f2 = h.overlay(DAMAGE_RECT).frame(sliver(true)).image;
    let _kept = KeptOnFailure::new("damage_rect_overlay_outlines_thin_sliver", &f2);

    assert_outlines_exactly(&f2, &[PxRect::new(IVec2::new(60, 20), IVec2::new(2, 40))]);
}
