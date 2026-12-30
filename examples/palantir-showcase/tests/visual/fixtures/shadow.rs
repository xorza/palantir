//! Pixel-level shadow fixtures.
use std::f64::consts::SQRT_2;

use palantir::Image;
use palantir::glam::{IVec2, UVec2, Vec2};
use palantir::internals::Ui;
use palantir::{
    Border, Canvas, CanvasScope, Chrome, ClipMode, Configure, Corners, FramePaint, PaintAnimation,
    PaintRepeat, Panel, Rect, RgbaF32, Shadow, ShadowKind, Shape, SrgbaU8,
};

use crate::fixtures;
use crate::goldens;
use crate::visual_rig::VisualRig;

const VIEWPORT: UVec2 = UVec2::new(220, 180);
const CLEAR: RgbaF32 = RgbaF32::WHITE;

/// The shadow color the probes' arithmetic assumes: over white it leaves
/// `1 − 0.85·coverage` linear ([`under_ink`]).
const INK: RgbaF32 = RgbaF32::srgba(0.0, 0.0, 0.0, 0.85);

/// One frame over `clear`, with `scene` on a full-surface canvas.
fn render(clear: RgbaF32, mut scene: impl FnMut(&mut CanvasScope<'_, Ui>)) -> Image {
    fixtures::render(VisualRig::new(VIEWPORT).clear(clear), &mut scene)
}

/// `shadow` of `source` over white.
fn render_shadow(source: Rect, corners: impl Into<Corners>, shadow: Shadow) -> Image {
    let corners = corners.into();
    render(CLEAR, |canvas| {
        canvas
            .ui()
            .add_shape(Shape::rect().at(source).corners(corners), shadow);
    })
}

/// The sRGB byte of gray `linear` in linear light.
const fn gray(linear: f64) -> u8 {
    let linear = linear as f32;
    RgbaF32::new(linear, linear, linear, 1.0).to_srgba8().r
}

/// The sRGB byte of white under [`INK`] at `coverage`.
fn under_ink(coverage: f64) -> u8 {
    gray(1.0 - 0.85 * coverage)
}

/// `image` with every pixel in each of `holes` set to the clear color, so
/// shadow shapes compare without their (clipped) sources.
fn without(image: &Image, holes: &[Rect]) -> Image {
    let mut out = image.clone();
    out.fill_with(|at| {
        let inside = holes.iter().any(|hole| {
            (hole.min.x as u32..hole.max().x as u32).contains(&at.x)
                && (hole.min.y as u32..hole.max().y as u32).contains(&at.y)
        });
        if inside {
            SrgbaU8::rgb(255, 255, 255)
        } else {
            image.texel(at)
        }
    });
    out
}

#[test]
fn shifted_drop_bbox_preserves_positive_and_negative_offset_pixels() {
    let source = Rect::new(64.0, 60.0, 72.0, 54.0);

    for offset in [Vec2::new(17.0, 13.0), Vec2::new(-19.0, -11.0)] {
        let moved = Rect {
            min: source.min + offset,
            size: source.size,
        };
        let shifted = render_shadow(
            source,
            11.0,
            Shadow::drop(INK, offset, 6.0).with_spread(4.0),
        );
        let reference = render_shadow(
            moved,
            11.0,
            Shadow::drop(INK, Vec2::ZERO, 6.0).with_spread(4.0),
        );
        let holes = [source, moved];
        let name = format!("shadow_offset_{}_{}", offset.x, offset.y);
        goldens::assert_same(
            &name,
            &without(&shifted, &holes),
            &without(&reference, &holes),
        );
    }
}

#[test]
fn inset_offset_matches_translated_zero_offset_pixels_inside_source() {
    let source = Rect::new(40.0, 35.0, 120.0, 100.0);
    let pixel_offset = IVec2::new(9, -7);
    let shifted = render_shadow(
        source,
        11.0,
        Shadow::inset(INK, pixel_offset.as_vec2(), 6.0).with_spread(8.0),
    );
    let reference = render_shadow(
        source,
        11.0,
        Shadow::inset(INK, Vec2::ZERO, 6.0).with_spread(8.0),
    );

    let region = Rect::new(60.0, 50.0, 85.0, 70.0);
    let unshifted = Rect {
        min: region.min - pixel_offset.as_vec2(),
        size: region.size,
    };
    goldens::assert_same(
        "shadow_inset_translated",
        &goldens::crop(&shifted, region),
        &goldens::crop(&reference, unshifted),
    );
}

/// A spread is the same shadow as a source grown or shrunk by it, radii moved
/// by the CSS spread rule: 11 px corners at spread −4 become `max(11 − 4, 0)
/// = 7`; an inset hole grown by 4 rounds at `11 + 4 = 15`.
#[test]
fn negative_spread_deflates_drop_and_inset_shadow_geometry() {
    let blur = 6.0;
    let spread = -4.0;

    let drop_source = Rect::new(64.0, 60.0, 72.0, 54.0);
    let drop = render_shadow(
        drop_source,
        11.0,
        Shadow::drop(INK, Vec2::ZERO, blur).with_spread(spread),
    );
    let deflated_source = drop_source.inflated(spread);
    let drop_reference = render_shadow(
        deflated_source,
        11.0 + spread,
        Shadow::drop(INK, Vec2::ZERO, blur),
    );
    let holes = [drop_source];
    let region = deflated_source.inflated(3.0 * blur);
    goldens::assert_same(
        "shadow_drop_negative_spread",
        &goldens::crop(&without(&drop, &holes), region),
        &goldens::crop(&without(&drop_reference, &holes), region),
    );

    let inset_source = Rect::new(40.0, 35.0, 120.0, 100.0);
    let inset = render_shadow(
        inset_source,
        11.0,
        Shadow::inset(INK, Vec2::ZERO, blur).with_spread(spread),
    );
    let inset_reference = render_shadow(
        inset_source.inflated(-spread),
        11.0 - spread,
        Shadow::inset(INK, Vec2::ZERO, blur),
    );
    let region = inset_source.inflated(-12.0);
    goldens::assert_same(
        "shadow_inset_negative_spread",
        &goldens::crop(&inset, region),
        &goldens::crop(&inset_reference, region),
    );
}

/// Drop shadows with no blur, so each edge is hard. The radius follows the
/// spread by the CSS rule, then fits the shadow box. Probes sit outside the
/// source, which clips its own shadow.
///
/// 40 px circle (corners 20) at (110, 90):
/// - spread +6: 52 px box, radius 26; the probe 27.6 px out on the diagonal is
///   past it (radius 20 would reach 6√2 + 20 = 28.5).
/// - spread −6, moved 45 px down: 28 px box at (110, 135), radius 14; the
///   probe 13.5 px straight down is inside.
///
/// A sharp 40 px box with spread +6 stays sharp: it fills (84.5, 64.5).
///
/// A 60×40 box at (80, 70) with only its top-left corner rounded, at 60: the
/// radius fits the box first (40), then spreads to 46 on the 72×52 shadow box
/// from (74, 64), centered at (120, 110). (88.5, 78.5) is 44.5 px out, inside;
/// (86.5, 76.5) is 47.4 px, past. Spread first gives 66, fit to 52, centered
/// at (126, 116), putting the first probe 53.0 px out.
#[test]
fn a_spread_moves_the_shadow_radius_by_the_css_rule() {
    let circle = Rect::new(90.0, 70.0, 40.0, 40.0);
    // 85 % black over white leaves 0.15 linear, which encodes to sRGB 107.
    let dark = |image: &Image, x: u32, y: u32| image.texel(UVec2::new(x, y)).r < 120;
    let clear = |image: &Image, x: u32, y: u32| image.texel(UVec2::new(x, y)).r > 245;

    let grown = render_shadow(
        circle,
        20.0,
        Shadow::drop(INK, Vec2::ZERO, 0.0).with_spread(6.0),
    );
    assert!(dark(&grown, 127, 107), "24.7 px out on the diagonal");
    assert!(clear(&grown, 129, 109), "27.6 px out on the diagonal");

    let shrunk = render_shadow(
        circle,
        20.0,
        Shadow::drop(INK, Vec2::new(0.0, 45.0), 0.0).with_spread(-6.0),
    );
    assert!(dark(&shrunk, 110, 148), "13.5 px below the center");
    assert!(clear(&shrunk, 110, 150), "15.5 px below the center");
    assert!(clear(&shrunk, 120, 145), "14.1 px out on the diagonal");

    let sharp = render_shadow(
        circle,
        0.0,
        Shadow::drop(INK, Vec2::ZERO, 0.0).with_spread(6.0),
    );
    assert!(dark(&sharp, 84, 64), "the sharp shadow's corner pixel");

    let overlapping = render_shadow(
        Rect::new(80.0, 70.0, 60.0, 40.0),
        Corners::new(60.0, 0.0, 0.0, 0.0),
        Shadow::drop(INK, Vec2::ZERO, 0.0).with_spread(6.0),
    );
    assert!(
        dark(&overlapping, 88, 78),
        "44.5 px from the fitted arc's center"
    );
    assert!(
        clear(&overlapping, 86, 76),
        "47.4 px from the fitted arc's center"
    );
}

/// An inset shadow on chrome paints over its opaque fill and inside its
/// border, as CSS `box-shadow: inset`: the same pixels as the shadow pushed
/// as a shape after chrome without it, on the 140×100 box less the 4 px
/// border, at radii `16 − 4 = 12`.
///
/// The probe 0.5 px inside the padding edge sees coverage Φ(0.5 / 4) = 0.55,
/// so 0.45 of the 0.6-alpha black lands: 0.787 linear × 0.73 = 0.575, sRGB 200.
#[test]
fn inset_chrome_shadow_paints_over_the_fill_inside_the_border() {
    let shadow = Shadow {
        color: RgbaF32::srgba(0.0, 0.0, 0.0, 0.6),
        offset: Vec2::ZERO,
        blur: 4.0,
        spread: 0.0,
        kind: ShadowKind::Inset,
    };
    let boxed = |on_chrome: bool| {
        render(CLEAR, |canvas| {
            canvas.at((40.0, 40.0), |ui| {
                Panel::zstack()
                    .id_salt("chrome")
                    .size((140.0, 100.0))
                    .chrome(
                        Chrome::rounded(RgbaF32::srgb(0.9, 0.9, 0.9), 16.0)
                            .with_border(Border::new(RgbaF32::srgb(0.1, 0.2, 0.6), 4.0))
                            .with_shadow(if on_chrome { shadow } else { Shadow::NONE }),
                    )
                    .show(ui, |ui| {
                        if !on_chrome {
                            ui.add_shape(
                                Shape::rect()
                                    .at(Rect::new(4.0, 4.0, 132.0, 92.0))
                                    .corners(12.0),
                                shadow,
                            );
                        }
                    })
            });
        })
    };
    let chrome = boxed(true);
    goldens::assert_same("shadow_inset_chrome", &chrome, &boxed(false));
    let red = |x: u32, y: u32| chrome.texel(UVec2::new(x, y)).r;
    assert!(red(110, 90) >= 228, "the middle is the bare fill");
    assert!(red(44, 90) < 215, "the padding edge is in shadow");
}

/// A drop shadow is clipped inside its casting box, as CSS clips an outer
/// `box-shadow`: under a 40 % fill, pixels 1 px or more inside the box equal
/// the fill alone. Bands stop a corner radius short of the ends. Below the
/// box the shadow still darkens.
#[test]
fn a_drop_shadow_is_clipped_inside_a_translucent_box() {
    let source = Rect::new(40.0, 40.0, 140.0, 100.0);
    let radius = 12.0;
    let fill = RgbaF32::srgba(0.2, 0.4, 0.9, 0.4);
    let shadow = Shadow::drop(RgbaF32::srgba(0.0, 0.0, 0.0, 0.6), Vec2::new(0.0, 6.0), 8.0);
    let cast = |shadow: Shadow, chrome: bool| {
        render(CLEAR, |canvas| {
            if chrome {
                canvas.at(source.min, |ui| {
                    Panel::zstack()
                        .id_salt("box")
                        .size(source.size)
                        .chrome(Chrome::rounded(fill, radius).with_shadow(shadow))
                        .show(ui, |_| {})
                });
            } else {
                let ui = canvas.ui();
                ui.add_shape(Shape::rect().at(source).corners(radius), shadow);
                ui.add_shape(Shape::rect().at(source).corners(radius), fill);
            }
        })
    };
    let bands = [
        Rect::new(41.0, 52.0, 138.0, 76.0),
        Rect::new(52.0, 41.0, 116.0, 98.0),
    ];
    for (label, chrome) in [("chrome", true), ("shape", false)] {
        let shadowed = cast(shadow, chrome);
        let bare = cast(Shadow::NONE, chrome);
        for (i, band) in bands.into_iter().enumerate() {
            let name = format!("shadow_clip_{label}_{i}");
            goldens::assert_same(
                &name,
                &goldens::crop(&shadowed, band),
                &goldens::crop(&bare, band),
            );
        }
        let below = |image: &Image| image.texel(UVec2::new(110, 145)).r;
        assert!(
            below(&shadowed) < below(&bare) - 20,
            "{label}: the shadow shows below the box",
        );
    }
}

/// `erf` to 1.5e-7 (Abramowitz & Stegun 7.1.26), in f64.
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let polynomial =
        ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736) * t
            + 0.254_829_592)
            * t;
    (1.0 - polynomial * (-x * x).exp()).copysign(x)
}

