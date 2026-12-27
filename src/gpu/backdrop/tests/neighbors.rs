//! Backdrops beside, inside and among other backdrops: a neighbor under a backdrop's reach, a
//! rounded clip around one, more stale backdrops than a partial frame holds, and results past the
//! atlas.

use glam::{UVec2, Vec2};

use crate::cascade::blur_plan::BlurPlan;
use crate::gpu::backdrop::tests::{
    Expect, Reference, SIZE, assert_blurred, assert_within_a_step, window,
};
use crate::gpu::test_gpu::headless_test_gpu;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::paint::Paint;
use crate::renderer::backdrop_captures::BackdropCaptures;
use crate::shape::Shape;
use crate::ui::frame_report::FramePaint;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;

/// Stripes of three colors and widths, one every 4 px, across a window `width` px wide, 48 high.
fn stripes(ui: &mut Ui, width: u32) {
    for i in 0..width / 4 {
        let color = match i % 3 {
            0 => RgbaF32::WHITE,
            1 => RgbaF32::srgb(1.0, 0.2, 0.0),
            _ => RgbaF32::srgb(0.0, 0.3, 1.0),
        };
        ui.add_shape(
            Shape::rect().at(Rect::new(i as f32 * 4.0, 0.0, 1.0 + (i % 3) as f32, 48.0)),
            color,
        );
    }
}

fn canvas(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::canvas()
        .id_salt("backdrop-neighbors")
        .size(SizeSpec::FILL)
        .show(ui, body);
}

const LEFT: Rect = Rect::new(4.0, 4.0, 24.0, 40.0);
/// Two px right of [`LEFT`], well inside σ 3's 12 px reach.
const RIGHT: Rect = Rect::new(30.0, 4.0, 30.0, 40.0);

/// Of two backdrops side by side, the second's reach covers the first, which was painted before
/// it: it shows the first's backdrop blurred, as the reference blurs a frame of the stripes and
/// the first backdrop alone, and the first is the same as in that frame, bit for bit.
#[test]
fn a_backdrop_beside_a_backdrop_shows_it_blurred() {
    let sigma = 3.0;
    let left = |ui: &mut Ui| {
        ui.add_shape(Shape::rect().at(LEFT), Material::blur(sigma));
    };
    let gpu = headless_test_gpu();
    let mut reference = Reference::new(&gpu, SIZE, RgbaF32::BLACK);
    let under = reference.paint(|ui: &mut Ui| {
        canvas(ui, |ui| {
            stripes(ui, 64);
            left(ui);
        });
    });
    let got = reference.paint(|ui: &mut Ui| {
        canvas(ui, |ui| {
            stripes(ui, 64);
            left(ui);
            ui.add_shape(Shape::rect().at(RIGHT), Material::blur(sigma));
        });
    });
    let at = |p: Vec2| {
        if RIGHT.contains(p) {
            Expect::Blurred
        } else {
            Expect::Same
        }
    };
    assert_blurred(&got, &under, BlurPlan::new(sigma), at, "beside");
}

/// Two backdrops apart past σ 1's 4 px reach share the main pass's break and blur in the same
/// passes, their scratch rows apart: each shows the stripes under it blurred, as the reference
/// blurs a frame of the stripes alone.
#[test]
fn backdrops_apart_blur_together() {
    let sigma = 1.0;
    let left = Rect::new(2.0, 4.0, 14.0, 40.0);
    let right = Rect::new(36.0, 6.0, 22.0, 30.0);
    let gpu = headless_test_gpu();
    let under = Reference::new(&gpu, SIZE, RgbaF32::BLACK)
        .paint(|ui: &mut Ui| canvas(ui, |ui| stripes(ui, 64)));
    let mut window = window(&gpu, SIZE, RgbaF32::BLACK);
    window.frame(&mut |ui: &mut Ui| {
        canvas(ui, |ui| {
            stripes(ui, 64);
            for rect in [left, right] {
                ui.add_shape(Shape::rect().at(rect), Material::blur(sigma));
            }
        });
    });
    assert_eq!(window.backdrop_blurs(), 2);
    let at = |p: Vec2| {
        if left.contains(p) || right.contains(p) {
            Expect::Blurred
        } else {
            Expect::Same
        }
    };
    assert_blurred(
        &window.read_back(),
        &under,
        BlurPlan::new(sigma),
        at,
        "apart",
    );
}

