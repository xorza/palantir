//! The pipelines of the effects a host loaded, built where a use becomes known.

use crate::device::ahead_builds::AheadBuilds;
use crate::device::gpu::Gpu;
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping, VariantTarget};
use crate::gpu::pipeline::effect_pipeline::effect_device::{EffectBuild, EffectDevice};
use crate::gpu::resource::build_cell::BuildCell;
use crate::gpu::resource::pipeline_recipe::Pipeline;
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::renderer::render_buffer::effect_draw_row::EffectKey;
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::renderer::render_buffer::template_cover::TemplateCover;
use palantir_core::parts::{
    BitSet, ChangesSince, EffectChange, EffectId, EffectModule, EffectRegistry, KindId,
    LoadedModules, Worker,
};
use std::iter;

/// The pipelines a backend draws effects with, on its device. It reads the host's
/// [`EffectRegistry`] and builds the pipelines some use wants: the box form of an effect a load
/// wants and of each effect a window's themes name, and the form of each draw a frame holds. What a
/// frame draws builds at the start of its GPU phase ([`Self::prepare`]), before any pass, so no
/// effect shows late; the rest on the host's worker after it ([`Self::build_ahead`]), or in that
/// frame too on a host with none. A theme's effects so build before a press can reach them, and
/// nothing builds that no use wants, as a pipeline-state cache with a warm-up does (Unity's
/// `ShaderVariantCollection.WarmUp`, Unreal's PSO precaching). Refused: building at the load or the
/// theme set, which a later one replaces for nothing; at the first press, which stutters, the
/// reason Flutter wrote Impeller; every form at a want, two pipelines where a press and a material
/// draw a box. Cost: an effect's first triangle builds at the frame that draws it.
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
    /// validation per effect, which costs about what a pipeline does; empty again at a reload.
    shaders: Vec<BuildCell<wgpu::ShaderModule>>,
    /// The forms some use wanted, at each key's [`EffectKey::slot`].
    wanted: BitSet,
    /// The wanted forms some format may lack, which the next [`Self::prepare`] or
    /// [`Self::build_ahead`] sees to.
    pending: Vec<EffectKey>,
    since: ChangesSince,
}

/// Every pipeline one format draws effects with, at each key's [`EffectKey::slot`].
#[doc(hidden)]
#[derive(Debug)]
pub struct FormatEffects {
    format: wgpu::TextureFormat,
    pub effects: Vec<ClipVariant>,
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

    /// Makes room for a new `format`, which lacks every wanted form, before the frame that paints
    /// it.
    pub(crate) fn note_format(&mut self, effects: &EffectRegistry, format: wgpu::TextureFormat) {
        self.read(effects);
        if self.for_format(format).is_some() {
            return;
        }
        let slots = self.kinds.len() * EffectKey::FORMS;
        self.formats.push(FormatEffects {
            format,
            effects: iter::repeat_with(ClipVariant::default)
                .take(slots)
                .collect(),
        });
        self.pending.clear();
        self.pending
            .extend(self.wanted.ones().map(EffectKey::of_slot));
    }

    /// The start of a frame's GPU phase: reads what `effects` changed, wants each key of `keys`,
    /// the frame's draws, and builds what they lack for `target`; all that is wanted, for every
    /// format, where no worker does (`ahead`).
    pub(crate) fn prepare(
        &mut self,
        gpu: &Gpu,
        effects: &EffectRegistry,
        keys: &[EffectKey],
        target: VariantTarget,
        ahead: AheadBuilds,
    ) {
        self.read(effects);
        for &key in keys {
            self.want(key);
        }
        if ahead == AheadBuilds::UpFront && !self.pending.is_empty() {
            fill(gpu, &self.lacking(&effects.modules()).collect::<Vec<_>>());
            self.pending.clear();
        }
        let VariantTarget { format, clipping } = target;
        let drawn = self
            .for_format(format)
            .expect("a window notes its target's format before it records");
        let mut lacking: Vec<EffectKey> = Vec::new();
        for &key in keys {
            let built = drawn.effects[key.slot()].cell(clipping).get().is_some();
            if !built && !lacking.contains(&key) {
                lacking.push(key);
            }
        }
        if !lacking.is_empty() {
            let modules = effects.modules();
            let builds = lacking
                .into_iter()
                .filter_map(|key| self.build_of(modules.get(key.effect), drawn, key, clipping));
            fill(gpu, &builds.collect::<Vec<_>>());
        }
    }

    /// Queues on `worker` every wanted form some format lacks.
    pub(crate) fn build_ahead(&mut self, gpu: &Gpu, effects: &EffectRegistry, worker: &Worker) {
        self.read(effects);
        if self.pending.is_empty() {
            return;
        }
        for (cell, build) in self.lacking(&effects.modules()) {
            let gpu = gpu.clone();
            cell.build_ahead(worker, move || build.run(&gpu));
        }
        self.pending.clear();
    }

    /// The cells of the pending forms that stand empty, both halves in every format, each with its
    /// build.
    fn lacking<'s>(
        &'s self,
        modules: &'s LoadedModules<'_>,
    ) -> impl Iterator<Item = (&'s BuildCell<Pipeline>, EffectBuild)> {
        self.pending.iter().flat_map(move |&key| {
            let module = modules.get(key.effect);
            self.formats.iter().flat_map(move |format| {
                Clipping::ALL
                    .into_iter()
                    .filter_map(move |clipping| self.build_of(module, format, key, clipping))
            })
        })
    }

    /// The cell of the half `clipping` binds of `key`'s form in `format`, with the build of it from
    /// `module`; `None` where it is built.
    fn build_of<'s>(
        &'s self,
        module: &EffectModule,
        format: &'s FormatEffects,
        key: EffectKey,
        clipping: Clipping,
    ) -> Option<(&'s BuildCell<Pipeline>, EffectBuild)> {
        let cell = format.effects[key.slot()].cell(clipping);
        if cell.get().is_some() {
            return None;
        }
        let target = VariantTarget {
            format: format.format,
            clipping,
        };
        let shader = &self.shaders[key.effect.idx()];
        Some((cell, self.device.build(module, shader, key, target)))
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
    /// and a reloaded one drops its pipelines and wants its forms again.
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
            self.shaders.push(BuildCell::default());
            let slots = self.kinds.len() * EffectKey::FORMS;
            self.wanted.grow(slots);
            for built in &mut self.formats {
                built.effects.resize_with(slots, ClipVariant::default);
            }
            return;
        }
        self.kinds[id.idx()] = kind;
        self.shaders[id.idx()] = BuildCell::default();
        // A reloaded effect's wanted forms drop their pipelines and build the new module at the
        // next prepare.
        let first = EffectKey::FORMS * id.idx();
        for key in (first..first + EffectKey::FORMS).map(EffectKey::of_slot) {
            for built in &mut self.formats {
                built.effects[key.slot()] = ClipVariant::default();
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

/// Fills each cell from its build, side by side where the backend takes it.
fn fill(gpu: &Gpu, builds: &[(&BuildCell<Pipeline>, EffectBuild)]) {
    gpu.pipeline_builds().run(builds, |(cell, build)| {
        cell.get_or_build(|| build.run(gpu));
    });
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
            let built = |format| of(format).cell(clipping).get().is_some();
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
