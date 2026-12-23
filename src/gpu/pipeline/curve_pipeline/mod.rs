//! GPU side of native parametric strokes (cubic beziers, arcs, polyline segments, join billboards;
//! see `CurveInstance::kind`). One `draw_indexed` per curve run covers its rows; an immutable
//! index buffer subdivides each instance into [`SEGMENTS_PER_INSTANCE`] chords.

#[cfg(feature = "internals")]
pub(crate) mod bench;

use crate::common::span::Span;
use crate::gpu::device::gpu::{FilledBuffer, Gpu};
use crate::gpu::pipeline::clip_variant::ClipVariant;
use crate::gpu::pipeline::frame_variant::VariantTarget;
use crate::gpu::pipeline::pass_recorder::PassRecorder;
use crate::gpu::resource::dynamic_buffer::DynamicBuffer;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::pipeline_recipe::{self, Pipeline, PipelineRecipe, vertex_attr};
use crate::gpu::resource::shader_body::{ShaderBody, ShaderConstant};
use crate::primitives::brush::fill_kind::FillKind;
use crate::primitives::paint::line_style::LineCap;
use crate::primitives::wgsl;
use crate::renderer::render_buffer::curve_caps::CurveCaps;
use crate::renderer::render_buffer::curve_instance::{CurveInstance, SEGMENTS_PER_INSTANCE};
use crate::renderer::render_buffer::curve_kind::CurveKind;
use crate::shape::stroke_bounds::MITER_LIMIT;
use std::mem::offset_of;

const IDXS_PER_INSTANCE: u32 = 6 * SEGMENTS_PER_INSTANCE;
const UNIQUE_VERTICES_PER_INSTANCE: u16 = 2 * (SEGMENTS_PER_INSTANCE as u16 + 1);
const CURVE_IDXS: [u16; IDXS_PER_INSTANCE as usize] = curve_idxs();

const fn curve_idxs() -> [u16; IDXS_PER_INSTANCE as usize] {
    let mut idxs = [0; IDXS_PER_INSTANCE as usize];
    let mut segment = 0;
    while segment < SEGMENTS_PER_INSTANCE as u16 {
        let vertex = 2 * segment;
        let offset = 6 * segment as usize;
        idxs[offset] = vertex;
        idxs[offset + 1] = vertex + 2;
        idxs[offset + 2] = vertex + 1;
        idxs[offset + 3] = vertex + 1;
        idxs[offset + 4] = vertex + 2;
        idxs[offset + 5] = vertex + 3;
        segment += 1;
    }
    idxs
}

const _: () = {
    assert!(IDXS_PER_INSTANCE == 96);
    assert!(UNIQUE_VERTICES_PER_INSTANCE == 34);
};

#[derive(Debug)]
pub(crate) struct CurvePipeline {
    instances: DynamicBuffer<CurveInstance>,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    idx_buffer: wgpu::Buffer,
}

impl CurvePipeline {
    pub(crate) const SHADER: ShaderBody = ShaderBody {
        label: "palantir.curve.shader",
        wgsl: include_str!("shader.wgsl"),
        includes: &[wgsl::FRAME, wgsl::GRADIENT_LUT],
        constants: SHADER_CONSTANTS,
    };

    pub(crate) fn new(gpu: &Gpu, layout: &wgpu::PipelineLayout) -> Self {
        let idxs: &[u8] = bytemuck::cast_slice(&CURVE_IDXS);
        let idx_buffer = gpu.create_filled_buffer(
            FilledBuffer {
                label: "palantir.curve.indices",
                size: (idxs.len() as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
                usage: wgpu::BufferUsages::INDEX,
            },
            &[idxs],
        );
        Self {
            instances: DynamicBuffer::vertex(gpu, "palantir.curve.instances", 64),
            shader: Self::SHADER.module(gpu),
            layout: layout.clone(),
            idx_buffer,
        }
    }

    pub(super) fn ensure(&self, variant: &mut ClipVariant, gpu: &Gpu, target: VariantTarget) {
        variant.ensure(
            gpu,
            target.variant.clipping,
            &PipelineRecipe {
                vertex_buffers: &[Some(INSTANCE_LAYOUT)],
                ..PipelineRecipe::color(
                    "palantir.curve.pipeline",
                    &self.shader,
                    &self.layout,
                    target.format,
                )
            },
        );
    }

    pub(crate) fn upload(&mut self, ctx: &mut GpuCtx<'_>, instances: &[CurveInstance]) {
        self.instances.upload_instances(ctx, instances);
    }

    pub(crate) fn draw_batch<'a>(
        &'a self,
        rec: &mut PassRecorder<'a>,
        pipeline: &'a Pipeline,
        instances: Span,
    ) {
        if instances.len == 0 {
            return;
        }
        rec.pipeline(pipeline);
        rec.vertex(0, &self.instances.buffer);
        rec.index(&self.idx_buffer, wgpu::IndexFormat::Uint16);
        rec.draw_indexed(0..IDXS_PER_INSTANCE, 0, instances.u32_range());
    }
}

