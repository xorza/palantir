//! The shared WGSL, run on the GPU through the prelude every pipeline takes.

use crate::gpu::pipeline::quad_pipeline::QuadPipeline;
use crate::gpu::pipeline::shape_template;
use crate::gpu::resource::shader_body::ShaderBody;
use crate::primitives::brush::gradient::Spread;
use crate::primitives::wgsl::SHAPE_TEMPLATE;

const COMPOSITE_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<array<vec4<f32>, 3>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<vec4<f32>>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = palantir_composite(q[0].x, q[0].z, q[1], q[2], q[0].y);
}
";

/// A box's fill and border weigh by area, `(o − i) · band + i · F`, on the GPU, each value
/// hand-computed. The antialiasing half-width is 0.5, so an edge at `d` covers `0.5 − d`, clamped:
/// at `d = 0` and a border 0.5 wide, `o = 0.5` and `i = 0`; at `d = −0.25`, `o = 0.75` and
/// `i = 0.25`. With the fill `F = (0.2, 0.4, 0.6) · 0.5`, premultiplied `(0.1, 0.2, 0.3, 0.5)`, and
/// the border `B = (1, 0, 0) · 0.5`, the band shows `B + F · (1 − 0.5) = (0.55, 0.1, 0.15, 0.75)`:
/// `0.5 · band` at `d = 0`, `0.5 · band + 0.25 · F` at `d = −0.25`.
///
/// An opaque blue fill under an opaque white border reads its coverage: 0.5 at `d = 0`, and 0.75
/// at `d = −0.25`, `0.5` of border and `0.25` of fill. A translucent border shows the fill in its
/// band: the first case, not the border alone, `0.5 · B = (0.25, 0, 0, 0.25)`, with what is behind
/// showing through. With no border the fill takes `o`; 2 px inside the box shows its fill, and
/// 2 px out nothing.
///
/// Those are 10 px deep. A box as thin as the filter counts its far edge too: 0.25 px deep in all,
/// 0.125 to its middle, its center pixel covers `0.625 + 0.625 − 1 = 0.25` of the fill. In the
/// middle of a 3 px box, 1.5 deep, a border 1.5 wide leaves no fill, `0.5 + 0.5 − 1`, and one 1.25
/// wide the half pixel between its inner edges, `0.75 + 0.75 − 1`; one wider than the box is all
/// border. Within 1e-6, the rounding of the f32 products.
#[test]
fn a_boxs_fill_and_border_weigh_by_area() {
    let fill = [0.2, 0.4, 0.6, 0.5];
    let border = [1.0, 0.0, 0.0, 0.5];
    let (blue, white) = ([0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0]);
    let deep = 10.0;
    // `(d, border width, inradius)`, the fill, the border, and the premultiplied result.
    let cases = [
        ([0.0, 0.5, deep], fill, border, [0.275, 0.05, 0.075, 0.375]),
        ([-0.25, 0.5, deep], fill, border, [0.3, 0.1, 0.15, 0.5]),
        ([0.0, 0.5, deep], blue, white, [0.5, 0.5, 0.5, 0.5]),
        ([-0.25, 0.5, deep], blue, white, [0.5, 0.5, 0.75, 0.75]),
        ([0.0, 0.0, deep], fill, border, [0.05, 0.1, 0.15, 0.25]),
        ([-2.0, 0.5, deep], fill, border, [0.1, 0.2, 0.3, 0.5]),
        ([2.0, 0.5, deep], fill, border, [0.0; 4]),
        ([-2.0, 0.0, deep], fill, border, [0.1, 0.2, 0.3, 0.5]),
        ([-0.125, 0.0, 0.125], blue, white, [0.0, 0.0, 0.25, 0.25]),
        ([-1.5, 1.5, 1.5], blue, white, [1.0, 1.0, 1.0, 1.0]),
        ([-1.5, 1.25, 1.5], blue, white, [0.5, 0.5, 1.0, 1.0]),
        ([-1.5, 4.0, 1.5], blue, white, [1.0, 1.0, 1.0, 1.0]),
    ];
    let shader = ShaderBody {
        label: "palantir.composite",
        wgsl: "",
        includes: &[],
        constants: &[],
    };
    let inputs: Vec<[[f32; 4]; 3]> = cases
        .iter()
        .map(|&([d, width, inradius], fill, border, _)| [[d, width, inradius, 0.0], fill, border])
        .collect();
    let got: Vec<[f32; 4]> = shader.probe(COMPOSITE_PROBE, &inputs);
    for ((at, fill, border, want), got) in cases.iter().zip(got) {
        assert!(
            got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-6),
            "d {}, border width {}, inradius {}, fill {fill:?}, border {border:?}: {got:?} against {want:?}",
            at[0],
            at[1],
            at[2],
        );
    }
}

