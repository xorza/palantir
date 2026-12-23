//! [`EffectPipeline`]: the frame's effect instances and parameter words, and the draw of each run
//! of one effect and form through its pipeline. The pipelines live in the [`WgpuEffectStore`],
//! which builds them on use.

pub(crate) mod backdrop_groups;
mod effect_device;
pub(crate) mod wgpu_effect_store;

use crate::common::span::Span;
use crate::effect::contract::{BACKDROPS_GROUP, IMAGES_GROUP, WORDS_GROUP};
use crate::gpu::device::gpu::Gpu;
use crate::gpu::pipeline::effect_pipeline::backdrop_groups::BackdropGroups;
use crate::gpu::pipeline::effect_pipeline::wgpu_effect_store::WgpuEffectStore;
use crate::gpu::pipeline::pass_recorder::PassRecorder;
use crate::gpu::pipeline::runs::Runs;
use crate::gpu::pipeline::shape_template::TemplateIndices;
use crate::gpu::resource::dynamic_buffer::DynamicBuffer;
use crate::gpu::resource::effect_image_groups::{EffectImageGroups, EffectImages};
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::pipeline_recipe::Pipeline;
use crate::gpu::resource::wgpu_image_store::WgpuImageStore;
use crate::primitives::effect::effect_kind::KindId;
use crate::primitives::identity::texture_id::TextureId;
use crate::renderer::render_buffer::effect_draw_row::{EffectInstance, EffectKey};

/// One frame's effects: instances, parameter words, the group the words bind through, and each
/// draw's images. The pipelines are the store's, reached through `PassPipelines`.
#[derive(Debug)]
pub(crate) struct EffectPipeline {
    instances: DynamicBuffer<EffectInstance>,
    words: DynamicBuffer<u32>,
    /// Each draw's images this frame, at its index; scratch.
    images: Vec<EffectImages>,
    group: Option<wgpu::BindGroup>,
    bound: usize,
}

/// One batch of effect draws: the frame's per-draw key and instance columns, this batch's slice,
/// each effect's kind at its id, and the groups for the images and for a backdrop's result
/// (`None` before the first frame with a backdrop).
#[derive(Clone, Copy, Debug)]
pub(crate) struct EffectBatch<'f, 'a> {
    pub(crate) keys: &'f [EffectKey],
    pub(crate) instances: &'f [EffectInstance],
    pub(crate) kinds: &'f [KindId],
    pub(crate) items: Span,
    pub(crate) groups: &'f EffectImageGroups,
    pub(crate) backdrops: Option<BackdropGroups<'f>>,
    pub(crate) indices: &'a TemplateIndices,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct EffectUpload<'a> {
    pub(crate) instances: &'a [EffectInstance],
    pub(crate) images: &'a [Span],
    pub(crate) textures: &'a [TextureId],
    pub(crate) words: &'a [u32],
}

impl EffectPipeline {
    pub(crate) fn new(gpu: &Gpu) -> Self {
        Self {
            instances: DynamicBuffer::vertex(gpu, "palantir.effect.instances", 4),
            words: DynamicBuffer::storage(gpu, "palantir.effect.words", 64),
            images: Vec::new(),
            group: None,
            bound: 0,
        }
    }

    /// Uploads the frame's instances and words and notes each draw's images with the image store.
    pub(crate) fn upload(
        &mut self,
        ctx: &mut GpuCtx<'_>,
        stores: EffectStores<'_>,
        upload: EffectUpload<'_>,
    ) {
        self.instances.upload_instances(ctx, upload.instances);
        self.words.upload_instances(ctx, upload.words);
        self.images.clear();
        self.images.extend(
            upload
                .images
                .iter()
                .map(|span| EffectImages::new(&upload.textures[span.range()])),
        );
        // Neighbors share a set, so each run notes it once.
        stores.images.ensure_effect_groups(
            self.images
                .chunk_by(|a, b| a == b)
                .map(|run| run[0])
                .filter(|set| !set.ids().is_empty()),
            ctx.frame,
        );
        if self.group.is_none() || self.words.capacity() != self.bound {
            self.group = Some(
                ctx.gpu
                    .device
                    .create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("palantir.effect.bg"),
                        layout: &stores.effects.device().group,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.words.buffer.as_entire_binding(),
                        }],
                    }),
            );
            self.bound = self.words.capacity();
        }
    }

    /// Draws one batch, one `draw` per run of one key over one set of images, through its key's
    /// pipeline with its form's vertices (a halo's rim alone). A run whose image is not on the
    /// device is skipped, as an image draw is.
    pub(crate) fn draw_batch<'a>(
        &'a self,
        rec: &mut PassRecorder<'a>,
        pipelines: impl Fn(EffectKey) -> &'a Pipeline,
        EffectBatch {
            keys,
            instances,
            kinds,
            items,
            groups,
            backdrops,
            indices,
        }: EffectBatch<'_, 'a>,
    ) {
        let group = self
            .group
            .as_ref()
            .expect("a frame uploads before it draws");
        rec.vertex(0, &self.instances.buffer);
        // A composite reads its result's texture through a group over it alone, so a draw splits
        // where that changes.
        let key = |i: u32| {
            let key = keys[i as usize];
            let read = (kinds[key.effect.idx()] == KindId::Backdrop)
                .then(|| backdrops?.read_of(instances[i as usize].backdrop_idx))
                .flatten();
            (key, self.images[i as usize], read)
        };
        for run in Runs::new(items, key) {
            let (key, images, read) = run.key;
            let images_group = if images.ids().is_empty() {
                None
            } else {
                let Some(images_group) = groups.get(&images) else {
                    continue;
                };
                Some(images_group)
            };
            let kind = kinds[key.effect.idx()];
            rec.pipeline(pipelines(key));
            rec.group(WORDS_GROUP, group);
            if let Some(images_group) = images_group {
                rec.group_once(IMAGES_GROUP, images_group);
            }
            if kind == KindId::Backdrop {
                let backdrops =
                    backdrops.expect("a frame with a backdrop effect prepares its backdrops");
                rec.group_once(BACKDROPS_GROUP, backdrops.group(read));
            }
            indices.draw(rec, key.form, key.cover, run.instances.u32_range());
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct EffectStores<'a> {
    pub(crate) effects: &'a WgpuEffectStore,
    pub(crate) images: &'a WgpuImageStore,
}

#[cfg(feature = "internals")]
pub(crate) mod bench;
