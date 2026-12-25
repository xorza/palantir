//! [`Atlases`]: the atlas pool with its GPU half.

use crate::gpu::atlas::atlas_textures::AtlasTextures;
use crate::gpu::atlas::{AtlasPool, PoolConfig};
use crate::gpu::device::gpu::Gpu;
use crate::gpu::pipeline::atlas_binding::AtlasGroup;
use crate::gpu::resource::gpu_ctx::GpuCtx;

/// The pool, its textures and the group that binds them, committed in one order
/// (`src/gpu/AGENTS.md`, Atlases).
#[derive(Debug)]
pub(super) struct Atlases {
    /// The page lists, which glyphs and icons allocate from, and the gradient rows.
    pub(super) pool: AtlasPool,
    pub(super) textures: AtlasTextures,
    /// What the rasters and the shadows read the pool's mask and color pages through.
    pub(super) group: AtlasGroup,
}

impl Atlases {
    pub(super) fn new(gpu: &Gpu) -> Self {
        let textures = AtlasTextures::new(gpu);
        Self {
            pool: AtlasPool::new(PoolConfig::of_device(
                gpu.max_texture_dimension().get(),
                gpu.pass_traffic(),
            )),
            group: AtlasGroup::new(gpu, &textures),
            textures,
        }
    }

    /// Make the textures follow the pool, a grow's and the moves' copies recorded on `ctx`'s
    /// encoder, then the group over them.
    pub(super) fn commit(&mut self, ctx: &mut GpuCtx<'_>) {
        self.textures.commit(ctx, &mut self.pool);
        self.group.follow(ctx.gpu, &self.textures);
    }
}
