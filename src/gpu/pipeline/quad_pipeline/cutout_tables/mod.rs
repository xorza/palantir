//! The GPU half of the shadow cutout tables: the bake into the pool's mask pages and the
//! per-instance stream `vs_shadow` reads. The CPU half is [`CutoutPlan`], which places its tables
//! through the shared [`CutoutPlacements`].

use crate::gpu::atlas::atlas_format::AtlasFormat;
use crate::gpu::atlas::atlas_textures::{self, AtlasTextures};
use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::pass_traffic::PassTraffic;
use crate::gpu::pipeline::atlas_binding::ATLAS_GROUP;
use crate::gpu::pipeline::pass_recorder::PassRecorder;
use crate::gpu::pipeline::quad_pipeline::SHADOW_INSTANCE_ATTRS;
use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacements;
use crate::gpu::pipeline::quad_pipeline::cutout_plan::{BakeTable, CornerTables, CutoutPlan};
use crate::gpu::resource::dynamic_buffer::DynamicBuffer;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::pipeline_recipe::{self, PipelineRecipe, vertex_attr};
use crate::gpu::resource::shelf_packer::ShelfPacker;
use crate::gpu::resource::staging_target::StagingTarget;
use crate::primitives::geometry::urect::URect;
use bytemuck::{Pod, Zeroable};
use glam::{IVec2, UVec2, Vec2};
use std::mem::offset_of;

#[cfg(feature = "internals")]
pub(crate) mod bench;

/// The bake pipeline and this frame's tables; where each key's table sits is the backend's
/// [`CutoutPlacements`].
#[derive(Debug)]
pub(crate) struct CutoutTables {
    bake_pipeline: wgpu::RenderPipeline,
    tables: DynamicBuffer<BakeInstance>,
    corners: DynamicBuffer<CornerTables>,
    bakes: Vec<BakeTable>,
    instances: Vec<BakeInstance>,
    /// What the device's passes move; picks whether a bake draws onto its page or, where a pass
    /// moves its whole target, into [`Self::staging`] and is copied.
    traffic: PassTraffic,
    staging: StagingTarget,
    staging_packer: ShelfPacker,
    copies: Vec<StagedBake>,
}

/// One table a bake draws, with the shift and target size that map its texels to clip space.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct BakeInstance {
    table: BakeTable,
    to_target: IVec2,
    target_size: Vec2,
}

impl BakeInstance {
    const fn page(&self) -> usize {
        CutoutPlan::table_page(self.table.table)
    }
}

/// One bake a staging device drew into its staging target: its round, its texels there, and where
/// they land on the page.
#[derive(Clone, Copy, Debug)]
struct StagedBake {
    round: u32,
    from: URect,
    page: usize,
    at: UVec2,
}

impl CutoutTables {
    pub(crate) fn new(gpu: &Gpu, shader: &wgpu::ShaderModule) -> Self {
        let bake_layout = gpu.pipeline_layout("palantir.quad.cutouts.pl", &[]);
        let bake_pipeline = PipelineRecipe {
            vertex_entry: "vs_cutout_bake",
            vertex_buffers: &[Some(BAKE_LAYOUT)],
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            fragment_entry: "fs_cutout_bake",
            color_writes: wgpu::ColorWrites::RED,
            blend: None,
            ..PipelineRecipe::color(
                "palantir.quad.cutouts.bake",
                shader,
                &bake_layout,
                atlas_textures::texture_format(AtlasFormat::R8),
            )
        }
        .build(gpu)
        .pipeline;
        Self {
            bake_pipeline,
            tables: DynamicBuffer::vertex(gpu, "palantir.quad.cutouts.tables", 16),
            corners: DynamicBuffer::vertex(gpu, "palantir.quad.cutouts.corners", 256),
            bakes: Vec::new(),
            instances: Vec::new(),
            traffic: gpu.pass_traffic(),
            staging: StagingTarget::new(
                "palantir.quad.cutouts.staging",
                atlas_textures::texture_format(AtlasFormat::R8),
            ),
            staging_packer: ShelfPacker::new(0),
            copies: Vec::new(),
        }
    }