/// The Gaussian CDF averaged across a pixel's 1 px box, by 64 midpoint
/// samples.
fn pixel_cdf(u: f64, sigma: f64) -> f64 {
    const SAMPLES: u32 = 64;
    (0..SAMPLES)
        .map(|i| {
            let t = (f64::from(i) + 0.5) / f64::from(SAMPLES) - 0.5;
            0.5 + 0.5 * erf((u + t) / (sigma * SQRT_2))
        })
        .sum::<f64>()
        / f64::from(SAMPLES)
}

/// A rect with every corner rounded by `radius`, blurred by σ = `sigma`: the
/// reference a shadow's pixels are checked against.
#[derive(Clone, Copy, Debug)]
struct BlurredBox {
    rect: Rect,
    radius: f32,
    sigma: f64,
}

impl BlurredBox {
    /// Coverage at the pixel centered on `p`. Summed in 1/2000-of-height rows
    /// through `pixel_cdf`, weighted by the kernel's share on each row.
    fn coverage(self, p: Vec2) -> f64 {
        const ROWS: u32 = 2000;
        let Self {
            rect,
            radius,
            sigma,
        } = self;
        let (px, py) = (f64::from(p.x), f64::from(p.y));
        let (x0, y0) = (f64::from(rect.min.x), f64::from(rect.min.y));
        let (w, h, r) = (
            f64::from(rect.size.w),
            f64::from(rect.size.h),
            f64::from(radius),
        );
        let row = h / f64::from(ROWS);
        (0..ROWS)
            .map(|i| {
                let top = y0 + f64::from(i) * row;
                let mid = top + 0.5 * row;
                let from_edge = (mid - y0).min(y0 + h - mid);
                let inset = if from_edge < r {
                    r - (r * r - (r - from_edge).powi(2)).sqrt()
                } else {
                    0.0
                };
                let span =
                    pixel_cdf(x0 + w - inset - px, sigma) - pixel_cdf(x0 + inset - px, sigma);
                let weight = pixel_cdf(top + row - py, sigma) - pixel_cdf(top - py, sigma);
                span * weight
            })
            .sum()
    }
}

