use std::f32::consts::TAU;

use glam::{UVec2, Vec2};
use half::f16;

use crate::gpu::pipeline::curve_pipeline::{
    CURVE_IDXS, CurvePipeline, IDXS_PER_INSTANCE, UNIQUE_VERTICES_PER_INSTANCE,
};
use crate::gpu::test_gpu::headless_test_gpu;
use crate::host::harness::Harness;
use crate::host::harness::harness_builder::HarnessDepth;
use crate::internals::recorded_app;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::cubic_bezier::CubicBezier;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::paint::line_style::{Dash, LineCap, LineJoin};
use crate::primitives::paint::stroke::Stroke;
use crate::renderer::render_buffer::curve_instance::SEGMENTS_PER_INSTANCE;
use crate::shape::Shape;
use crate::ui::internals::Ui;

/// Segment `s` joins cross-sections `s` and `s + 1`, vertices `2s, 2s + 1` and `2s + 2, 2s + 3`,
/// as two triangles of one winding: 16 segments over 34 vertices.
#[test]
fn curve_indices_tile_adjacent_cross_sections() {
    assert_eq!(SEGMENTS_PER_INSTANCE, 16);
    assert_eq!(IDXS_PER_INSTANCE, 96);
    assert_eq!(UNIQUE_VERTICES_PER_INSTANCE, 34);
    assert_eq!(&CURVE_IDXS[..12], &[0, 2, 1, 1, 2, 3, 2, 4, 3, 3, 4, 5]);
    assert_eq!(&CURVE_IDXS[90..], &[30, 32, 31, 31, 32, 33]);
    assert_eq!(CURVE_IDXS.iter().copied().max(), Some(33));
}

const TANGENT_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<array<vec4<f32>, 3>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<vec2<f32>>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = normalize(cubic_pos_tan(q[0].xy, q[0].zw, q[1].xy, q[1].zw, q[2].x).tan);
}
";

/// A cubic's direction at `t`, on the GPU. An ordinary end runs along its handle. One whose
/// handle has no length runs toward the other handle's point, both ways: `p2 − p0` as it
/// starts, `p3 − p1` as it ends, where the chord would turn its cap 45°. With three points met
/// it runs along the chord. At a cusp, where the derivative vanishes inside, it runs the way it
/// arrives: `−B″ / 6` of (0, 0), (100, 100), (0, 100), (100, 0) at 0.5 is (0, 100). Of no
/// length at all, along +x. Within 1e-6, the rounding of a `normalize`.
#[test]
fn a_cubic_runs_along_its_first_derivative_that_does_not_vanish() {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    // The four control points, `t`, and the unit direction.
    let cases = [
        (
            [[0.0, 0.0], [0.0, 30.0], [60.0, 30.0], [60.0, 0.0]],
            0.0,
            [0.0, 1.0],
        ),
        (
            [[0.0, 0.0], [0.0, 0.0], [100.0, 0.0], [100.0, 100.0]],
            0.0,
            [1.0, 0.0],
        ),
        (
            [[100.0, 100.0], [100.0, 0.0], [0.0, 0.0], [0.0, 0.0]],
            1.0,
            [-1.0, 0.0],
        ),
        (
            [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0], [100.0, 100.0]],
            0.0,
            [half, half],
        ),
        (
            [[0.0, 0.0], [100.0, 100.0], [0.0, 100.0], [100.0, 0.0]],
            0.5,
            [0.0, 1.0],
        ),
        ([[5.0, 5.0]; 4], 0.0, [1.0, 0.0]),
    ];
    let inputs: Vec<[[f32; 4]; 3]> = cases
        .iter()
        .map(|&([p0, p1, p2, p3], t, _)| {
            [
                [p0[0], p0[1], p1[0], p1[1]],
                [p2[0], p2[1], p3[0], p3[1]],
                [t, 0.0, 0.0, 0.0],
            ]
        })
        .collect();
    let got: Vec<[f32; 2]> = CurvePipeline::SHADER.probe(TANGENT_PROBE, &inputs);
    for ((points, t, want), got) in cases.iter().zip(got) {
        assert!(
            (got[0] - want[0]).abs() <= 1e-6 && (got[1] - want[1]).abs() <= 1e-6,
            "{points:?} at {t}: {got:?} against {want:?}"
        );
    }
}

