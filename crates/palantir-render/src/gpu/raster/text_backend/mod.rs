//! Glyph atlas and text render pipeline.
//!
//! - Linear premultiplied end to end: the shader writes `vec4(rgb*a, a)` with
//!   `PREMULTIPLIED_ALPHA_BLENDING`; no sRGB round-trip.
//! - An unturned run's quads clip to its bounds on the CPU ([`RasterPass::clip_since`]) after a
//!   y-range pre-cull, where an edge cuts it or a rounded clip reaches it; a turned run takes its
//!   batch's scissor.
//! - Glyphs live in the atlas pool beside the icons (`gpu::atlas`), drawn through the one atlas
//!   group over its mask and color pages; a grow keeps every rectangle, so no re-rasterization.
//! - Glyph uploads are staged and flushed after the pool's commit, because `queue.write_texture`
//!   runs before encoder commands and a grow's copy could clobber it.
//! - The shader reads texels by index, so a grow changes only the bind group.

pub(crate) mod encode;
mod encoded_counters;

use crate::device::gpu::Gpu;
use crate::gpu::atlas::AtlasPool;
use crate::gpu::atlas::atlas_textures::AtlasTextures;
use crate::gpu::pipeline::pass_recorder::PassRecorder;
use crate::gpu::pipeline::raster_pipeline::RasterPipelinePair;
use crate::gpu::raster::raster_pass::{RasterPass, RasterTenant};
use crate::gpu::raster::text_backend::encode::encoder::TextEncoder;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::renderer::render_buffer::text_draw_row::TextDrawRow;
use palantir_core::parts::{InternedText, ShaperParts};
use palantir_core::{GlyphRasterKey, TextShaper};

/// One text batch to prepare: its rows, the frame's raster scale, and the text they resolve against.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextBatchInput<'a> {
    /// The batch's index in the frame; batches arrive in order.
    pub idx: usize,
    pub runs: &'a [TextDrawRow],
    pub scale: f32,
    pub interned_text: InternedText<'a>,
}

#[derive(Debug)]
pub(crate) struct TextBackend {
    shaper: TextShaper,
    encoder: TextEncoder,
    pub pass: RasterPass<GlyphRasterKey>,
}

impl TextBackend {
    /// Build the format-independent text resources; per-format pipelines come from
    /// [`FormatPipelines`](crate::gpu::pipeline::format_pipelines::FormatPipelines).
    pub(crate) fn new(gpu: &Gpu, shaper: TextShaper) -> Self {
        Self {
            shaper,
            encoder: TextEncoder::default(),
            pass: RasterPass::new(gpu, RasterTenant::Glyphs),
        }
    }

    /// Append-mode prepare: the batch's runs into the batch it opens ([`TextEncoder::encode_batch`]).
    pub(crate) fn prepare_batch(&mut self, pool: &mut AtlasPool, batch: TextBatchInput<'_>) {
        self.pass.open_batch(batch.idx);
        self.encoder
            .encode_batch(pool, &mut self.pass, &self.shaper, batch);
    }

    /// The shaper this backend encodes against, lent to a `GpuView` through
    /// [`GpuInitCtx`](palantir_core::GpuInitCtx).
    pub(crate) const fn shaper(&self) -> &TextShaper {
        &self.shaper
    }

    /// Drop the keys of the glyphs the pool evicted since the last drain.
    pub(crate) fn drop_evicted(&mut self, pool: &mut AtlasPool) {
        self.pass.atlas.drop_evicted(pool);
    }

    /// Frame teardown for every submit, even one with no text batch, after its drain: encoded runs
    /// age on the shaper's clock, and non-drawing glyph entries on `pool`'s display frames.
    pub(crate) fn end_frame(&mut self, pool: &AtlasPool) {
        self.pass.end_frame(pool.frame());
        self.encoder
            .end_frame(ShaperParts::of(&self.shaper).frame());
    }

    /// Whether this frame turns a glyph, which draws through the spun raster pipeline.
    pub(crate) const fn turns_rasters(&self) -> bool {
        self.pass.turns()
    }

    /// Upload this frame's quads and any rasters queued for the pool's pages, after its commit.
    pub(crate) fn flush(&mut self, ctx: &mut GpuCtx<'_>, textures: &AtlasTextures) {
        self.pass.flush(ctx, textures);
    }

    /// [`RasterPass::purge`].
    pub(crate) fn purge(&mut self) {
        self.pass.purge();
    }

    pub(crate) fn render_batch<'a>(
        &'a self,
        rec: &mut PassRecorder<'a>,
        batch_idx: usize,
        pipelines: RasterPipelinePair<'a>,
    ) {
        self.pass.render_batch(rec, batch_idx, pipelines);
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::atlas::AtlasPool;
    use crate::gpu::raster::text_backend::TextBackend;
    use palantir_core::parts::ShaperParts;

    impl TextBackend {
        /// One frame boundary as a window's submit and its next record pass drive it, for harnesses
        /// with no `Ui`: the drain and this side's sweep at the clock the frame prepared at, then
        /// the shared text clock ticks.
        pub(crate) fn tick_frame(&mut self, pool: &mut AtlasPool) {
            self.drop_evicted(pool);
            self.end_frame(pool);
            ShaperParts::of(&self.shaper).tick_frame();
        }

        /// [`Self::tick_frame`] of a frame that never flushed: its queued rasters go with it.
        pub(crate) fn tick_unflushed_frame(&mut self, pool: &mut AtlasPool) {
            self.tick_frame(pool);
            self.pass.discard_uploads();
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::gpu::raster::raster_atlas::counters::AtlasCounts;
    use crate::gpu::raster::text_backend::TextBackend;

    impl TextBackend {
        /// The glyph atlas's eviction and growth counts so far.
        pub(crate) const fn atlas_counts(&self) -> AtlasCounts {
            *self.pass.atlas.counters.get()
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod bench;

#[cfg(test)]
mod tests;