/// A blurred shadow is its box convolved with the Gaussian, checked per pixel
/// against the reference integral. 85 % black over white leaves
/// `1 − 0.85·coverage` linear. Tolerance is two 8-bit steps: one for target
/// rounding, one for the shader's corner slices (within 0.002 linear).
///
/// Probes where the box blur and an erf of its distance field part ways:
/// - outside a sharp corner (product of two edge falloffs, 0.25 on the
///   diagonal at the edge);
/// - outside a rounded one;
/// - in a 4 px box under σ = 8, spread to under 4 %;
/// - in a drop shadow that spread −8 shrinks to nothing;
/// - in an inset shadow whose hole spread 25 closes, shadow throughout.
#[test]
fn a_blurred_shadow_is_the_box_convolved_with_the_gaussian() {
    let probe = |image: &Image, x: u32, y: u32, want: f64, what: &str| {
        let got = image.texel(UVec2::new(x, y)).r;
        let want = under_ink(want);
        assert!(
            got.abs_diff(want) <= 2,
            "{what} at ({x}, {y}): got {got}, want {want}"
        );
    };
    let center = |x: u32, y: u32| Vec2::new(x as f32 + 0.5, y as f32 + 0.5);

    let sharp = Rect::new(40.0, 40.0, 60.0, 40.0);
    let image = render_shadow(sharp, 0.0, Shadow::drop(INK, Vec2::ZERO, 6.0));
    let reference = BlurredBox {
        rect: sharp,
        radius: 0.0,
        sigma: 6.0,
    };
    for (x, y) in [(39, 39), (33, 33), (30, 30), (70, 37), (36, 60)] {
        probe(&image, x, y, reference.coverage(center(x, y)), "sharp box");
    }
    assert!(
        (reference.coverage(Vec2::new(40.0, 40.0)) - 0.25).abs() < 1e-3,
        "the reference puts a quarter of the kernel on the corner",
    );

    let image = render_shadow(sharp, 12.0, Shadow::drop(INK, Vec2::ZERO, 6.0));
    let reference = BlurredBox {
        radius: 12.0,
        ..reference
    };
    for (x, y) in [(41, 41), (37, 37), (33, 33), (44, 38), (38, 44)] {
        probe(
            &image,
            x,
            y,
            reference.coverage(center(x, y)),
            "rounded box",
        );
    }

    let small = Rect::new(150.0, 20.0, 4.0, 4.0);
    let moved = Rect::new(150.0, 80.0, 4.0, 4.0);
    let image = render_shadow(small, 0.0, Shadow::drop(INK, Vec2::new(0.0, 60.0), 8.0));
    let reference = BlurredBox {
        rect: moved,
        radius: 0.0,
        sigma: 8.0,
    };
    for (x, y) in [(151, 81), (152, 82), (158, 82), (152, 90)] {
        let want = reference.coverage(center(x, y));
        assert!(want < 0.04, "the reference spreads the box thin");
        probe(&image, x, y, want, "small box");
    }

    let collapsed = Rect::new(150.0, 120.0, 10.0, 10.0);
    let image = render_shadow(
        collapsed,
        2.0,
        Shadow::drop(INK, Vec2::new(0.0, 30.0), 4.0).with_spread(-8.0),
    );
    for (x, y) in [(154, 154), (155, 155), (150, 150)] {
        probe(&image, x, y, 0.0, "collapsed drop shadow");
    }

    let closed = Rect::new(20.0, 110.0, 40.0, 40.0);
    let image = render_shadow(
        closed,
        6.0,
        Shadow::inset(INK, Vec2::ZERO, 4.0).with_spread(25.0),
    );
    for (x, y) in [(39, 129), (40, 130), (30, 140)] {
        probe(&image, x, y, 1.0, "closed inset hole");
    }
}

