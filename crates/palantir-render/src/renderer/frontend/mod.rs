//! CPU paint: the [`Encoder`] walks the tree into a [`Composer`] session that fills a
//! `RenderBuffer` (physical-px quads and scissor groups). No GPU handles.

pub(crate) mod composer;
pub(crate) mod drawn;
mod drawn_sink;
pub(crate) mod encoder;
pub(crate) mod paint_sink;
pub(crate) mod payload;

use crate::renderer::backdrop_captures::BackdropTicket;
use crate::renderer::frontend::composer::Composer;
use crate::renderer::frontend::drawn::Drawn;
use crate::renderer::frontend::drawn_sink::DrawnSink;
use crate::renderer::frontend::encoder::Encoder;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::row_table::RowTable;
use palantir_core::WidgetId;
use palantir_core::parts::{
    Cascade, Forest, FrameLayout, FrameStamp, PlaneBackdrop, RecorderParts, RenderPlan,
    TextureLimit, WindowParts, paint, tracy,
};
use palantir_core::widget::Recorder;

/// What a frame builds: the plan it paints by, each backdrop's ticket, planes and backdrops in
/// paint order, and the row table its gradients take rows in.
#[derive(Debug)]
pub struct BuildPlan<'a> {
    pub render: RenderPlan,
    pub backdrops: &'a [Option<BackdropTicket>],
    pub rows: &'a mut RowTable,
}

#[derive(Clone, Copy, Debug)]
pub struct FrameScene<'a> {
    pub forest: &'a Forest,
    pub layout: &'a FrameLayout,
    pub cascade: &'a Cascade,
    /// The display and time; the time drives backend `GpuView` frame deltas.
    pub stamp: FrameStamp,
}

impl<'a> FrameScene<'a> {
    /// The scene `recorder` last recorded.
    pub const fn of(recorder: &'a Recorder) -> Self {
        let RecorderParts { window, forest, .. } = RecorderParts::of(recorder);
        let window = WindowParts::of(window);
        Self {
            forest,
            layout: &window.input.arranged.layout,
            cascade: &window.input.arranged.cascade,
            stamp: window.clock.stamp(),
        }
    }

    /// What the widget `id` and all under it drew, in paint order; empty for one the scene does
    /// not hold.
    pub fn drawn(&self, id: WidgetId) -> Vec<Drawn> {
        let Some(at) = self.cascade.endpoint(id) else {
            return Vec::new();
        };
        let mut sink = DrawnSink::new(&self.forest.record_store, self.stamp.display.logical_rect());
        Encoder::default().encode_widget(self, at, &mut sink);
        sink.into_drawn()
    }

    /// How many paint rows draw on the surface, over every plane: a child marker draws nothing,
    /// and a frame culls a row off the surface however it repaints.
    pub fn visible_row_count(&self) -> usize {
        let surface = self.stamp.display.logical_rect();
        self.forest
            .trees
            .iter_paint_order()
            .map(|(plane, _)| {
                paint::screens(&self.cascade.planes[plane].paint_arena.rows)
                    .filter(|screen| screen.intersects(surface))
                    .count()
            })
            .sum()
    }

    /// The share of the surface the scene's backdrop footprints hold, each backdrop's counted
    /// alone, so backdrops that overlap can read past one.
    pub fn backdrop_share(&self) -> f32 {
        let surface = self.stamp.display.logical_rect();
        let area: f32 = self
            .backdrops()
            .map(|backdrop| backdrop.footprint.clamp_to(surface).area())
            .sum();
        area / surface.area()
    }

    /// The scene's backdrops, planes and backdrops in paint order.
    pub fn backdrops(&self) -> impl Iterator<Item = &PlaneBackdrop> {
        self.forest
            .trees
            .iter_paint_order()
            .flat_map(|(plane, _)| &self.cascade.planes[plane].backdrops)
    }
}

/// CPU paint stage: tree to composed buffer, reused serially across window drivers.
#[derive(Debug)]
pub struct Frontend {
    encoder: Encoder,
    composer: Composer,
    buffer: RenderBuffer,
}

impl Default for Frontend {
    fn default() -> Self {
        Self::new()
    }
}

impl Frontend {
    /// The draw list the last build made.
    pub const fn buffer(&self) -> &RenderBuffer {
        &self.buffer
    }

    /// A frontend with no device yet, whose `Composer` downsamples no `GpuView`.
    pub fn new() -> Self {
        Self {
            encoder: Encoder::default(),
            composer: Composer::default(),
            buffer: RenderBuffer::new(),
        }
    }

    /// The CPU side of a device attach, at startup and after a loss alike: the device's
    /// `texture_limit` caps `GpuView` target sizes.
    pub const fn attach_device(&mut self, texture_limit: TextureLimit) {
        self.composer.attach_device(texture_limit);
    }

    pub fn build(&mut self, scene: FrameScene<'_>, plan: BuildPlan<'_>) {
        tracy::zone!();
        let mut sink =
            self.composer
                .begin(scene.stamp, &scene.forest.record_store, &mut self.buffer);
        self.encoder.encode(&scene, plan, &mut sink);
        sink.finish();
        self.buffer
            .live_backdrops
            .clone_from(&scene.cascade.backdrop_keys);
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use palantir_core::parts::TextureLimit;
    use std::num::NonZeroU32;

    /// No `wgpu::Device` to query; 8192 is `wgpu::Limits::default`'s `max_texture_dimension_2d`.
    pub(crate) const TEST_TEXTURE_LIMIT: TextureLimit =
        TextureLimit::from_device(NonZeroU32::new(8192).unwrap());
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::renderer::frontend::composer::paint_order::suite_internals::GroupCloses;
    use crate::renderer::frontend::drawn::Drawn;
    use crate::renderer::frontend::drawn_sink::DrawnSink;
    use crate::renderer::frontend::encoder::Encoder;
    use crate::renderer::frontend::internals::TEST_TEXTURE_LIMIT;
    use crate::renderer::frontend::{BuildPlan, FrameScene, Frontend};
    use crate::renderer::row_table::RowTable;
    use palantir_core::parts::RenderPlan;

    impl FrameScene<'_> {
        /// What every widget drew, by the walk a painted frame takes.
        pub fn drawn_whole(self, plan: RenderPlan) -> Vec<Drawn> {
            let mut sink =
                DrawnSink::new(&self.forest.record_store, self.stamp.display.logical_rect());
            Encoder::default().encode_capturing(self, plan, &mut RowTable::default(), &mut sink);
            sink.into_drawn()
        }
    }

    impl Frontend {
        /// A frontend attached at `TEST_TEXTURE_LIMIT`.
        pub fn for_test() -> Self {
            let mut frontend = Self::new();
            frontend.attach_device(TEST_TEXTURE_LIMIT);
            frontend
        }

        /// Build `scene` by `render`, which holds no backdrop, its gradients in a row table of
        /// their own.
        pub fn build_alone(&mut self, scene: FrameScene<'_>, render: RenderPlan) {
            self.build(
                scene,
                BuildPlan {
                    render,
                    backdrops: &[],
                    rows: &mut RowTable::default(),
                },
            );
        }

        /// Why the groups of the last build's draw list closed.
        pub const fn group_closes(&self) -> GroupCloses {
            self.composer.group_closes()
        }

        /// Leaves out `buffer`, the composed frame the backend reads.
        pub fn scratch_bytes(&self) -> usize {
            let Self {
                encoder,
                composer,
                buffer: _,
            } = self;
            encoder.scratch_bytes() + composer.scratch_bytes()
        }
    }
}
