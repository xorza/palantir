//! The pipelines of the effects a host loaded, built where a use becomes known.

use crate::device::gpu::Gpu;
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
use crate::gpu::pipeline::effect_pipeline::effect_device::{EffectDevice, EffectTarget};
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::renderer::render_buffer::effect_draw_row::EffectKey;
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::renderer::render_buffer::template_cover::TemplateCover;
use palantir_core::parts::{BitSet, ChangesSince, EffectChange, EffectId, EffectRegistry, KindId};
use std::mem;

/// The pipelines a backend draws effects with, on its device. It reads the host's
/// [`EffectRegistry`] and builds the pipelines some use wants at one place, the start of a
/// frame's GPU phase ([`Self::prepare`]), before any pass: the box form of an effect a load wants
/// and of each effect a window's themes name, and the form of each draw a frame holds. A theme's
/// effects so build before a press can reach them, and nothing builds that no use wants, as a
/// pipeline-state cache with a warm-up does (Unity's `ShaderVariantCollection.WarmUp`, Unreal's
/// PSO precaching). Refused: building at the load or the theme set, which a later one replaces
/// for nothing; at the first press, which stutters, the reason Flutter wrote Impeller; on a
/// worker, which shows an effect late; every form at a want, two pipelines where a press and a
/// material draw a box. Cost: an effect's first triangle builds at the frame that draws it.
///
/// Each wanted form builds both halves of its [`ClipVariant`], as
/// [`FormatPipelines`](crate::gpu::pipeline::format_pipelines::FormatPipelines) does and for its
/// reason.
///
/// A wanted form stays built for every format. The store lives as long as its device; one on a
/// new device reads every effect and want the registry holds. Refused: a store the registry
/// pushes into, shared through an `Rc`, which held a second copy of every module.
#[doc(hidden)]
#[derive(Debug)]
pub struct WgpuEffectStore {
    device: EffectDevice,
    /// One per format, in the order each was first drawn to: a frame reads one format's
    /// pipelines whole. Refused: a table per effect over formats, which a frame reads one entry a
    /// row of; one flat table, which a new format reshapes.
    pub formats: Vec<FormatEffects>,
    pub kinds: Vec<KindId>,
    /// Each loaded effect's compiled text, at its id, once a form builds: one parse and
    /// validation per effect, which costs about what a pipeline does; dropped at a reload.
    shaders: Vec<Option<wgpu::ShaderModule>>,
    /// The forms some use wanted, at each key's [`EffectKey::slot`].
    wanted: BitSet,
    /// The wanted forms the next [`Self::prepare`] builds.
    pending: Vec<EffectKey>,
    since: ChangesSince,
}

/// Every pipeline one format draws effects with: [`ClipVariant::NONE`] where none is built.
#[doc(hidden)]
#[derive(Debug)]
pub struct FormatEffects {
    format: wgpu::TextureFormat,
    pub effects: Vec<ClipVariant>,
}

/// One half of a wanted form's pipeline, for the format at `format` of
/// [`WgpuEffectStore::formats`].
#[derive(Clone, Copy, Debug)]
struct EffectBuild {
    key: EffectKey,
    format: usize,
    clipping: Clipping,
}

impl WgpuEffectStore {
    pub(crate) fn new(gpu: &Gpu, binding: &TextureBinding) -> Self {
        Self {
            device: EffectDevice::new(gpu, binding),
            formats: Vec::new(),
            kinds: Vec::new(),
            shaders: Vec::new(),
            wanted: BitSet::new(),
            pending: Vec::new(),
            since: ChangesSince::Start,
        }
    }

    /// Builds every wanted form for a new `format` before the frame that paints it.
    pub(crate) fn ensure_format(
        &mut self,
        gpu: &Gpu,
        effects: &EffectRegistry,
        format: wgpu::TextureFormat,
    ) {
        self.read(effects);
        if self.for_format(format).is_some() {
            return;
        }
        self.formats.push(FormatEffects {
            format,
            effects: vec![ClipVariant::NONE; self.kinds.len() * EffectKey::FORMS],
        });
        let wanted: Vec<EffectKey> = self.wanted.ones().map(EffectKey::of_slot).collect();
        self.build(gpu, effects, &wanted);
    }

    /// The start of a frame's GPU phase: reads what `effects` changed, wants each key of `keys`,
    /// the frame's draws, and builds what the wanted forms lack for each format.
    pub(crate) fn prepare(&mut self, gpu: &Gpu, effects: &EffectRegistry, keys: &[EffectKey]) {
        self.read(effects);
        for &key in keys {
            self.want(key);
        }
        if self.pending.is_empty() {
            return;
        }
        let pending = mem::take(&mut self.pending);
        self.build(gpu, effects, &pending);
    }

