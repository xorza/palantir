//! A color pipeline and its twin that takes the rounded clips.

use crate::gpu::resource::build_cell::BuildCell;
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

    /// The recipe of the half of a [`ClipVariant`] this binds, whose recipe is `recipe` but for the
    /// clips; the clipping half is labeled `{label}.clipped`.
    pub(crate) fn half_of(self, mut recipe: PipelineRecipe) -> PipelineRecipe {
        let clips = match self {
            Self::Off => 0.0,
            Self::On => {
                recipe.label.to_mut().push_str(".clipped");
                1.0
            }
        };
        recipe.constants.push((CLIPS, clips));
        recipe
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
#[derive(Debug, Default)]
pub struct ClipVariant {
    off: BuildCell<Pipeline>,
    on: BuildCell<Pipeline>,
}

const CLIPS: &str = "PALANTIR_CLIPS";

#[doc(hidden)]
impl ClipVariant {
    /// The cell of the half `clipping` binds.
    pub(crate) const fn cell(&self, clipping: Clipping) -> &BuildCell<Pipeline> {
        match clipping {
            Clipping::Off => &self.off,
            Clipping::On => &self.on,
        }
    }

    pub(crate) fn get(&self, clipping: Clipping) -> &Pipeline {
        self.cell(clipping)
            .get()
            .expect("the frame's census builds every pipeline it binds")
    }
}