/// An inset shadow takes its source's own edge ramp: with its hole closed by
/// the spread it matches a fill of its color to one 8-bit level, partly
/// covered corner pixels included. The shadow measures its source at each
/// pixel center, and the fill interpolates the same distance across its
/// template's triangles, whose f32 rounding moves a faint edge a level.
#[test]
fn an_inset_shadow_shares_its_source_edge_ramp() {
    let source = Rect::new(40.5, 40.25, 100.0, 80.0);
    let filled = render(CLEAR, |canvas| {
        canvas
            .ui()
            .add_shape(Shape::rect().at(source).corners(14.0), INK);
    });
    let shadow = render_shadow(
        source,
        14.0,
        Shadow::inset(INK, Vec2::ZERO, 3.0).with_spread(60.0),
    );
    goldens::assert_within("shadow_inset_edge", &shadow, &filled, 1);
}

/// A drop shadow's quad holds every pixel its coverage reaches.
///
/// - A sharp shadow moved by (0.75, 50) from the source at x = 40 has edges at
///   40.75 and 100.75, so columns 40 and 100 are a quarter and three quarters
///   covered. 85 % black over white leaves `1 − 0.85·coverage` linear.
/// - A white glow over black, σ = 8, reaches its quad's edge at 4σ = 32 px
///   past the box (x = 192), under half an 8-bit step; at 3σ (x = 184) it is
///   about 4 steps up. One step near black is under 0.0002 linear, so probes
///   allow one.
#[test]
fn a_drop_shadow_quad_holds_its_edge_ramp_and_its_tail() {
    let image = render_shadow(
        Rect::new(40.0, 20.0, 60.0, 40.0),
        0.0,
        Shadow::drop(INK, Vec2::new(0.75, 50.0), 0.0),
    );
    for (x, coverage) in [(39, 0.0), (40, 0.25), (41, 1.0), (100, 0.75), (101, 0.0)] {
        let got = image.texel(UVec2::new(x, 90)).r;
        let want = under_ink(coverage);
        assert!(
            got.abs_diff(want) <= 1,
            "sharp shadow at ({x}, 90) is covered {coverage}: got {got}, want {want}",
        );
    }

    let source = Rect::new(60.0, 40.0, 100.0, 100.0);
    let image = render(RgbaF32::BLACK, |canvas| {
        let glow = Shadow::drop(RgbaF32::WHITE, Vec2::ZERO, 8.0);
        canvas.ui().add_shape(Shape::rect().at(source), glow);
    });
    let reference = BlurredBox {
        rect: source,
        radius: 0.0,
        sigma: 8.0,
    };
    assert!(
        gray(reference.coverage(Vec2::new(184.5, 90.5))) >= 3,
        "the tail past 3σ shows",
    );
    for x in 176..196 {
        let got = image.texel(UVec2::new(x, 90)).r;
        let want = gray(reference.coverage(Vec2::new(x as f32 + 0.5, 90.5)));
        assert!(
            got.abs_diff(want) <= 1,
            "glow at ({x}, 90): got {got}, want {want}",
        );
    }
}