const CURVE_INSTANCE_ATTRS: [wgpu::VertexAttribute; 13] = [
    vertex_attr(
        0,
        wgpu::VertexFormat::Float32x2,
        offset_of!(CurveInstance, p0),
    ),
    vertex_attr(
        1,
        wgpu::VertexFormat::Float32x2,
        offset_of!(CurveInstance, p1),
    ),
    vertex_attr(
        2,
        wgpu::VertexFormat::Float32x2,
        offset_of!(CurveInstance, p2),
    ),
    vertex_attr(
        3,
        wgpu::VertexFormat::Float32x2,
        offset_of!(CurveInstance, p3),
    ),
    // Spans the adjacent `t0` and `t1`.
    vertex_attr(
        4,
        wgpu::VertexFormat::Float32x2,
        offset_of!(CurveInstance, t0),
    ),
    vertex_attr(
        5,
        wgpu::VertexFormat::Float32,
        offset_of!(CurveInstance, width),
    ),
    vertex_attr(
        6,
        wgpu::VertexFormat::Float16x4,
        offset_of!(CurveInstance, color0),
    ),
    vertex_attr(
        7,
        wgpu::VertexFormat::Float16x4,
        offset_of!(CurveInstance, color1),
    ),
    vertex_attr(
        8,
        wgpu::VertexFormat::Uint32,
        offset_of!(CurveInstance, caps),
    ),
    vertex_attr(
        9,
        wgpu::VertexFormat::Uint32,
        offset_of!(CurveInstance, fill_kind),
    ),
    vertex_attr(
        10,
        wgpu::VertexFormat::Uint32,
        offset_of!(CurveInstance, fill_lut_row),
    ),
    vertex_attr(
        11,
        wgpu::VertexFormat::Uint32,
        offset_of!(CurveInstance, kind),
    ),
    vertex_attr(
        12,
        wgpu::VertexFormat::Uint32,
        offset_of!(CurveInstance, clip),
    ),
];

const INSTANCE_LAYOUT: wgpu::VertexBufferLayout<'static> = pipeline_recipe::vertex_layout(
    size_of::<CurveInstance>(),
    wgpu::VertexStepMode::Instance,
    &CURVE_INSTANCE_ATTRS,
);

const SHADER_CONSTANTS: &[ShaderConstant] = &[
    ShaderConstant::uint("SEGMENTS_PER_INSTANCE", SEGMENTS_PER_INSTANCE),
    ShaderConstant::float("MITER_LIMIT", MITER_LIMIT),
    ShaderConstant::uint("CAP_MASK", CurveCaps::CAP_MASK),
    ShaderConstant::uint("CAP_AT_START", CurveCaps::AT_START),
    ShaderConstant::uint("CAP_AT_END", CurveCaps::AT_END),
    ShaderConstant::uint("CAP_BUTT", LineCap::Butt as u32),
    ShaderConstant::uint("CAP_ROUND", LineCap::Round as u32),
    ShaderConstant::uint("KIND_ARC", CurveKind::ARC.bits()),
    ShaderConstant::uint("KIND_SEGMENT", CurveKind::SEGMENT.bits()),
    ShaderConstant::uint("KIND_JOIN_ROUND", CurveKind::JOIN_ROUND.bits()),
    ShaderConstant::uint("KIND_JOIN_BEVEL", CurveKind::JOIN_BEVEL.bits()),
    ShaderConstant::uint("KIND_JOIN_MITER", CurveKind::JOIN_MITER.bits()),
    ShaderConstant::uint("FILL_TAG_MASK", FillKind::TAG_MASK),
    ShaderConstant::uint("FILL_RAMP", FillKind::TAG_RAMP),
];

#[cfg(test)]
mod tests {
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
}