/// The side of a [`Canvas`], px.
const SIDE: usize = 48;

/// A square half-float window over black, whose red reads back as the coverage of what white
/// strokes painted times their alpha.
#[derive(Debug)]
struct Canvas {
    window: Harness,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new() -> Self {
        let mut window = Harness::builder(UVec2::splat(SIDE as u32))
            .mono()
            .depth(HarnessDepth::gpu_float(headless_test_gpu().handles()))
            .build();
        window.ui_mut().theme_mut().window_bg = RgbaF32::BLACK;
        Self {
            window,
            pixels: Vec::new(),
        }
    }

    /// The red of every texel, by rows, of a frame of `scene` alone.
    fn paint(&mut self, scene: impl Fn(&mut Ui)) -> Vec<f32> {
        self.window
            .capture(&mut recorded_app(scene), &mut self.pixels)
            .unwrap();
        let texels = self.pixels.as_chunks::<8>().0;
        texels
            .iter()
            .map(|&[lo, hi, ..]| f16::from_le_bytes([lo, hi]).to_f32())
            .collect()
    }
}

/// The center of texel `i` of a [`Canvas`].
fn center(i: usize) -> Vec2 {
    Vec2::new((i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.5)
}

/// A stroke covers of a pixel along its length what it covers of its width: its share, from the
/// end its cap reaches. Along y 10, of an even width or 3, so row 9 is inside it. A butt end stops
/// at its point: 10 to 20 fills pixels 10 to 19, and to 20.25 a quarter of pixel 20 too. A square
/// one reaches half the width past it: width 2 fills 9 to 20, and width 3 half of 8 and of 21. A
/// round one meets the row's centers, 0.5 off the line, `√(1 − 0.5²)` past its point: at pixel 20
/// the distance `√0.5` from (20, 10) covers `1.5 − 0.7071`. A stroke shorter than a pixel covers its
/// length, and each dash ends as a stroke does. A polyline and a cubic end alike.
#[test]
fn an_end_covers_its_share_of_a_pixel() {
    let span = |from: usize, to: usize| (from..to).map(|x| (x, 1.0)).collect::<Vec<_>>();
    let with = |mut row: Vec<(usize, f32)>, more: &[(usize, f32)]| {
        row.extend(more);
        row
    };
    let round = 1.5 - 0.5f32.sqrt();
    let solid = |cap, width| Stroke::new(RgbaF32::WHITE, width).with_cap(cap);
    let (butt, square) = (LineCap::Butt, LineCap::Square);
    let dashed = solid(butt, 2.0).with_dash(Dash::new(4.0, 4.0));
    let cases = [
        (10.0, 20.0, solid(butt, 2.0), span(10, 20)),
        (
            10.0,
            20.25,
            solid(butt, 2.0),
            with(span(10, 20), &[(20, 0.25)]),
        ),
        (10.0, 20.0, solid(square, 2.0), span(9, 21)),
        (
            10.0,
            20.0,
            solid(square, 3.0),
            with(span(9, 21), &[(8, 0.5), (21, 0.5)]),
        ),
        (
            10.0,
            20.0,
            solid(LineCap::Round, 2.0),
            with(span(10, 20), &[(9, round), (20, round)]),
        ),
        (10.25, 10.75, solid(butt, 2.0), vec![(10, 0.5)]),
        (10.0, 22.0, dashed, with(span(10, 14), &span(18, 22))),
    ];
    let mut canvas = Canvas::new();
    for (from, to, stroke, covered) in cases {
        let mut want = [0.0; SIDE];
        for (x, coverage) in covered {
            want[x] = coverage;
        }
        let (a, b) = (Vec2::new(from, 10.0), Vec2::new(to, 10.0));
        let cubic = CubicBezier {
            p0: a,
            p1: a.lerp(b, 1.0 / 3.0),
            p2: a.lerp(b, 2.0 / 3.0),
            p3: b,
        };
        let mut drawn = vec![canvas.paint(|ui| {
            ui.add_shape(Shape::cubic_bezier(cubic), stroke);
        })];
        // A polyline takes no dash.
        if stroke.dash.is_none() {
            drawn.push(canvas.paint(|ui| {
                ui.add_shape(Shape::polyline(&[a, b]), stroke);
            }));
        }
        // Within an f16's step below 1 and the rounding of the interpolated distance.
        for (what, texels) in ["cubic", "polyline"].into_iter().zip(drawn) {
            let got = &texels[9 * SIDE..10 * SIDE];
            assert!(
                got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-3),
                "{what} {from} to {to}, {stroke:?}: {got:?}"
            );
        }
    }
}