/// A grid of shadows over the blurs and radii the corner cutout tables cover:
/// drop shadows in the top four rows, inset below. Under it, at σ = 16, two
/// shadows cross the viewport's edge. On-screen corners round 26 (the grid's
/// inset key); off-screen ones to keys nothing else uses: 12 (drop; right
/// corners' regions start at `905 − 12 − 64.5 = 828.5`, past x = 800) and 4
/// (inset; left corners' end at `−193 + 4 + 64.5 = −124.5`). Those get no
/// table, so `fs_shadow_tables` draws them with two corners it cuts nothing at.
fn cutout_grid(ui: &mut Ui) {
    fixtures::canvas(ui, |canvas| {
        for case in cutout_cases() {
            canvas.ui().add_shape(
                Shape::rect().at(case.source).corners(case.corners),
                case.shadow,
            );
        }
    });
}

/// One shadow of [`cutout_grid`] and the rounded box it falls from.
#[derive(Clone, Copy, Debug)]
struct CutoutCase {
    source: Rect,
    corners: Corners,
    shadow: Shadow,
}

/// The shadows [`cutout_grid`] draws.
fn cutout_cases() -> Vec<CutoutCase> {
    const BLURS: [f32; 4] = [0.5, 2.0, 6.0, 16.0];
    const RADII: [f32; 4] = [0.0, 4.0, 12.0, 30.0];
    const CELL: f32 = 200.0;
    let shadow = |inset: bool, blur: f32| Shadow {
        color: INK,
        offset: Vec2::new(3.0, 5.0),
        blur,
        spread: if inset { 4.0 } else { 2.0 },
        kind: if inset {
            ShadowKind::Inset
        } else {
            ShadowKind::Drop
        },
    };
    let mut cases = Vec::new();
    for (row, inset) in [false, true].into_iter().enumerate() {
        for (y, blur) in BLURS.into_iter().enumerate() {
            for (x, radius) in RADII.into_iter().enumerate() {
                let at = Vec2::new(x as f32, (row * BLURS.len() + y) as f32) * CELL;
                cases.push(CutoutCase {
                    source: Rect::new(at.x + 70.0, at.y + 70.0, 60.0, 60.0),
                    corners: Corners::all(radius),
                    shadow: shadow(inset, blur),
                });
            }
        }
    }
    cases.push(CutoutCase {
        source: Rect::new(600.0, 1680.0, 300.0, 60.0),
        corners: Corners::new(24.0, 10.0, 10.0, 24.0),
        shadow: shadow(false, 16.0),
    });
    cases.push(CutoutCase {
        source: Rect::new(-200.0, 1640.0, 300.0, 160.0),
        corners: Corners::new(8.0, 30.0, 30.0, 8.0),
        shadow: shadow(true, 16.0),
    });
    cases
}