    /// The per-instance stream `vs_shadow` reads at location 9.
    pub(crate) const CORNER_LAYOUT: wgpu::VertexBufferLayout<'static> =
        pipeline_recipe::vertex_layout(
            size_of::<CornerTables>(),
            wgpu::VertexStepMode::Instance,
            &CORNER_ATTRS,
        );

    /// Uploads `plan`'s corner tables and bakes what its tables the mask pages lack, on `ctx`'s
    /// encoder after the pool's commit and before the shadow pass.
    pub(crate) fn prepare(
        &mut self,
        ctx: &mut GpuCtx<'_>,
        plan: &CutoutPlan,
        placements: &mut CutoutPlacements,
        textures: &AtlasTextures,
    ) {
        self.corners.upload_instances(ctx, plan.corners());
        placements.bakes(plan.tables(), &mut self.bakes);
        self.bake(ctx, textures);
    }

    /// Bakes [`Self::bakes`] into their pages as the device's passes move their targets: a pass
    /// a page, loading what the page holds around the draws; or, where a pass moves its whole
    /// target, a pass over the staging target a round fits and a copy each onto its page
    /// (`StagingTarget`). The staging and the instances step down with frames that bake nothing
    /// too.
    fn bake(&mut self, ctx: &mut GpuCtx<'_>, textures: &AtlasTextures) {
        if self.traffic == PassTraffic::WholeTarget {
            self.plan_staging(ctx.gpu);
        }
        self.staging.decay(ctx.gpu, ctx.frame);
        if self.bakes.is_empty() {
            self.tables.upload_instances(ctx, &[]);
            return;
        }
        match self.traffic {
            PassTraffic::Drawn => self.bake_onto_pages(ctx, textures),
            PassTraffic::WholeTarget => self.bake_staged(ctx, textures),
        }
    }

    fn bake_onto_pages(&mut self, ctx: &mut GpuCtx<'_>, textures: &AtlasTextures) {
        let page_texture = |page: usize| {
            textures
                .page_texture(AtlasFormat::R8, page)
                .expect("a placed table's page was committed")
        };
        self.instances.clear();
        self.instances.extend(self.bakes.iter().map(|&table| {
            let page = CutoutPlan::table_page(table.table);
            BakeInstance {
                table,
                to_target: IVec2::ZERO,
                target_size: Vec2::splat(page_texture(page).width() as f32),
            }
        }));
        self.instances.sort_unstable_by_key(BakeInstance::page);
        self.tables.upload_instances(ctx, &self.instances);
        let views = textures.views(AtlasFormat::R8);
        let mut start = 0;
        for run in self.instances.chunk_by(|a, b| a.page() == b.page()) {
            let end = start + run.len() as u32;
            let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("palantir.quad.cutouts.bake"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: views[run[0].page()],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.bake_pipeline);
            pass.set_vertex_buffer(0, self.tables.buffer.slice(..));
            pass.draw(0..4, start..end);
            start = end;
        }
    }

    /// Places each bake in the staging target in rounds that fit the device's edge, into
    /// [`Self::copies`], and reserves the staging for the largest.
    fn plan_staging(&mut self, gpu: &Gpu) {
        self.copies.clear();
        if self.bakes.is_empty() {
            return;
        }
        let edge = gpu.max_texture_dimension().get();
        self.staging_packer
            .reset(u16::try_from(edge).unwrap_or(u16::MAX));
        let mut round = 0;
        let mut extent = UVec2::ZERO;
        for bake in &self.bakes {
            let size = bake.hi - bake.lo;
            let place = self.staging_packer.allocate(size).unwrap_or_else(|| {
                round += 1;
                self.staging_packer.clear();
                self.staging_packer
                    .allocate(size)
                    .expect("a table fits a mask page, which the device's edge holds")
            });
            let from = URect {
                min: place.as_uvec2(),
                size: size.as_uvec2(),
            };
            extent = extent.max(from.max());
            self.copies.push(StagedBake {
                round,
                from,
                page: CutoutPlan::table_page(bake.table),
                at: CutoutPlan::table_origin(bake.table) + bake.lo.as_uvec2(),
            });
        }
        self.staging.reserve(gpu, extent);
    }

