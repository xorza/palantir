//! [`PipelineKey`]: the one name of each pipeline a format's set holds.

use crate::device::hidden_fragments::HiddenFragments;
use crate::gpu::pipeline::quad_pipeline::quad_draw::{QuadDraw, ShadowEntry};
use crate::gpu::pipeline::raster_pipeline::RasterForm;
use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
use crate::renderer::render_buffer::shape_form::ShapeForm;

/// A pipeline of a format's set (`FormatPipelines`): what a frame asks for, a worker builds ahead
/// and a pass binds it by, as Bevy keys a specialized pipeline
/// (<https://docs.rs/bevy/latest/bevy/render/render_resource/trait.SpecializedRenderPipeline.html>).
/// Each keys a `ClipVariant`, both halves. An effect's is the effect store's, as an app loads any
/// number of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipelineKey {
    Quad(QuadDraw),
    Mesh,
    Image(ShapeForm),
    Curve,
    /// Text and icons alike, which share one shader and layout.
    Raster(RasterForm),
}

impl PipelineKey {
    pub(crate) const COUNT: usize = Self::RASTERS_AT + RasterForm::COUNT;

    const MESH_AT: usize = QuadDraw::ALL.len();
    const IMAGES_AT: usize = Self::MESH_AT + 1;
    const CURVE_AT: usize = Self::IMAGES_AT + ShapeForm::ALL.len();
    const RASTERS_AT: usize = Self::CURVE_AT + 1;

    /// A plain box, which a core's rim, the pre-clear and the debug overlays draw too.
    pub(crate) const BOX_SOLID: Self = Self::Quad(QuadDraw::Fill(FillForm::BOX_SOLID));

    /// Every pipeline, in the order a worker builds them: what most apps draw, the general shadow
    /// last of it, as it takes three times as long as any other, then from `RARE_FROM` what
    /// few apps do.
    pub const ALL: [Self; Self::COUNT] = [
        Self::BOX_SOLID,
        Self::Quad(QuadDraw::Fill(FillForm::new(
            ShapeForm::Box,
            FillBrush::Gradient,
        ))),
        Self::Quad(QuadDraw::Fill(FillForm::new(
            ShapeForm::Triangle,
            FillBrush::Solid,
        ))),
        Self::Quad(QuadDraw::Core),
        Self::Quad(QuadDraw::Shadow(ShadowEntry::Tables)),
        Self::Quad(QuadDraw::Shadow(ShadowEntry::TablesWide)),
        Self::Mesh,
        Self::Image(ShapeForm::Rect),
        Self::Curve,
        Self::Raster(RasterForm::Flat),
        Self::Quad(QuadDraw::Shadow(ShadowEntry::General)),
        Self::Quad(QuadDraw::Fill(FillForm::new(
            ShapeForm::Triangle,
            FillBrush::Gradient,
        ))),
        Self::Image(ShapeForm::Box),
        Self::Image(ShapeForm::Triangle),
        Self::Raster(RasterForm::Spun),
    ];

    const RARE_FROM: usize = 11;

    /// Its place in a format's set.
    pub(crate) const fn idx(self) -> usize {
        match self {
            Self::Quad(draw) => draw.idx() as usize,
            Self::Mesh => Self::MESH_AT,
            Self::Image(form) => Self::IMAGES_AT + form as usize,
            Self::Curve => Self::CURVE_AT,
            Self::Raster(form) => Self::RASTERS_AT + form as usize,
        }
    }

    const fn bit(self) -> u16 {
        1 << self.idx()
    }

    /// Whether a device of `hidden` draws through it: a large fill's core is one only where the
    /// device drops what it hides.
    fn is_drawn(self, hidden: HiddenFragments) -> bool {
        self != Self::Quad(QuadDraw::Core) || hidden == HiddenFragments::Dropped
    }
}

/// A set of [`PipelineKey`]s, as a frame draws through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipelineSet(u16);