/// A backdrop inside a rounded clip blurs what lies under it inside the clip and leaves the rest:
/// the pass breaks at the backdrop, and the draws after the break carry the clip on. Away from
/// the corners and their coverage, the inside matches the reference blur, and outside the clip
/// the stripes are unchanged.
#[test]
fn a_backdrop_inside_a_rounded_clip_blurs_inside_it() {
    let sigma = 3.0;
    let clip = Rect::new(8.0, 6.0, 48.0, 36.0);
    let radius = 10.0;
    let gpu = headless_test_gpu();
    let mut reference = Reference::new(&gpu, SIZE, RgbaF32::BLACK);
    let under = reference.paint(|ui: &mut Ui| canvas(ui, |ui| stripes(ui, 64)));
    let got = reference.paint(|ui: &mut Ui| {
        canvas(ui, |ui| {
            stripes(ui, 64);
            Panel::zstack()
                .id_salt("backdrop-clipped")
                .at((clip.min.x, clip.min.y))
                .size((Sizing::fixed(clip.size.w), Sizing::fixed(clip.size.h)))
                .chrome(Chrome::rounded(RgbaF32::TRANSPARENT, Corners::all(radius)))
                .clip(ClipMode::Rounded)
                .show(ui, |ui| {
                    ui.add_shape(
                        Shape::rect().at(Rect::new(0.0, 0.0, 64.0, 48.0)),
                        Material::blur(sigma),
                    );
                });
        });
    });
    let inset = |x: f32, y: f32| {
        Rect::new(
            clip.min.x + x,
            clip.min.y + y,
            clip.size.w - 2.0 * x,
            clip.size.h - 2.0 * y,
        )
    };
    let (across, down) = (inset(radius, 1.0), inset(1.0, radius));
    let at = |p: Vec2| {
        if across.contains(p) || down.contains(p) {
            Expect::Blurred
        } else if clip.inflated(1.0).contains(p) {
            Expect::Either
        } else {
            Expect::Same
        }
    };
    assert_blurred(&got, &under, BlurPlan::new(sigma), at, "rounded clip");
}

/// Nine backdrops in a 3 × 3 grid, apart past σ 1's 4 px reach, each over a square of its own on
/// a kept window. A change under one or two captures them alone; under all nine, one more than a
/// partial frame holds, the frame paints whole. Each frame matches a whole repaint within one
/// 8-bit step.
#[test]
fn more_stale_backdrops_than_a_partial_frame_holds_paint_whole() {
    assert_eq!(BackdropCaptures::PARTIAL_CAP, 8);
    let size = UVec2::new(128, 96);
    let cell = |i: usize| Vec2::new(8.0 + 40.0 * (i % 3) as f32, 8.0 + 30.0 * (i / 3) as f32);
    let scene = |changed: usize| {
        move |ui: &mut Ui| {
            canvas(ui, |ui| {
                for i in 0..9 {
                    let at = cell(i);
                    let color = if i < changed {
                        RgbaF32::srgb(1.0, 0.2, 0.1)
                    } else {
                        RgbaF32::srgb(0.1, 0.3, 1.0)
                    };
                    ui.add_shape(
                        Shape::rect().at(Rect::new(at.x + 6.0, at.y + 4.0, 4.0, 4.0)),
                        color,
                    );
                }
                for i in 0..9 {
                    let at = cell(i);
                    ui.add_shape(
                        Shape::rect().at(Rect::new(at.x, at.y, 16.0, 12.0)),
                        Paint::from(RgbaF32::new(1.0, 1.0, 1.0, 0.2))
                            .with_material(Material::blur(1.0)),
                    );
                }
            });
        }
    };
    let gpu = headless_test_gpu();
    let mut window = window(&gpu, size, RgbaF32::BLACK);
    let mut reference = Reference::new(&gpu, size, RgbaF32::BLACK);
    for (changed, want) in [
        (0, (FramePaint::Full, 9)),
        (1, (FramePaint::Partial, 1)),
        (0, (FramePaint::Partial, 1)),
        (1, (FramePaint::Partial, 1)),
        (0, (FramePaint::Partial, 1)),
        (2, (FramePaint::Partial, 2)),
        (0, (FramePaint::Partial, 2)),
        (9, (FramePaint::Full, 9)),
    ] {
        let paint = window.frame(&mut scene(changed)).paint;
        let what = format!("{changed} changed");
        assert_eq!((paint, window.backdrop_blurs()), want, "{what}");
        assert_within_a_step(&window.read_back(), &reference.paint(scene(changed)), &what);
    }
}

