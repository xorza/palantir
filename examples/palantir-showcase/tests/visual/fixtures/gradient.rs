//! Gradients end to end: an overflowing LUT atlas, LUT sampling, a shape's
//! gradient fill, and the showcase gradients page, whose tiles pin the linear,
//! radial and conic shader paths on chrome.

use palantir::glam::UVec2;
use palantir::{
    ColorScheme, Configure, Gradient, Panel, Rect, RgbaF32, Shape, SizeSpec, SrgbaU8, Stop,
};
use palantir_showcase::internals::PageScene;
use palantir_showcase2::Page;
use palantir_showcase2::internals::PageScene as TourScene;

use crate::fixtures;
use crate::fixtures::SRGB_ROUND_TRIP;
use crate::golden_name::GoldenName;
use crate::visual_rig::{FIXTURE_PALETTE, VisualRig};

/// More distinct gradients than the 256 soft rows a table holds before it evicts, all in one frame.
const COLS: u32 = 20;

const ROWS: u32 = 16;

const SWATCHES: u32 = COLS * ROWS;

const SWATCH: u32 = 8;

const VIEWPORT: UVec2 = UVec2::new(COLS * SWATCH, ROWS * SWATCH);

/// Stop color for swatch `i`, in linear light as `byte / 255`, spread wide
/// enough that a wrong LUT row can't pass as rounding.
fn swatch_color(i: u32) -> RgbaF32 {
    let linear = |byte: u32| byte as f32 / 255.0;
    RgbaF32::new(
        linear(40 + (i % COLS) * 10),
        linear(40 + (i / COLS) * 12),
        linear(200),
        1.0,
    )
}

/// 320 gradients in one frame force the atlas to grow, the backend to resize its LUT, and the
/// shaders to read the new height via `textureDimensions`.
///
/// Each swatch's two stops share one color, so a wrong LUT row shows as a neighboring swatch's
/// color. Every pixel of every swatch is asserted (a permuted row assignment would still satisfy
/// mutual distinctness), and the swatches sit on whole pixels, so none is partly covered.
#[test]
fn overflowing_gradient_atlas_paints_every_swatch() {
    let image = VisualRig::new(VIEWPORT)
        .clear(RgbaF32::BLACK)
        .frame(|ui| {
            fixtures::canvas(ui, |canvas| {
                for i in 0..SWATCHES {
                    let color = swatch_color(i);
                    let rect = Rect::new(
                        ((i % COLS) * SWATCH) as f32,
                        ((i / COLS) * SWATCH) as f32,
                        SWATCH as f32,
                        SWATCH as f32,
                    );
                    canvas
                        .ui()
                        .add_shape(Shape::rect().at(rect), Gradient::horizontal([color, color]));
                }
            });
        })
        .image;
    for (UVec2 { x, y }, pixel) in image.enumerate_texels() {
        let i = y / SWATCH * COLS + x / SWATCH;
        let want = swatch_color(i).to_srgba8();
        // The LUT is `f16`, finer than an sRGB step, so only encode rounding
        // remains; swatches are at least 5 sRGB units apart.
        fixtures::assert_px(pixel, want, format_args!("swatch {i} at ({x}, {y})"));
    }
}

/// The LUT is sampled at texel centers: parameter `t` reads the point
/// `t * 255` between them.
///
/// A hard stop at 0.25 is stored at 64/255. Pixel 258 of 1024 sits at
/// `t = 258.5 / 1024`, `255 * t - 64 = 0.373` of the way to blue: red 0.627
/// and blue 0.373 linear, sRGB 207 and 163.
#[test]
fn a_gradient_samples_its_lut_at_texel_centers() {
    let red = RgbaF32::new(1.0, 0.0, 0.0, 1.0);
    let blue = RgbaF32::new(0.0, 0.0, 1.0, 1.0);
    let mut h = VisualRig::new(UVec2::new(1024, 16));
    let image = h
        .clear(RgbaF32::BLACK)
        .frame(|ui| {
            fixtures::canvas(ui, |canvas| {
                canvas.ui().add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 1024.0, 16.0)),
                    Gradient::horizontal([Stop::new(0.25, red), Stop::new(0.25, blue)]),
                );
            });
        })
        .image;
    let SrgbaU8 { r, g, b, .. } = image.texel(UVec2::new(258, 8));
    assert!(
        r.abs_diff(207) <= SRGB_ROUND_TRIP && g == 0 && b.abs_diff(163) <= SRGB_ROUND_TRIP,
        "pixel 258 is {r}, {g}, {b}; texel centers put it at 207, 0, 163",
    );
}

#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn showcase_gradients_page_matches_golden() {
    let size = UVec2::new(560, 1180);
    GoldenName::ShowcaseGradientsPage.assert_page(
        size,
        0,
        |_| {},
        |assets| {
            let page = PageScene::new("Gradients", ColorScheme::Dark, FIXTURE_PALETTE, assets);
            move |ui| page.record(ui)
        },
    );
}

/// The second tour's page, its stage beside its knobs and its code.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn showcase2_gradients_page_matches_golden() {
    let size = UVec2::new(900, 720);
    GoldenName::Showcase2GradientsPage.assert_page(
        size,
        2,
        |_| {},
        |assets| {
            let page = TourScene::new(Page::Gradients, ColorScheme::Dark, FIXTURE_PALETTE, assets);
            move |ui| page.record(ui)
        },
    );
}

/// A rounded rect with a linear-gradient fill paints correctly.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn add_shape_rounded_rect_linear_gradient_matches_golden() {
    GoldenName::AddShapeRoundedRectLinearGradient.assert_scene(UVec2::new(220, 140), |ui| {
        Panel::vstack()
            .auto_id()
            .padding(20.0)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::rect()
                        .at(Rect::new(0.0, 0.0, 180.0, 100.0))
                        .corners(12.0),
                    Gradient::horizontal([RgbaF32::hex(0xff5e44), RgbaF32::hex(0xfacc15)]),
                );
            });
    });
}