    fn bake_staged(&mut self, ctx: &mut GpuCtx<'_>, textures: &AtlasTextures) {
        let target_size = self.staging.size().as_vec2();
        self.instances.clear();
        self.instances
            .extend(
                self.bakes
                    .iter()
                    .zip(&self.copies)
                    .map(|(&table, copy)| BakeInstance {
                        table,
                        to_target: copy.from.min.as_ivec2() - copy.at.as_ivec2(),
                        target_size,
                    }),
            );
        self.tables.upload_instances(ctx, &self.instances);
        let mut start = 0;
        for round in self.copies.chunk_by(|a, b| a.round == b.round) {
            let end = start + round.len() as u32;
            {
                let mut pass = self.staging.begin_pass(ctx.encoder);
                pass.set_pipeline(&self.bake_pipeline);
                pass.set_vertex_buffer(0, self.tables.buffer.slice(..));
                pass.draw(0..4, start..end);
            }
            for copy in round {
                let page = textures
                    .page_texture(AtlasFormat::R8, copy.page)
                    .expect("a placed table's page was committed");
                self.staging.copy_to(ctx.encoder, copy.from, page, copy.at);
            }
            start = end;
        }
    }

    pub(crate) fn bind<'a>(&'a self, rec: &mut PassRecorder<'a>, atlas: &'a wgpu::BindGroup) {
        rec.group(ATLAS_GROUP, atlas);
        rec.vertex(1, &self.corners.buffer);
    }
}

const BAKE_ATTRS: [wgpu::VertexAttribute; 7] = [
    vertex_attr(
        0,
        wgpu::VertexFormat::Uint32,
        offset_of!(BakeInstance, table.table),
    ),
    vertex_attr(
        1,
        wgpu::VertexFormat::Float32,
        offset_of!(BakeInstance, table.r),
    ),
    vertex_attr(
        2,
        wgpu::VertexFormat::Float32,
        offset_of!(BakeInstance, table.sigma),
    ),
    vertex_attr(
        3,
        wgpu::VertexFormat::Uint16x2,
        offset_of!(BakeInstance, table.lo),
    ),
    vertex_attr(
        4,
        wgpu::VertexFormat::Uint16x2,
        offset_of!(BakeInstance, table.hi),
    ),
    vertex_attr(
        5,
        wgpu::VertexFormat::Sint32x2,
        offset_of!(BakeInstance, to_target),
    ),
    vertex_attr(
        6,
        wgpu::VertexFormat::Float32x2,
        offset_of!(BakeInstance, target_size),
    ),
];

const BAKE_LAYOUT: wgpu::VertexBufferLayout<'static> = pipeline_recipe::vertex_layout(
    size_of::<BakeInstance>(),
    wgpu::VertexStepMode::Instance,
    &BAKE_ATTRS,
);

const CORNER_ATTRS: [wgpu::VertexAttribute; 1] = [vertex_attr(
    SHADOW_INSTANCE_ATTRS.len() as u32,
    wgpu::VertexFormat::Uint32x4,
    offset_of!(CornerTables, 0),
)];

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::pipeline::quad_pipeline::cutout_tables::CutoutTables;
    use crate::gpu::resource::staging_target::StagingTarget;

    impl CutoutTables {
        pub(crate) const fn staging(&self) -> &StagingTarget {
            &self.staging
        }
    }
}

#[cfg(test)]
mod tests;
