//! GPU side of user-supplied colored triangle meshes: like
//! [`crate::gpu::pipeline::quad_pipeline::QuadPipeline`] but indexed triangle lists with
//! per-vertex pos+color and per-instance transform+tint. The vertex stream uploads each frame
//! beside a parallel instance buffer of per-draw state.

use crate::common::span::Span;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::pipeline::clip_variant::ClipVariant;
use crate::gpu::pipeline::frame_variant::VariantTarget;
use crate::gpu::pipeline::pass_recorder::PassRecorder;
use crate::gpu::resource::dynamic_buffer::DynamicBuffer;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::pipeline_recipe::{self, Pipeline, PipelineRecipe, vertex_attr};
use crate::gpu::resource::shader_body::ShaderBody;
use crate::primitives::geometry::mesh::MeshVertex;
use crate::primitives::wgsl;
use crate::renderer::render_buffer::mesh_draw_row::{MeshDraw, MeshInstance};
use std::mem::offset_of;

/// One frame's mesh geometry and per-draw state, uploaded together because an instance indexes a
/// draw's vertex and index spans.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MeshUpload<'a> {
    pub(crate) vertices: &'a [MeshVertex],
    pub(crate) idxs: &'a [u32],
    pub(crate) instances: &'a [MeshInstance],
}

impl MeshUpload<'_> {
    const NONE: Self = Self {
        vertices: &[],
        idxs: &[],
        instances: &[],
    };
}

/// One batch of mesh draws: the frame's per-draw column and this batch's slice. `items` is the
/// same [`Span`] that indexes the instance buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MeshBatch<'a> {
    pub(crate) draws: &'a [MeshDraw],
    pub(crate) items: Span,
}

#[derive(Debug)]
pub(crate) struct MeshPipeline {
    instances: DynamicBuffer<MeshInstance>,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    vertex_buffer: DynamicBuffer<MeshVertex>,
    idx_buffer: DynamicBuffer<u32>,
}

impl MeshPipeline {
    pub(crate) const SHADER: ShaderBody = ShaderBody {
        label: "palantir.mesh.shader",
        wgsl: include_str!("shader.wgsl"),
        includes: &[wgsl::FRAME],
        constants: &[],
    };

    pub(crate) fn new(gpu: &Gpu, layout: &wgpu::PipelineLayout) -> Self {
        Self {
            instances: DynamicBuffer::vertex(gpu, "palantir.mesh.instances", 64),
            shader: Self::SHADER.module(gpu),
            layout: layout.clone(),
            vertex_buffer: DynamicBuffer::vertex(gpu, "palantir.mesh.vertices", 256),
            idx_buffer: DynamicBuffer::idx(gpu, "palantir.mesh.indices", 1024),
        }
    }

    /// Builds the half of the color pipeline `target` binds, per format.
    pub(super) fn ensure(&self, variant: &mut ClipVariant, gpu: &Gpu, target: VariantTarget) {
        variant.ensure(
            gpu,
            target.variant.clipping,
            &PipelineRecipe {
                vertex_buffers: &[Some(VERTEX_LAYOUT), Some(INSTANCE_LAYOUT)],
                ..PipelineRecipe::color(
                    "palantir.mesh.pipeline",
                    &self.shader,
                    &self.layout,
                    target.format,
                )
            },
        );
    }

    /// Uploads the frame's meshes, on a frame with none too, so the buffers step down. A culled
    /// mesh leaves its geometry in the frame's store, which no instance reads.
    pub(crate) fn upload(&mut self, ctx: &mut GpuCtx<'_>, meshes: MeshUpload<'_>) {
        let MeshUpload {
            vertices,
            idxs,
            instances,
        } = if meshes.instances.is_empty() {
            MeshUpload::NONE
        } else {
            debug_assert!(
                !meshes.vertices.is_empty(),
                "mesh instances require vertices"
            );
            debug_assert!(!meshes.idxs.is_empty(), "mesh instances require indices");
            meshes
        };
        self.instances.upload_instances(ctx, instances);
        self.vertex_buffer.upload_instances(ctx, vertices);
        self.idx_buffer.upload_instances(ctx, idxs);
    }

    /// Draws one mesh batch through `pipeline`: one `draw_indexed` per mesh, with no run to
    /// coalesce unlike `ImagePipeline`, as `MeshShape`'s lowering appends vertices and indices
    /// without interning, so no two `MeshDraw`s are equal. Interning by `content_hash` would be
    /// the prerequisite for batching.
    pub(crate) fn draw_batch<'a>(
        &'a self,
        rec: &mut PassRecorder<'a>,
        pipeline: &'a Pipeline,
        MeshBatch { draws, items }: MeshBatch<'_>,
    ) {
        rec.pipeline(pipeline);
        rec.vertex(0, &self.vertex_buffer.buffer);
        rec.vertex(1, &self.instances.buffer);
        rec.index(&self.idx_buffer.buffer, wgpu::IndexFormat::Uint32);
        for (offset, draw) in draws[items.range()].iter().enumerate() {
            if draw.idxs.len == 0 {
                continue;
            }
            let instance = items.start + offset as u32;
            rec.draw_indexed(
                draw.idxs.u32_range(),
                // Per-call vertex offset keeps a mesh's indices buffer-local.
                draw.vertices.start as i32,
                instance..instance + 1,
            );
        }
    }
}