impl CutoutCase {
    /// How many of the shadow's corner cutouts may reach `p`, at most. A cutout is nonzero within
    /// `reach` of its corner's `ρ`×`ρ` square (`corner_cutout`), `reach` being
    /// `ShadowGeometry::REACH_SIGMAS` (4) σ and the pixel box's half width (0.5). The spread moves
    /// the box's edges out (drop) or in (inset) and its radii with them, so the box grown by
    /// `|spread|` and each radius by `|spread|` hold every square either way.
    fn corners_reaching(&self, p: Vec2) -> u32 {
        let spread = self.shadow.spread.abs();
        let reach = 4.0 * self.shadow.blur + 0.5;
        let min = self.source.min + self.shadow.offset - Vec2::splat(spread);
        let max = self.source.max() + self.shadow.offset + Vec2::splat(spread);
        let [tl, tr, br, bl] = self.corners.to_array();
        // Each corner and the way into the box from it, `(tl, tr, br, bl)`.
        let corners = [
            (tl, min, Vec2::new(1.0, 1.0)),
            (tr, Vec2::new(max.x, min.y), Vec2::new(-1.0, 1.0)),
            (br, max, Vec2::new(-1.0, -1.0)),
            (bl, Vec2::new(min.x, max.y), Vec2::new(1.0, -1.0)),
        ];
        let reaching = corners.into_iter().filter(|&(radius, corner, inward)| {
            if radius <= 0.0 {
                return false;
            }
            let far = corner + inward * (radius + spread);
            let lo = corner.min(far) - Vec2::splat(reach);
            let hi = corner.max(far) + Vec2::splat(reach);
            p.cmpge(lo).all() && p.cmple(hi).all()
        });
        reaching.count() as u32
    }
}

/// What one corner's cutout may differ by between a table and the shaded form, in coverage: the
/// table's bilinear error (6e-4, `CUTOUT_TEXELS_PER_SIGMA`), its bake's nodes (3e-4,
/// `CUTOUT_BAKE_NODES`), its texels' 8-bit store (0.6 of a step, as `cutout_tables`'
/// tests hold it), and the shaded form's nodes (0.0011, `CUTOUT_NODES`).
const CUTOUT_ERROR: f32 = 6e-4 + 3e-4 + 0.6 / 255.0 + 1.1e-3;

/// The linear light an sRGB byte stood for before its store, which moves a value by up to 0.6
/// of a step, as `cutout_tables`' tests hold it.
fn stored_span(byte: u8) -> [f32; 2] {
    let decode = |level: f32| RgbaF32::srgb(level.clamp(0.0, 255.0) / 255.0, 0.0, 0.0).r;
    [decode(f32::from(byte) - 0.6), decode(f32::from(byte) + 0.6)]
}

/// Baked cutout tables match the shaded cutout within the cutouts' error budget: each corner
/// cutout reaching a pixel may move its coverage by [`CUTOUT_ERROR`], and the errors add where
/// several reach it, as at σ = 16, whose 64.5 px reach puts every pixel of a 60 px box in all
/// four corners' regions. Over white, [`INK`] turns a coverage error into `0.85` times it in
/// linear light, which the two bytes must hold between the spans they stand for, so a pixel no
/// cutout reaches holds to one level. Some pixel does round apart, proving the tables are in use.
/// Likewise for the two shadows past the viewport's edge.
#[test]
fn baked_cutout_tables_match_the_shaded_cutout() {
    let cases = cutout_cases();
    let reaching = |p: Vec2| -> u32 { cases.iter().map(|case| case.corners_reaching(p)).sum() };
    // Inset, σ = 16, radius 30: its box grown by the spread spans (669, 1471)–(733, 1535), each
    // corner's square 34 px and its reach 64.5, so the far corner's region starts at
    // `733 − 34 − 64.5 = 634.5`, left of the pixel at 684.5.
    assert_eq!(reaching(Vec2::new(684.5, 1478.5)), 4);
    // Drop, σ = 0.5, radius 4: its box spans (271, 73)–(335, 137), each square 6 px and its
    // reach 2.5, so the top-left region spans x and y up to 279.5 and 81.5.
    assert_eq!(reaching(Vec2::new(279.5, 81.5)), 1);
    assert_eq!(reaching(Vec2::new(279.6, 81.5)), 0);
    assert_eq!(reaching(Vec2::new(300.5, 105.5)), 0);
    // A square box has no cutout anywhere.
    assert_eq!(reaching(Vec2::new(73.5, 76.5)), 0);

    let size = UVec2::new(800, 1840);
    let mut baked = VisualRig::new(size);
    let mut shaded = VisualRig::new(size);
    shaded.host.disable_cutout_tables();
    let [baked, shaded] =
        [&mut baked, &mut shaded].map(|harness| harness.clear(CLEAR).frame(cutout_grid).image);
    assert_within_cutout_budget(&baked, &shaded, reaching);
}

/// Assert that `baked` differs from `shaded`, a shaded cutout's picture of the same scene, by no
/// more than the budget of the `reaching` corners of each pixel's center, and somewhere at all.
#[track_caller]
fn assert_within_cutout_budget(baked: &Image, shaded: &Image, reaching: impl Fn(Vec2) -> u32) {
    let size = baked.size();
    let mut differing = 0;
    let mut beyond = Vec::new();
    for (idx, (got, want)) in baked.as_srgba8().iter().zip(shaded.as_srgba8()).enumerate() {
        differing += usize::from(got != want);
        // Two bytes a level apart stand for spans that touch; only a wider move asks the budget.
        if got.abs_diff(*want) <= 1 {
            continue;
        }
        let texel = idx / 4;
        let at = UVec2::new(texel as u32 % size.x, texel as u32 / size.x);
        let [got_lo, got_hi] = stored_span(*got);
        let [want_lo, want_hi] = stored_span(*want);
        let gap = (got_lo - want_hi).max(want_lo - got_hi);
        let corners = reaching(at.as_vec2() + Vec2::splat(0.5));
        if idx % 4 == 3 || gap > 0.85 * CUTOUT_ERROR * corners as f32 {
            beyond.push(format!(
                "{at} channel {}: {got} against {want}, {corners} corners",
                idx % 4
            ));
        }
    }
    assert!(beyond.is_empty(), "past the budget: {beyond:?}");
    assert!(differing > 0, "no pixel read a table");
}