const _: () = assert!(PipelineKey::COUNT <= u16::BITS as usize);

impl PipelineSet {
    /// All a device of `hidden` draws through.
    pub(crate) fn all(hidden: HiddenFragments) -> Self {
        PipelineKey::ALL
            .into_iter()
            .filter(|key| key.is_drawn(hidden))
            .collect()
    }

    /// What most apps draw on a device of `hidden`.
    pub(crate) fn common(hidden: HiddenFragments) -> Self {
        PipelineKey::ALL[..PipelineKey::RARE_FROM]
            .iter()
            .copied()
            .filter(|key| key.is_drawn(hidden))
            .collect()
    }

    pub(crate) const fn insert(&mut self, key: PipelineKey) {
        self.0 |= key.bit();
    }

    pub const fn contains(self, key: PipelineKey) -> bool {
        self.0 & key.bit() != 0
    }

    /// The keys, in the order of [`PipelineKey::ALL`].
    pub fn iter(self) -> impl Iterator<Item = PipelineKey> {
        PipelineKey::ALL
            .into_iter()
            .filter(move |&key| self.contains(key))
    }
}

impl Extend<PipelineKey> for PipelineSet {
    fn extend<T: IntoIterator<Item = PipelineKey>>(&mut self, keys: T) {
        for key in keys {
            self.insert(key);
        }
    }
}

impl FromIterator<PipelineKey> for PipelineSet {
    fn from_iter<T: IntoIterator<Item = PipelineKey>>(keys: T) -> Self {
        let mut set = Self::default();
        set.extend(keys);
        set
    }
}

#[cfg(test)]
mod tests {
    use crate::device::hidden_fragments::HiddenFragments;
    use crate::gpu::pipeline::pipeline_key::{PipelineKey, PipelineSet};
    use crate::gpu::pipeline::quad_pipeline::quad_draw::{QuadDraw, ShadowEntry};
    use crate::gpu::pipeline::raster_pipeline::RasterForm;
    use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
    use crate::renderer::render_buffer::shape_form::ShapeForm;

    /// The list a worker builds by holds each pipeline once, each at a place of its own, so none is
    /// left to the frame that draws it. Of what most apps draw, the general shadow comes last. A
    /// large fill's core is one only where the device drops what it hides, and no frame's set but
    /// its own keys.
    #[test]
    fn the_worker_builds_what_most_apps_draw_first() {
        let mut places = PipelineKey::ALL.map(PipelineKey::idx);
        places.sort_unstable();
        assert_eq!(places.to_vec(), (0..15).collect::<Vec<_>>());

        let rare = [
            PipelineKey::Quad(QuadDraw::Fill(FillForm::new(
                ShapeForm::Triangle,
                FillBrush::Gradient,
            ))),
            PipelineKey::Image(ShapeForm::Box),
            PipelineKey::Image(ShapeForm::Triangle),
            PipelineKey::Raster(RasterForm::Spun),
        ];
        let core = PipelineKey::Quad(QuadDraw::Core);
        for (hidden, count) in [
            (HiddenFragments::Dropped, 11),
            (HiddenFragments::Shaded, 10),
        ] {
            let common: Vec<_> = PipelineSet::common(hidden).iter().collect();
            assert_eq!(common.len(), count);
            assert_eq!(
                common.last(),
                Some(&PipelineKey::Quad(QuadDraw::Shadow(ShadowEntry::General)))
            );
            assert_eq!(common.contains(&core), hidden == HiddenFragments::Dropped);
            let all: Vec<_> = PipelineSet::all(hidden).iter().collect();
            assert_eq!(all[..count], common);
            assert_eq!(all[count..], rare);
        }

        let frame = PipelineSet::from_iter([PipelineKey::Curve, core, PipelineKey::Curve]);
        assert_eq!(frame.iter().collect::<Vec<_>>(), [core, PipelineKey::Curve]);
        assert!(!frame.contains(PipelineKey::Mesh));
    }
}