const MESH_VERTEX_ATTRS: [wgpu::VertexAttribute; 2] = [
    vertex_attr(
        0,
        wgpu::VertexFormat::Float32x2,
        offset_of!(MeshVertex, pos),
    ),
    // `MeshVertex::color` holds sRGB-encoded bytes, decoded per vertex in the shader.
    vertex_attr(
        1,
        wgpu::VertexFormat::Unorm8x4,
        offset_of!(MeshVertex, color),
    ),
];

const VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = pipeline_recipe::vertex_layout(
    size_of::<MeshVertex>(),
    wgpu::VertexStepMode::Vertex,
    &MESH_VERTEX_ATTRS,
);

// Tint is straight-alpha linear.
const MESH_INSTANCE_ATTRS: [wgpu::VertexAttribute; 5] = [
    vertex_attr(
        2,
        wgpu::VertexFormat::Float32x2,
        offset_of!(MeshInstance, translate),
    ),
    vertex_attr(
        3,
        wgpu::VertexFormat::Float32x2,
        offset_of!(MeshInstance, x_axis),
    ),
    vertex_attr(
        4,
        wgpu::VertexFormat::Float32x2,
        offset_of!(MeshInstance, y_axis),
    ),
    vertex_attr(
        5,
        wgpu::VertexFormat::Float16x4,
        offset_of!(MeshInstance, tint),
    ),
    vertex_attr(
        6,
        wgpu::VertexFormat::Uint32,
        offset_of!(MeshInstance, clip),
    ),
];

const INSTANCE_LAYOUT: wgpu::VertexBufferLayout<'static> = pipeline_recipe::vertex_layout(
    size_of::<MeshInstance>(),
    wgpu::VertexStepMode::Instance,
    &MESH_INSTANCE_ATTRS,
);

#[cfg(test)]
mod tests {
    use crate::common::expiry_window::EXPIRY_FRAMES;
    use crate::gpu::pipeline::mesh_pipeline::{MeshPipeline, MeshUpload};
    use crate::gpu::test_gpu::headless_test_gpu;
    use crate::internals::panic_probe;
    use bytemuck::Zeroable;

    /// Frames whose meshes are all culled step the buffers down to what they were made at, though
    /// the store still holds the geometry: 1000 vertices, 3000 indices and 100 instances grow them
    /// to 1024, 4096 and 128, which two expiry windows with no instance return to 256, 1024 and 64.
    #[test]
    fn frames_with_no_mesh_step_the_buffers_down() {
        let gpu = headless_test_gpu();
        let layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor::default());
        let mut pipeline = MeshPipeline::new(&gpu, &layout);
        let (vertices, idxs) = (vec![Zeroable::zeroed(); 1000], vec![0; 3000]);
        let instances = vec![Zeroable::zeroed(); 100];
        let upload = |pipeline: &mut MeshPipeline, instances| {
            gpu.frame(|ctx| {
                let meshes = MeshUpload {
                    vertices: &vertices,
                    idxs: &idxs,
                    instances,
                };
                pipeline.upload(ctx, meshes);
            });
            [
                pipeline.vertex_buffer.capacity(),
                pipeline.idx_buffer.capacity(),
                pipeline.instances.capacity(),
            ]
        };
        assert_eq!(upload(&mut pipeline, &instances), [1024, 4096, 128]);
        for _ in 1..2 * EXPIRY_FRAMES {
            upload(&mut pipeline, &[]);
        }
        assert_eq!(upload(&mut pipeline, &[]), [256, 1024, 64]);
    }

    /// The two geometry screens are `debug_assert!`s: the composer produced these counts.
    #[test]
    #[cfg_attr(
        not(debug_assertions),
        ignore = "probes a debug_assert!, which release compiles out"
    )]
    fn instances_without_geometry_are_screened() {
        let gpu = headless_test_gpu();
        let layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor::default());
        let (vertices, idxs, instances) = ([Zeroable::zeroed(); 3], [0; 3], [Zeroable::zeroed()]);
        for (vertices, idxs, message) in [
            (&[][..], &idxs[..], "mesh instances require vertices"),
            (&vertices[..], &[][..], "mesh instances require indices"),
        ] {
            let mut pipeline = MeshPipeline::new(&gpu, &layout);
            let meshes = MeshUpload {
                vertices,
                idxs,
                instances: &instances,
            };
            panic_probe::assert_panics_with(message, || {
                gpu.frame(|ctx| pipeline.upload(ctx, meshes));
            });
        }
    }
}