/// A quarter-turned shadow's corners take their tables, whole and where a repaint cuts it. Four
/// long boxes, 200 x 20 with radii 8 and σ 4, stand on end, which pay for one table
/// (`a_turned_shadow_is_tabled_in_its_own_frame`); then a marker over the first one's end moves,
/// and the frame repaints that end alone. Both frames hold to the shaded form within the budget of
/// two corners, as one end's two corners alone reach a pixel: the far end is 200 px away. The
/// repainted picture is the one a new window paints whole.
#[test]
fn a_quarter_turned_shadow_takes_its_tables() {
    let size = UVec2::new(260, 260);
    let scene = |marker: f32| {
        move |ui: &mut Ui| {
            fixtures::canvas(ui, |canvas| {
                for at in 0..4u32 {
                    canvas.at(Vec2::new(10.0 + 60.0 * at as f32, 10.0), |ui| {
                        Canvas::new()
                            .id_salt(("turned", at))
                            .size((60.0, 240.0))
                            .show(ui, |canvas| {
                                if let Some(shape) = canvas.ui().add_shape(
                                    Shape::rect()
                                        .at(Rect::new(-70.0, 110.0, 200.0, 20.0))
                                        .corners(8.0),
                                    Shadow::drop(INK, Vec2::ZERO, 4.0),
                                ) {
                                    // Held, so no damage of its own.
                                    shape.animate(
                                        PaintAnimation::turn(0.25, 0.25)
                                            .with_repeat(PaintRepeat::Held),
                                    );
                                }
                            })
                    });
                }
                canvas.ui().add_shape(
                    Shape::rect().at(Rect::new(marker, 30.0, 4.0, 4.0)),
                    RgbaF32::WHITE,
                );
            });
        }
    };
    let mut baked = VisualRig::new(size);
    let mut shaded = VisualRig::new(size);
    shaded.host.disable_cutout_tables();
    for (marker, paint) in [(30.0, FramePaint::Full), (40.0, FramePaint::Partial)] {
        let [baked, shaded] =
            [&mut baked, &mut shaded].map(|rig| rig.clear(CLEAR).frame(scene(marker)));
        assert_eq!(baked.paint, paint);
        assert_eq!(shaded.paint, paint);
        assert_within_cutout_budget(&baked.image, &shaded.image, |_| 2);
        let whole = VisualRig::new(size).clear(CLEAR).frame(scene(marker)).image;
        assert_eq!(baked.image, whole, "marker at {marker}");
    }
}

#[derive(Clone, Copy, Debug)]
struct TemplateCase {
    inset: bool,
    blur: f32,
    corners: f32,
    size: Vec2,
    offset: Vec2,
    spread: f32,
}

/// A shadow cell of the sweep, in logical px: wide enough for the largest
/// blur's reach (`4σ`, 72 px at σ = 18) on both sides.
const SWEEP_CELL: f32 = 360.0;
const SWEEP_COLS: usize = 6;

/// Cases the template must agree with the full form on: drop and inset over
/// σ = 0, 0.2 (below `CUTOUT_MIN_SIGMA`), 2 and 18, radius 0, 4 and 30; then
/// boxes whose corner rings meet or overlap (`2·(r + reach)` is 25 px at σ = 2,
/// r = 4), offsets past `reach`, whose outlines do not nest, spreads either
/// way, and radii larger than their box.
fn template_cases() -> Vec<TemplateCase> {
    let mut cases = Vec::new();
    for inset in [false, true] {
        for blur in [0.0, 0.2, 2.0, 18.0] {
            for corners in [0.0, 4.0, 30.0] {
                cases.push(TemplateCase {
                    inset,
                    blur,
                    corners,
                    size: Vec2::new(120.0, 90.0),
                    offset: Vec2::new(3.0, 5.0),
                    spread: if inset { 4.0 } else { 2.0 },
                });
            }
        }
    }
    let base = TemplateCase {
        inset: false,
        blur: 2.0,
        corners: 4.0,
        size: Vec2::new(25.0, 25.0),
        offset: Vec2::ZERO,
        spread: 0.0,
    };
    for inset in [false, true] {
        cases.extend([
            TemplateCase { inset, ..base },
            TemplateCase {
                inset,
                size: Vec2::new(24.0, 26.0),
                ..base
            },
            TemplateCase {
                inset,
                blur: 18.0,
                size: Vec2::new(10.0, 8.0),
                ..base
            },
            TemplateCase {
                inset,
                size: Vec2::new(100.0, 70.0),
                offset: Vec2::new(30.0, -20.0),
                ..base
            },
            TemplateCase {
                inset,
                size: Vec2::new(100.0, 70.0),
                spread: -4.0,
                ..base
            },
            // A spread that takes a drop shadow's box to no height, which blurs to nothing.
            TemplateCase {
                inset,
                size: Vec2::new(100.0, 70.0),
                spread: -40.0,
                ..base
            },
            TemplateCase {
                inset,
                size: Vec2::new(100.0, 70.0),
                spread: 6.0,
                corners: 12.0,
                ..base
            },
            TemplateCase {
                inset,
                blur: 8.0,
                size: Vec2::new(40.0, 40.0),
                corners: 30.0,
                ..base
            },
        ]);
    }
    cases
}