/// A result past half of a 1024² page takes a scratch texture of its own, and the page and what it
/// holds stay as they are: a small backdrop keeps its result through the frame that adds a
/// backdrop 1060 px wide, on a window tall enough to stay a partial frame. Each frame matches a
/// whole repaint within one 8-bit step. A dot painted after the backdrops flips on the second
/// frame, which blurs nothing.
#[test]
fn a_result_past_half_a_page_leaves_the_rest_held() {
    let size = UVec2::new(1100, 200);
    let scene = |dot: bool, wide: bool| {
        move |ui: &mut Ui| {
            canvas(ui, |ui| {
                stripes(ui, 1100);
                ui.add_shape(
                    Shape::rect().at(Rect::new(4.0, 4.0, 16.0, 40.0)),
                    Material::blur(2.0),
                );
                if wide {
                    ui.add_shape(
                        Shape::rect().at(Rect::new(36.0, 4.0, 1060.0, 40.0)),
                        Material::blur(2.0),
                    );
                }
                let dot = if dot { RgbaF32::WHITE } else { RgbaF32::BLACK };
                ui.add_shape(Shape::rect().at(Rect::new(1096.0, 44.0, 2.0, 2.0)), dot);
            });
        }
    };
    let gpu = headless_test_gpu();
    let mut window = window(&gpu, size, RgbaF32::BLACK);
    let mut reference = Reference::new(&gpu, size, RgbaF32::BLACK);
    for (dot, wide, want, what) in [
        (false, false, (FramePaint::Full, 1), "first"),
        (true, false, (FramePaint::Partial, 0), "dot"),
        (true, true, (FramePaint::Partial, 1), "wide"),
    ] {
        let painted = window.frame(&mut scene(dot, wide)).paint;
        assert_eq!((painted, window.backdrop_blurs()), want, "{what}");
        let list = window.backdrop_list();
        assert_eq!(list.scratch().texels() > 0, wide, "{what}");
        assert_eq!(list.page(0).unwrap().edge(), 256, "{what}");
        assert_within_a_step(
            &window.read_back(),
            &reference.paint(scene(dot, wide)),
            what,
        );
    }
}

/// Results that together outgrow the first page of 256² double it to 512², which copies the ones
/// it holds: a small backdrop keeps its result, blurred on the first frame alone, through the frame
/// that adds two of 200 × 160 px, of which 256² holds one. Each frame matches a whole repaint
/// within one 8-bit step.
#[test]
fn results_that_outgrow_the_first_page_keep_the_ones_it_holds() {
    let size = UVec2::new(460, 400);
    let scene = |large: bool| {
        move |ui: &mut Ui| {
            canvas(ui, |ui| {
                stripes(ui, 460);
                ui.add_shape(
                    Shape::rect().at(Rect::new(4.0, 4.0, 16.0, 40.0)),
                    Material::blur(2.0),
                );
                if large {
                    for x in [36.0, 252.0] {
                        ui.add_shape(
                            Shape::rect().at(Rect::new(x, 4.0, 200.0, 160.0)),
                            Material::blur(2.0),
                        );
                    }
                }
            });
        }
    };
    let gpu = headless_test_gpu();
    let mut window = window(&gpu, size, RgbaF32::BLACK);
    let mut reference = Reference::new(&gpu, size, RgbaF32::BLACK);
    for (large, want, edge) in [
        (false, (FramePaint::Full, 1), 256),
        (true, (FramePaint::Partial, 2), 512),
    ] {
        let painted = window.frame(&mut scene(large)).paint;
        assert_eq!((painted, window.backdrop_blurs()), want, "{edge}");
        let list = window.backdrop_list();
        assert_eq!(list.page(0).unwrap().edge(), edge);
        assert_eq!(list.scratch().texels(), 0, "{edge}");
        let what = format!("a page of {edge}");
        assert_within_a_step(&window.read_back(), &reference.paint(scene(large)), &what);
    }
}