const TEMPLATE_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<array<vec4<f32>, 3>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<array<vec4<f32>, 2>>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    let region = u32(q[0].x);
    probe_out[id.x] = array<vec4<f32>, 2>(
        palantir_template_fill(region, q[0].yz, q[0].w, 10.0, q[1], q[2], 0.5),
        vec4<f32>(palantir_template_coverage(region, q[0].yz, q[0].w, 10.0)),
    );
}
";

/// A template fragment's fill and coverage read its region, on the GPU, each value hand-computed
/// from the coverage `0.5 − d`, clamped, at the distance `d` its region reads: none in the
/// interior, a band's `edge_coords.x`, a ring's `|edge_coords| − ring_r`. The interior takes the
/// premultiplied fill `(0.1, 0.2, 0.3, 0.5)` and full coverage at an `edge_coords` a band would
/// read as 5 px out, nothing. A band reads `edge_coords.x` alone: at `(0, 9)` the box at `d = 0`,
/// as [`a_boxs_fill_and_border_weigh_by_area`] has it, `(0.275, 0.05, 0.075, 0.375)` and coverage
/// 0.5, and at `(−0.25, 0)` `(0.3, 0.1, 0.15, 0.5)` and 0.75. A ring at `(3, 4)` of radius 5 is at
/// `d = 0` too, where a band would read 3 px out; of radius 4.75 at `d = 0.25`: `o = 0.25`,
/// `i = 0`, the band's `(0.55, 0.1, 0.15, 0.75) · 0.25 = (0.1375, 0.025, 0.0375, 0.1875)` and
/// coverage 0.25. Within 1e-6, the rounding of the f32 products.
#[test]
fn a_template_fragment_reads_its_region() {
    const INTERIOR: f32 = 0.0;
    const BAND: f32 = 1.0;
    const RING: f32 = 2.0;
    let fill = [0.2, 0.4, 0.6, 0.5];
    let border = [1.0, 0.0, 0.0, 0.5];
    let at_edge = [0.275, 0.05, 0.075, 0.375];
    // `(region, edge_coords, ring_r)`, then the fill and the coverage.
    let cases = [
        ([INTERIOR, 5.0, 0.0, 0.0], [0.1, 0.2, 0.3, 0.5], 1.0),
        ([BAND, 0.0, 9.0, 0.0], at_edge, 0.5),
        ([BAND, -0.25, 0.0, 0.0], [0.3, 0.1, 0.15, 0.5], 0.75),
        ([RING, 3.0, 4.0, 5.0], at_edge, 0.5),
        (
            [RING, 3.0, 4.0, 4.75],
            [0.1375, 0.025, 0.0375, 0.1875],
            0.25,
        ),
    ];
    let shader = ShaderBody {
        label: "palantir.template",
        wgsl: "",
        includes: &[SHAPE_TEMPLATE],
        constants: &[shape_template::CONSTANT],
    };
    let inputs: Vec<[[f32; 4]; 3]> = cases.iter().map(|&(at, ..)| [at, fill, border]).collect();
    let got: Vec<[[f32; 4]; 2]> = shader.probe(TEMPLATE_PROBE, &inputs);
    for ((at, want_fill, want_coverage), [got_fill, got_coverage]) in cases.iter().zip(got) {
        assert!(
            got_fill
                .iter()
                .zip(want_fill)
                .all(|(g, w)| (g - w).abs() <= 1e-6),
            "{at:?}: fill {got_fill:?} against {want_fill:?}",
        );
        assert!(
            (got_coverage[0] - want_coverage).abs() <= 1e-6,
            "{at:?}: coverage {} against {want_coverage}",
            got_coverage[0],
        );
    }
}

const SPREAD_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<vec2<f32>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<f32>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = palantir_apply_spread(q.x, u32(q.y));
}
";