/// A stroke that closes blends once all round, its seam at 3 o'clock included: at half alpha, 4 px
/// wide on a circle of radius 14, every pixel within 1.5 px of the circle reads 0.5 and none more.
/// Its caps, drawn, would lay a second 0.5 over the seam, to 0.75.
#[test]
fn a_closed_arc_blends_its_seam_once() {
    let middle = Vec2::new(24.0, 24.5);
    let rect = Rect::from_center_size(middle, Size::from(28.0));
    let stroke = Stroke::new(RgbaF32::WHITE.with_alpha(0.5), 4.0);
    let mut canvas = Canvas::new();
    let circle = canvas.paint(|ui| {
        ui.add_shape(Shape::circle().at(rect), stroke.with_cap(LineCap::Round));
    });
    let arc = canvas.paint(|ui| {
        ui.add_shape(
            Shape::arc(0.0, TAU).at(rect),
            stroke.with_cap(LineCap::Butt),
        );
    });
    for (what, texels) in [("circle", circle), ("arc", arc)] {
        for (i, got) in texels.into_iter().enumerate() {
            let at = center(i);
            assert!(got <= 0.5 + 1e-3, "{what} at {at}: {got}");
            if (at.distance(middle) - 14.0).abs() <= 1.5 {
                assert!(got >= 0.5 - 1e-3, "{what} at {at}: {got}");
            }
        }
    }
}

/// A polyline's strips and join tile its joint: at half alpha and 6 px wide, no pixel within 16 px
/// of the joint is brighter than mid-stroke, 0.5, as one two pieces painted would be, 0.75; and
/// each within 2.5 px of a centerline, where the 3 px to its edge leave coverage 1, is as bright, as
/// one no piece painted would not be, but for the wedge a bevel cuts. Over a right angle, a diagonal, a sharp turn within the miter's limit and a line that
/// goes straight on, at a joint on a pixel's corner and on its center, where pixel centers lie on
/// the joint's planes; with each join, drawn from either end.
#[test]
fn a_polyline_blends_its_joint_once() {
    let mut canvas = Canvas::new();
    for joint in [Vec2::splat(24.0), Vec2::splat(24.5)] {
        for turn in [
            Vec2::new(0.0, 20.0),
            Vec2::new(20.0, 20.0),
            Vec2::new(-20.0, 16.0),
            Vec2::new(20.0, 0.0),
        ] {
            let ends = [joint - Vec2::new(20.0, 0.0), joint + turn];
            for join in [LineJoin::Miter, LineJoin::Bevel, LineJoin::Round] {
                for points in [[ends[0], joint, ends[1]], [ends[1], joint, ends[0]]] {
                    let stroke = Stroke::new(RgbaF32::WHITE.with_alpha(0.5), 6.0).with_join(join);
                    let texels = canvas.paint(|ui| {
                        ui.add_shape(Shape::polyline(&points), stroke);
                    });
                    for (i, got) in texels.into_iter().enumerate() {
                        let at = center(i);
                        if at.distance(joint) > 16.0 {
                            continue;
                        }
                        // How far along each segment the pixel lies, and how far off it.
                        let along = ends.map(|end| (at - joint).dot((end - joint).normalize()));
                        let off = [0, 1].map(|k| {
                            let foot = along[k].max(0.0) * (ends[k] - joint).normalize();
                            at.distance(joint + foot)
                        });
                        assert!(got <= 0.5 + 1e-3, "{points:?} {join:?} at {at}: {got}");
                        // A bevel cuts the wedge past both segments' ends.
                        let wedge = along[0] <= 0.0 && along[1] <= 0.0;
                        let inside =
                            off[0].min(off[1]) <= 2.5 - 1e-3 && !(wedge && join == LineJoin::Bevel);
                        if inside {
                            assert!(got >= 0.5 - 1e-3, "{points:?} {join:?} at {at}: {got}");
                        }
                    }
                }
            }
        }
    }
}