    /// Builds what every format lacks of `keys`.
    fn build(&mut self, gpu: &Gpu, effects: &EffectRegistry, keys: &[EffectKey]) {
        let modules = effects.modules();
        let mut missing = Vec::new();
        for &key in keys {
            for (format, built) in self.formats.iter().enumerate() {
                let variant = &built.effects[key.slot()];
                missing.extend(
                    Clipping::ALL
                        .into_iter()
                        .filter(|&clipping| !variant.is_built(clipping))
                        .map(|clipping| EffectBuild {
                            key,
                            format,
                            clipping,
                        }),
                );
            }
        }
        for EffectBuild { key, .. } in &missing {
            self.shaders[key.effect.idx()].get_or_insert_with(|| {
                EffectDevice::shader(gpu, key.effect, modules.get(key.effect))
            });
        }
        let targets: Vec<EffectTarget<'_>> = missing
            .iter()
            .map(|build| EffectTarget {
                module: modules.get(build.key.effect),
                shader: self.shaders[build.key.effect.idx()]
                    .as_ref()
                    .expect("compiled above"),
                key: build.key,
                format: self.formats[build.format].format,
                clipping: build.clipping,
            })
            .collect();
        let built = gpu
            .pipeline_builds()
            .run(&targets, |&target| self.device.build(gpu, target));
        for (build, pipeline) in missing.into_iter().zip(built) {
            self.formats[build.format].effects[build.key.slot()].place(build.clipping, pipeline);
        }
    }

    /// Whether some use wants an effect that reads what lies under it.
    pub(crate) fn wants_backdrop(&self) -> bool {
        self.wanted
            .ones()
            .any(|slot| self.kinds[EffectKey::of_slot(slot).effect.idx()] == KindId::Backdrop)
    }

    pub(crate) fn for_format(&self, format: wgpu::TextureFormat) -> Option<&FormatEffects> {
        self.formats.iter().find(|built| built.format == format)
    }

    pub(crate) fn kinds(&self) -> &[KindId] {
        &self.kinds
    }

    pub(crate) const fn device(&self) -> &EffectDevice {
        &self.device
    }

    /// Takes what `effects` changed since the last read: a new effect grows every format's table
    /// and a reloaded one drops its pipelines and builds its wanted forms again.
    fn read(&mut self, effects: &EffectRegistry) {
        let since = self.since;
        effects.drain_changes(since, |change| match change {
            EffectChange::Loaded { id, module } => self.load(id, module.kind),
            EffectChange::Wanted(id) => self.want(EffectKey {
                effect: id,
                form: ShapeForm::Box,
                cover: TemplateCover::Whole,
            }),
        });
        self.since = ChangesSince::LastRead;
    }

    fn load(&mut self, id: EffectId, kind: KindId) {
        debug_assert!(
            id.idx() <= self.kinds.len(),
            "the registry hands out ids in order"
        );
        if id.idx() == self.kinds.len() {
            self.kinds.push(kind);
            self.shaders.push(None);
            let slots = self.kinds.len() * EffectKey::FORMS;
            self.wanted.grow(slots);
            for built in &mut self.formats {
                built.effects.resize(slots, ClipVariant::NONE);
            }
            return;
        }
        self.kinds[id.idx()] = kind;
        self.shaders[id.idx()] = None;
        // A reloaded effect's wanted forms drop their pipelines and build the new module at the
        // next prepare.
        let first = EffectKey::FORMS * id.idx();
        for key in (first..first + EffectKey::FORMS).map(EffectKey::of_slot) {
            for built in &mut self.formats {
                built.effects[key.slot()] = ClipVariant::NONE;
            }
            if self.wanted.contains(key.slot()) && !self.pending.contains(&key) {
                self.pending.push(key);
            }
        }
    }

    fn want(&mut self, key: EffectKey) {
        if !self.wanted.put(key.slot()) {
            self.pending.push(key);
        }
    }
}

#[cfg(feature = "suite-internals")]
#[doc(hidden)]
pub(crate) mod suite_internals {
    use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
    use crate::gpu::pipeline::effect_pipeline::wgpu_effect_store::{
        FormatEffects, WgpuEffectStore,
    };
    use crate::renderer::render_buffer::effect_draw_row::EffectKey;
    use crate::renderer::render_buffer::shape_form::ShapeForm;
    use crate::renderer::render_buffer::template_cover::TemplateCover;
    use palantir_core::parts::EffectId;

    impl WgpuEffectStore {
        /// Whether the half `clipping` binds of the pipeline `of` picks is built in every format.
        pub fn built_alike(
            &self,
            of: impl Fn(&FormatEffects) -> &ClipVariant,
            clipping: Clipping,
        ) -> bool {
            let formats = &self.formats;
            assert!(!formats.is_empty(), "a frame drew to a format");
            let built = |format| of(format).is_built(clipping);
            let first = built(&formats[0]);
            assert!(formats.iter().all(|format| built(format) == first));
            first
        }

        /// Whether each loaded effect's pipeline of `form` has the half `clipping` binds built.
        pub fn built_effects(&self, form: ShapeForm, clipping: Clipping) -> Vec<bool> {
            (0..self.kinds.len())
                .map(|idx| {
                    let key = EffectKey {
                        effect: EffectId::from_idx(idx),
                        form,
                        cover: TemplateCover::Whole,
                    };
                    self.built_alike(|format| &format.effects[key.slot()], clipping)
                })
                .collect()
        }
    }
}
