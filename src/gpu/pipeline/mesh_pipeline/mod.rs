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

    pub(crate) fn upload(
        &mut self,
        ctx: &mut GpuCtx<'_>,
        MeshUpload {
            vertices,
            idxs,
            instances,
        }: MeshUpload<'_>,
    ) {
        if !mesh_upload_required(vertices.len(), idxs.len(), instances.len()) {
            return;
        }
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

fn mesh_upload_required(vertices: usize, idxs: usize, instances: usize) -> bool {
    if instances == 0 {
        return false;
    }
    // Debug only: the counts come from the composer, so this checks the crate, not caller input.
    debug_assert!(vertices != 0, "mesh instances require vertices");
    debug_assert!(idxs != 0, "mesh instances require indices");
    true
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
    use crate::gpu::pipeline::mesh_pipeline::mesh_upload_required;
    use crate::internals::panic_probe;

    #[test]
    fn mesh_upload_requires_geometry_only_when_instances_exist() {
        assert!(!mesh_upload_required(0, 0, 0));
        assert!(!mesh_upload_required(3, 3, 0));
        assert!(mesh_upload_required(3, 3, 1));
    }

    /// The two geometry screens are `debug_assert!`s: the composer produced these counts.
    #[test]
    #[cfg_attr(
        not(debug_assertions),
        ignore = "probes a debug_assert!, which release compiles out"
    )]
    fn instances_without_geometry_are_screened() {
        panic_probe::assert_panics_with("mesh instances require vertices", || {
            mesh_upload_required(0, 3, 1)
        });
        panic_probe::assert_panics_with("mesh instances require indices", || {
            mesh_upload_required(3, 0, 1)
        });
    }
}