/// Each spread folds a parameter past `0..=1` back in, on the GPU: `Pad` holds it at the nearer
/// end, `Repeat` starts over, and `Reflect` runs start to end first and back after, as SVG 2
/// defines it, so 1.5 reads 0.5 on the way back and 2 the start again. Within 1e-6, the rounding of
/// the f32 products.
#[test]
fn a_spread_folds_the_parameter_past_its_ends() {
    let cases = [
        (Spread::Reflect, -0.25, 0.25),
        (Spread::Reflect, 0.0, 0.0),
        (Spread::Reflect, 0.25, 0.25),
        (Spread::Reflect, 1.0, 1.0),
        (Spread::Reflect, 1.25, 0.75),
        (Spread::Reflect, 2.0, 0.0),
        (Spread::Repeat, -0.25, 0.75),
        (Spread::Repeat, 0.25, 0.25),
        (Spread::Repeat, 1.25, 0.25),
        (Spread::Pad, -0.25, 0.0),
        (Spread::Pad, 0.25, 0.25),
        (Spread::Pad, 1.25, 1.0),
    ];
    let inputs: Vec<[f32; 2]> = cases
        .iter()
        .map(|&(spread, t, _)| [t, f32::from(spread as u8)])
        .collect();
    let got: Vec<f32> = QuadPipeline::SHADER.probe(SPREAD_PROBE, &inputs);
    for ((spread, t, want), got) in cases.iter().zip(got) {
        assert!(
            (got - want).abs() <= 1e-6,
            "{spread:?} at {t}: {got} against {want}"
        );
    }
}

const LINEAR_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<array<vec4<f32>, 2>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<f32>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = palantir_linear_t(q[0].xy, q[1]);
}
";

/// A linear gradient's parameter on the GPU holds its end stops past the box, where the antialiased
/// rim reads: left to right, 1/400 of the box out is 0 on the left and 1 on the right. Right to
/// left, the direction `(-1, 0)` runs from the projection -1 to 0, so 0.25 along the box reads
/// `(-0.25 + 1) / 1 = 0.75`.
#[test]
fn a_linear_gradient_holds_its_ends_past_the_box() {
    let (right, left) = ([1.0, 0.0, 0.0, 1.0], [-1.0, 0.0, -1.0, 0.0]);
    let cases = [
        (right, -0.0025, 0.0),
        (right, 0.0, 0.0),
        (right, 0.25, 0.25),
        (right, 1.0, 1.0),
        (right, 1.0025, 1.0),
        (left, -0.0025, 1.0),
        (left, 0.25, 0.75),
        (left, 1.0025, 0.0),
    ];
    let inputs: Vec<[[f32; 4]; 2]> = cases
        .iter()
        .map(|&(axis, x, _)| [[x, 0.5, 0.0, 0.0], axis])
        .collect();
    let got: Vec<f32> = QuadPipeline::SHADER.probe(LINEAR_PROBE, &inputs);
    for ((axis, x, want), got) in cases.iter().zip(got) {
        assert_eq!(got, *want, "{axis:?} at {x}");
    }
}

const RADIAL_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<array<vec4<f32>, 2>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<f32>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = palantir_radial_t(q[0].xy, q[1], u32(q[0].z));
}
";

/// A radial gradient's parameter on the GPU: the distance from its center over its radius, spread,
/// so at `(1, 0.5)` from a center `(0.5, 0.5)` a radius of 1 reads 0.5 and one of 0.25 past the end,
/// 1 under `Pad` and `fract(2) = 0` under `Repeat`. A radius of 0 on either axis leaves an ellipse of
/// no area, so every point, its center too, is past the last stop whatever the spread: 1.
#[test]
fn a_radial_gradient_of_no_radius_is_its_last_stop() {
    let (center, right) = ([0.5, 0.5], [1.0, 0.5]);
    let cases = [
        (right, [1.0, 1.0], Spread::Pad, 0.5),
        (right, [0.25, 0.25], Spread::Pad, 1.0),
        (right, [0.25, 0.25], Spread::Repeat, 0.0),
        (center, [0.25, 0.25], Spread::Pad, 0.0),
        (right, [0.0, 0.0], Spread::Pad, 1.0),
        (right, [0.0, 0.0], Spread::Repeat, 1.0),
        (right, [0.0, 0.0], Spread::Reflect, 1.0),
        (center, [0.0, 0.0], Spread::Pad, 1.0),
        (center, [1.0, 0.0], Spread::Pad, 1.0),
    ];
    let inputs: Vec<[[f32; 4]; 2]> = cases
        .iter()
        .map(|&([x, y], [rx, ry], spread, _)| {
            [
                [x, y, f32::from(spread as u8), 0.0],
                [center[0], center[1], rx, ry],
            ]
        })
        .collect();
    let got: Vec<f32> = QuadPipeline::SHADER.probe(RADIAL_PROBE, &inputs);
    for ((at, radius, spread, want), got) in cases.iter().zip(got) {
        assert!(
            (got - want).abs() <= 1e-6,
            "{at:?}, radius {radius:?}, {spread:?}: {got} against {want}"
        );
    }
}
