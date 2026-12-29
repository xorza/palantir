//! A color pipeline and its twin that takes the rounded clips.

use crate::device::gpu::Gpu;
use crate::gpu::resource::pipeline_recipe::{Pipeline, PipelineRecipe};

/// Whether a frame's draws name rounded clips; picks the half of a [`ClipVariant`] its passes bind.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clipping {
    /// No draw names a chain: the half whose clip coverage the compiler folded away.
    Off,
    On,
}

impl Clipping {
    pub(crate) const ALL: [Self; 2] = [Self::Off, Self::On];

    /// The half of a [`ClipVariant`] this binds, built from `recipe`; the clipping half is labeled
    /// `{label}.clipped`.
    pub(crate) fn build(self, gpu: &Gpu, recipe: &PipelineRecipe<'_>) -> Pipeline {
        let (clips, label) = match self {
            Self::Off => (0.0, recipe.label.to_owned()),
            Self::On => (1.0, format!("{}.clipped", recipe.label)),
        };
        let constants: Vec<(&str, f64)> = recipe
            .constants
            .iter()
            .copied()
            .chain([(CLIPS, clips)])
            .collect();
        PipelineRecipe {
            label: &label,
            constants: &constants,
            ..recipe.clone()
        }
        .build(gpu)
    }
}

/// What the half of a [`ClipVariant`] a frame binds is built for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VariantTarget {
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) clipping: Clipping,
}

/// A color render pipeline in two halves built from one recipe: with `PALANTIR_CLIPS` off, which
/// `effect/wgsl/frame.wgsl` reads to fold a clip coverage of 1 away, and on. A frame whose
/// draws name no rounded clip binds the first, as the clip's code cost such a frame 16 to 23 % of
/// its main pass on an Apple GPU (`docs/PERF.md`, "The clip folded away where no draw names
/// one"). Speed alone: both halves give the same pixels for a draw of no chain.
#[derive(Clone, Debug)]
pub struct ClipVariant {
    off: Option<Pipeline>,
    on: Option<Pipeline>,
}

const CLIPS: &str = "PALANTIR_CLIPS";

#[doc(hidden)]
impl ClipVariant {
    pub(crate) const NONE: Self = Self {
        off: None,
        on: None,
    };

    /// Take `pipeline` as the half `clipping` binds.
    pub(crate) fn place(&mut self, clipping: Clipping, pipeline: Pipeline) {
        let slot = match clipping {
            Clipping::Off => &mut self.off,
            Clipping::On => &mut self.on,
        };
        *slot = Some(pipeline);
    }

    pub const fn is_built(&self, clipping: Clipping) -> bool {
        match clipping {
            Clipping::Off => self.off.is_some(),
            Clipping::On => self.on.is_some(),
        }
    }

    pub(crate) const fn get(&self, clipping: Clipping) -> &Pipeline {
        self.built(clipping)
            .expect("the frame's census builds every pipeline it binds")
    }

    /// The half of `clipping`, `None` where no frame asked for it.
    pub(crate) const fn built(&self, clipping: Clipping) -> Option<&Pipeline> {
        match clipping {
            Clipping::Off => self.off.as_ref(),
            Clipping::On => self.on.as_ref(),
        }
    }
}
