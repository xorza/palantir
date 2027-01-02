//! Icon render pass: a [`RasterPass`] filled from resvg instead of the glyph rasterizer.
//!
//! The atlas-to-draw machinery lives on `RasterPass`, shared with text. Here: the loaded sets and
//! the SVG rasterizer. Misses rasterize inline, like a glyph miss, because this is the first point
//! where the icon's true device size is known (display scale and ancestor transforms folded in): a
//! raster warmed earlier would have to guess it, and one deferred would leave the frame without the
//! icon.

use crate::device::gpu::Gpu;
use crate::gpu::atlas::AtlasPool;
use crate::gpu::atlas::tenant::Tenant;
use crate::gpu::pipeline::raster_pipeline::raster_quad::RasterQuad;
use crate::gpu::raster::raster_atlas::Found;
use crate::gpu::raster::raster_pass::{Filed, RasterPass, RasterPassSpec};
use crate::renderer::render_buffer::icon_draw_row::IconDrawRow;
use palantir_core::parts::{IconRasterKey, IconRasterizer, IconRegistry};

const ICON_PASS: RasterPassSpec = RasterPassSpec {
    tenant: Tenant::Icons,
    label: "palantir.icon",
    flat_label: "palantir.icon.vertex_buf",
    spun_label: "palantir.icon.spun_vertex_buf",
    initial_instances: 256,
};

#[derive(Debug)]
pub(crate) struct IconBackend {
    pub pass: RasterPass<IconRasterKey>,
    rasterizer: IconRasterizer,
    /// The sets the `Ui` side has loaded; shared so a set loaded on frame N rasterizes on frame N.
    icons: IconRegistry,
}

impl IconBackend {
    pub(crate) fn new(gpu: &Gpu, icons: IconRegistry) -> Self {
        Self {
            pass: RasterPass::new(gpu, ICON_PASS),
            rasterizer: IconRasterizer::default(),
            icons,
        }
    }

    pub(crate) fn prepare_batch(
        &mut self,
        pool: &mut AtlasPool,
        batch_idx: usize,
        rows: &[IconDrawRow],
    ) {
        self.pass.open_batch(batch_idx);
        for row in rows {
            let Some(Found::Raster(slot)) = self.find(pool, row.key) else {
                continue;
            };
            let mut quad = RasterQuad {
                clip: row.clip,
                ..slot.quad_sized(row.origin, row.size, row.color)
            };
            if row.desaturate {
                quad.uv_and_kind |= RasterQuad::DESATURATE;
            }
            let start = self.pass.instance_count();
            self.pass.push(quad);
            if let Some(spin) = row.spin {
                self.pass.turn_since(start, spin, row.clip);
            }
        }
    }

    /// What `key` draws, rasterizing and filing it on a miss, as a glyph's run does. `None` where
    /// this frame's items fill the atlas at its ceiling, tried again next frame.
    fn find(&mut self, pool: &mut AtlasPool, key: IconRasterKey) -> Option<Found> {
        if let Some(found) = self.pass.atlas.find(pool, &key) {
            return Some(found);
        }
        let table = self.icons.get(key.icon.set);
        match self
            .pass
            .file(pool, key, self.rasterizer.rasterize(&table, key).into())
        {
            Filed::Found(found) => Some(found),
            Filed::Full => None,
        }
    }

    /// Unload what a released icon set left behind, then hand the frame boundary to the pass, its
    /// entries that draw nothing aging on `pool`'s display frames; runs for every submit, after its
    /// drain.
    pub(crate) fn end_frame(&mut self, pool: &mut AtlasPool) {
        {
            // Destructured so the drain closure can borrow the caches mutably.
            let Self {
                icons,
                rasterizer,
                pass,
                ..
            } = self;
            // Both stores key on `IconSetId`: one pass over each.
            icons.drain_released(|sets| {
                rasterizer.forget_sets(sets);
                pass.atlas.forget(pool, |key| !sets.contains(&key.icon.set));
            });
        }
        self.pass.end_frame(pool.frame());
    }
}

#[cfg(test)]
mod tests;
