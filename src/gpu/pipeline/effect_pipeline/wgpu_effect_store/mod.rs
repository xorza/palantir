//! The pipelines of the effects a host loaded, built where a use becomes known.

use crate::common::bit_set::BitSet;
use crate::effect::effect_module::EffectModule;
use crate::effect::effect_registry::{ChangesSince, EffectChange, EffectRegistry};
use crate::gpu::device::gpu::Gpu;
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
use crate::gpu::pipeline::effect_pipeline::effect_device::{EffectDevice, EffectTarget};
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::primitives::effect::effect_kind::KindId;
use crate::primitives::identity::effect_id::EffectId;
use crate::renderer::render_buffer::effect_draw_row::EffectKey;
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::renderer::render_buffer::template_cover::TemplateCover;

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
/// Each wanted form builds the half of its [`ClipVariant`] a frame with no rounded clip binds,
/// and the clipped half for every wanted form at once from the first frame that draws a rounded
/// clip. Refused: both halves at the want, which compiles a program an app with no rounded clip
/// never binds. Cost: that first frame builds the clipped half of every wanted form.
///
/// A wanted form stays built for every format. The store lives as long as its device; one on a
/// new device reads every effect and want the registry holds. Refused: a store the registry
/// pushes into, shared through an `Rc`, which held a second copy of every module.
#[derive(Debug)]
pub(crate) struct WgpuEffectStore {
    device: EffectDevice,
    /// One per format, in the order each was first drawn to: a frame reads one format's
    /// pipelines whole. Refused: a table per effect over formats, which a frame reads one entry a
    /// row of; one flat table, which a new format reshapes.
    formats: Vec<FormatEffects>,
    kinds: Vec<KindId>,
    /// Each loaded effect's compiled text, at its id, once a form builds: one parse and
    /// validation per effect, which costs about what a pipeline does; dropped at a reload.
    shaders: Vec<Option<wgpu::ShaderModule>>,
    /// The forms some use wanted, at each key's [`EffectKey::slot`].
    wanted: BitSet,
    /// The wanted forms the next [`Self::prepare`] builds.
    pending: Vec<EffectKey>,
    /// Whether a frame drew rounded clips; from then every wanted form builds the clipped half.
    clipped: bool,
    since: ChangesSince,
}

/// Every pipeline one format draws effects with: [`ClipVariant::NONE`] where none is built.
#[derive(Debug)]
pub(crate) struct FormatEffects {
    format: wgpu::TextureFormat,
    pub(crate) effects: Vec<ClipVariant>,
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
            clipped: false,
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
        let mut built = FormatEffects {
            format,
            effects: vec![ClipVariant::NONE; self.kinds.len() * EffectKey::FORMS],
        };
        let modules = effects.modules();
        for slot in self.wanted.ones() {
            let key = EffectKey::of_slot(slot);
            let module = modules.get(key.effect);
            self.device.ensure(
                gpu,
                &mut built.effects[slot],
                EffectTarget {
                    module,
                    shader: shader(&mut self.shaders, gpu, key.effect, module),
                    key,
                    format,
                    halves: halves(self.clipped),
                },
            );
        }
        self.formats.push(built);
    }

    /// The start of a frame's GPU phase: reads what `effects` changed, wants each key of `keys`,
    /// the frame's draws, and builds every wanted form's missing halves for each format. A frame
    /// of `clipping` [`Clipping::On`] first asks for the clipped half of every wanted form.
    pub(crate) fn prepare(
        &mut self,
        gpu: &Gpu,
        effects: &EffectRegistry,
        keys: &[EffectKey],
        clipping: Clipping,
    ) {
        self.read(effects);
        for &key in keys {
            self.want(key);
        }
        if clipping == Clipping::On && !self.clipped {
            self.clipped = true;
            self.pending.clear();
            self.pending
                .extend(self.wanted.ones().map(EffectKey::of_slot));
        }
        if self.pending.is_empty() {
            return;
        }
        let modules = effects.modules();
        for key in self.pending.drain(..) {
            let module = modules.get(key.effect);
            let shader = shader(&mut self.shaders, gpu, key.effect, module);
            for built in &mut self.formats {
                self.device.ensure(
                    gpu,
                    &mut built.effects[key.slot()],
                    EffectTarget {
                        module,
                        shader,
                        key,
                        format: built.format,
                        halves: halves(self.clipped),
                    },
                );
            }
        }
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

fn shader<'s>(
    shaders: &'s mut [Option<wgpu::ShaderModule>],
    gpu: &Gpu,
    effect: EffectId,
    module: &EffectModule,
) -> &'s wgpu::ShaderModule {
    shaders[effect.idx()].get_or_insert_with(|| EffectDevice::shader(gpu, effect, module))
}

const fn halves(clipped: bool) -> &'static [Clipping] {
    if clipped {
        &[Clipping::Off, Clipping::On]
    } else {
        &[Clipping::Off]
    }
}

#[cfg(test)]
pub(crate) mod internals {
    use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
    use crate::gpu::pipeline::effect_pipeline::wgpu_effect_store::{
        FormatEffects, WgpuEffectStore,
    };
    use crate::primitives::identity::effect_id::EffectId;
    use crate::renderer::render_buffer::effect_draw_row::EffectKey;
    use crate::renderer::render_buffer::shape_form::ShapeForm;
    use crate::renderer::render_buffer::template_cover::TemplateCover;

    impl WgpuEffectStore {
        /// Whether each loaded effect's pipeline of `form` has the half `clipping` binds built.
        pub(crate) fn built_effects(&self, form: ShapeForm, clipping: Clipping) -> Vec<bool> {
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

        /// Whether the half `clipping` binds of the pipeline `of` picks is built in every format.
        fn built_alike(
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
    }
}

#[cfg(test)]
mod tests;
