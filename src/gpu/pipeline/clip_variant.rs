//! A color pipeline and its twin that takes the rounded clips, each built on the first frame that
//! draws through it.

use crate::gpu::device::gpu::Gpu;
use crate::gpu::resource::pipeline_recipe::{Pipeline, PipelineRecipe};

/// Whether a frame's draws name rounded clips; picks the half of a [`ClipVariant`] its passes bind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Clipping {
    /// No draw names a chain: the half whose clip coverage the compiler folded away.
    Off,
    On,
}

/// A color render pipeline in two halves built from one recipe: with `PALANTIR_CLIPS` off, which
/// `primitives/wgsl/frame.wgsl` reads to fold a clip coverage of 1 away, and on. A frame whose
/// draws name no rounded clip binds the first, as the clip's code cost such a frame 16 to 23 % of
/// its main pass on an Apple GPU (`.notes/PERF.md`, "The clip folded away where no draw names
/// one"). Speed alone: both halves give the same pixels for a draw of no chain.
///
/// Each half is built on the first frame that draws through it ([`Self::ensure`]). Refused: both
/// built up front, which made every format compile its twins at startup and at each device
/// recovery.
#[derive(Clone, Debug)]
pub(crate) struct ClipVariant {
    off: Option<Pipeline>,
    on: Option<Pipeline>,
}

const CLIPS: &str = "PALANTIR_CLIPS";

impl ClipVariant {
    pub(crate) const NONE: Self = Self {
        off: None,
        on: None,
    };

    /// Builds the half `clipping` binds where it is not built; the clipping half is labeled
    /// `{label}.clipped`.
    pub(crate) fn ensure(&mut self, gpu: &Gpu, clipping: Clipping, recipe: &PipelineRecipe<'_>) {
        // Asked every frame, so a built half returns before the label and constants allocate.
        if self.is_built(clipping) {
            return;
        }
        let (slot, clips, label) = match clipping {
            Clipping::Off => (&mut self.off, 0.0, recipe.label.to_owned()),
            Clipping::On => (&mut self.on, 1.0, format!("{}.clipped", recipe.label)),
        };
        let constants: Vec<(&str, f64)> = recipe
            .constants
            .iter()
            .copied()
            .chain([(CLIPS, clips)])
            .collect();
        *slot = Some(
            PipelineRecipe {
                label: &label,
                constants: &constants,
                ..recipe.clone()
            }
            .build(gpu),
        );
    }

    pub(crate) const fn is_built(&self, clipping: Clipping) -> bool {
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
