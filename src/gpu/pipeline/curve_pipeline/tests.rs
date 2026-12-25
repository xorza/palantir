use crate::gpu::pipeline::curve_pipeline::{
    CURVE_IDXS, CurvePipeline, IDXS_PER_INSTANCE, UNIQUE_VERTICES_PER_INSTANCE,
};
use crate::renderer::render_buffer::curve_instance::SEGMENTS_PER_INSTANCE;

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