fn template_case_rect(i: usize, case: TemplateCase) -> Rect {
    let cell = Vec2::new((i % SWEEP_COLS) as f32, (i / SWEEP_COLS) as f32) * SWEEP_CELL;
    let min = cell + (Vec2::splat(SWEEP_CELL) - case.size) * 0.5;
    Rect::new(min.x, min.y, case.size.x, case.size.y)
}

fn template_case_shadow(ui: &mut Ui, case: TemplateCase, at: Rect) {
    ui.add_shape(
        Shape::rect().at(at).corners(case.corners),
        Shadow {
            color: RgbaF32::srgba(0.1, 0.0, 0.3, 0.85),
            offset: case.offset,
            blur: case.blur,
            spread: case.spread,
            kind: if case.inset {
                ShadowKind::Inset
            } else {
                ShadowKind::Drop
            },
        },
    );
}

/// The sweep, then two shadows seen through clips: a scissor across one's
/// edge cells, a rounded clip over another.
fn template_sweep(ui: &mut Ui) {
    let cases = template_cases();
    fixtures::canvas(ui, |canvas| {
        for (i, &case) in cases.iter().enumerate() {
            template_case_shadow(canvas.ui(), case, template_case_rect(i, case));
        }
        let clipped = TemplateCase {
            inset: false,
            blur: 18.0,
            corners: 30.0,
            size: Vec2::new(200.0, 120.0),
            offset: Vec2::new(6.0, 10.0),
            spread: 2.0,
        };
        let row = cases.len().div_ceil(SWEEP_COLS) as f32 * SWEEP_CELL;
        for (x, rounded) in [(0.0, false), (SWEEP_CELL, true)] {
            canvas.at((x + 40.0, row + 40.0), |ui| {
                Canvas::new()
                    .id_salt(("clip", rounded))
                    .size((170.0, 150.0))
                    .chrome(Chrome::rounded(
                        RgbaF32::TRANSPARENT,
                        if rounded { 40.0 } else { 0.0 },
                    ))
                    .clip(if rounded {
                        ClipMode::Rounded
                    } else {
                        ClipMode::Rect
                    })
                    .show(ui, |canvas| {
                        template_case_shadow(
                            canvas.ui(),
                            clipped,
                            Rect::new(60.0, 50.0, clipped.size.x, clipped.size.y),
                        );
                    })
            });
        }
    });
}

/// A shadow drawn as its template equals the one-quad full form to one 8-bit
/// level per channel: the template treats the Gaussian past `reach` as zero (at
/// most 3.2e-5 coverage), past its corners' arcs as the quad does past its
/// edges. A pixel shaded by two triangles would blend twice and move the purple
/// past a level, so the tolerance proves each is shaded once. Inside the
/// source, short of its corners, the two agree exactly.
#[test]
fn a_shadow_template_matches_the_full_form() {
    let cases = template_cases();
    let rows = cases.len().div_ceil(SWEEP_COLS) + 1;
    let size = UVec2::new(
        (SWEEP_COLS as f32 * SWEEP_CELL) as u32,
        (rows as f32 * SWEEP_CELL) as u32,
    );
    let mut template = VisualRig::new(size);
    let mut full = VisualRig::new(size);
    full.host.disable_shadow_template();
    let [template, full] =
        [&mut template, &mut full].map(|harness| harness.clear(CLEAR).frame(template_sweep).image);
    goldens::assert_within("shadow_template_against_full_form", &template, &full, 1);
    for (i, case) in cases.iter().enumerate().filter(|(_, case)| !case.inset) {
        let source = template_case_rect(i, *case);
        // The source less its corners, two pixels in from each straight edge: the hole, where the
        // full form clips to nothing.
        let corner = case.corners + 2.0;
        let across = [
            Rect::new(
                source.min.x + corner,
                source.min.y + 2.0,
                source.size.w - 2.0 * corner,
                source.size.h - 4.0,
            ),
            Rect::new(
                source.min.x + 2.0,
                source.min.y + corner,
                source.size.w - 4.0,
                source.size.h - 2.0 * corner,
            ),
        ];
        for band in across {
            for y in band.min.y as u32..band.max().y as u32 {
                for x in band.min.x as u32..band.max().x as u32 {
                    assert_eq!(
                        template.texel(UVec2::new(x, y)),
                        full.texel(UVec2::new(x, y)),
                        "case {i} {case:?}: pixel ({x}, {y}) inside the source",
                    );
                }
            }
        }
    }
}
