//! Which quad pipeline an instance draws through, worked out once per frame.

use crate::device::hidden_fragments::HiddenFragments;
use crate::renderer::render_buffer::clip_chain::ClipChain;
use crate::renderer::render_buffer::fill_form::FillForm;
use crate::renderer::render_buffer::quad_draw_row::{QuadDrawRows, QuadInstance, QuadKey};
use palantir_core::BatchKind;

/// The least area, in physical px², of a [`QuadDraw::Core`]. Each costs two pipeline switches, so a
/// frame gains by its few large fills and loses by its many small ones; from half of this to four
/// times it an Apple GPU's frames time the same (`docs/PERF.md`, "Large opaque fills draw their
/// cores without blending").
const CORE_AREA_MIN: f32 = 256.0 * 256.0;

/// The pipeline a quad instance draws through, and so what it binds: a fill's form, a large fill's
/// core before its rim, or a shadow's entry, which also reads the cutout tables on the mask pages.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuadDraw {
    Fill(FillForm),
    /// A [`FillForm::BOX_SOLID`] that hides what is under it, on a device that drops what it hides
    /// ([`HiddenFragments`]): its template's interior with no blend, then the rim as any fill's.
    /// The interior's coverage is 1, so the pixels are the fill's own (`gpu/AGENTS.md`, "A large
    /// opaque fill draws its core with no blend, its rim after it").
    Core,
    Shadow(ShadowEntry),
}

/// The shadow pipeline's entry a shadow draws through; its discriminant follows [`Self::ALL`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowEntry {
    General,
    Tables,
    TablesWide,
}

impl ShadowEntry {
    pub(crate) const ALL: [Self; 3] = [Self::General, Self::Tables, Self::TablesWide];
    pub(crate) const COUNT: usize = Self::ALL.len();
}

impl QuadDraw {
    const SHADOWS_AT: usize = FillForm::ALL.len() + 1;

    /// Every draw in [`Self::idx`] order: fills, the core, then shadows.
    pub const ALL: [Self; Self::SHADOWS_AT + ShadowEntry::COUNT] = {
        let mut all = [Self::Core; Self::SHADOWS_AT + ShadowEntry::COUNT];
        let mut at = 0;
        while at < FillForm::ALL.len() {
            all[at] = Self::Fill(FillForm::ALL[at]);
            at += 1;
        }
        let mut entry = 0;
        while entry < ShadowEntry::COUNT {
            all[Self::SHADOWS_AT + entry] = Self::Shadow(ShadowEntry::ALL[entry]);
            entry += 1;
        }
        all
    };

    pub(crate) const fn idx(self) -> u32 {
        match self {
            Self::Fill(form) => form.idx(),
            Self::Core => FillForm::ALL.len() as u32,
            Self::Shadow(entry) => Self::SHADOWS_AT as u32 + entry as u32,
        }
    }

    const fn bit(self) -> u16 {
        1 << self.idx()
    }

    pub(crate) const fn batch_kind(self) -> BatchKind {
        match self {
            Self::Fill(_) | Self::Core => BatchKind::Quads,
            Self::Shadow(_) => BatchKind::Shadows,
        }
    }
}

/// A set of [`QuadDraw`]s, the ones a frame's quads take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct QuadDraws(u16);

impl QuadDraws {
    #[must_use]
    pub(crate) const fn with(self, draw: QuadDraw) -> Self {
        Self(self.0 | draw.bit())
    }

    pub(crate) const fn iter(self) -> QuadDrawsIter {
        QuadDrawsIter { left: self.0 }
    }
}

impl FromIterator<QuadDraw> for QuadDraws {
    fn from_iter<T: IntoIterator<Item = QuadDraw>>(draws: T) -> Self {
        draws.into_iter().fold(Self::default(), Self::with)
    }
}

impl<const N: usize> From<[QuadDraw; N]> for QuadDraws {
    fn from(draws: [QuadDraw; N]) -> Self {
        draws.into_iter().collect()
    }
}

impl IntoIterator for &QuadDraws {
    type Item = QuadDraw;
    type IntoIter = QuadDrawsIter;

    fn into_iter(self) -> QuadDrawsIter {
        self.iter()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct QuadDrawsIter {
    left: u16,
}

impl Iterator for QuadDrawsIter {
    type Item = QuadDraw;

    fn next(&mut self) -> Option<QuadDraw> {
        if self.left == 0 {
            return None;
        }
        let at = self.left.trailing_zeros();
        self.left &= self.left - 1;
        Some(QuadDraw::ALL[at as usize])
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.left.count_ones() as usize;
        (left, Some(left))
    }
}

impl ExactSizeIterator for QuadDrawsIter {}

/// How a box, a circle, a triangle or a shadow draws: as its template (`vs_template`,
/// `vs_shadow`) or as one quad over its bounds that measures each pixel in full, the reference
/// the template is compared with, which only internals pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShapeCells {
    Template,
    #[cfg(feature = "internals")]
    OneQuad,
}

impl ShapeCells {
    pub(crate) const fn topology(self) -> wgpu::PrimitiveTopology {
        match self {
            Self::Template => wgpu::PrimitiveTopology::TriangleList,
            #[cfg(feature = "internals")]
            Self::OneQuad => wgpu::PrimitiveTopology::TriangleStrip,
        }
    }
}

/// What the frame's quads take their draws from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DrawInput<'a> {
    pub(crate) quads: &'a QuadDrawRows,
    /// Each quad's shadow entry, which a fill's row leaves unread.
    pub(crate) entries: &'a [ShadowEntry],
    pub(crate) shadow_cells: ShapeCells,
    /// What the device does with what a fill hides: none that shades it takes a core.
    pub(crate) hidden: HiddenFragments,
}

/// Whether `quad`, a [`FillForm::BOX_SOLID`], hides what is under its interior and is large enough
/// to draw as a [`QuadDraw::Core`].
fn is_core(quad: &QuadInstance) -> bool {
    let size = quad.header.rect.size;
    quad.fill.is_opaque() && quad.header.clip == ClipChain::NONE && size.w * size.h >= CORE_AREA_MIN
}

/// Writes the draw of each quad of `input` into `draws`: a shadow through its entry (the general
/// one for [`ShapeCells::OneQuad`]), a fill through its form, or as a core. Returns the draws
/// taken.
pub(crate) fn fill(draws: &mut Vec<QuadDraw>, input: DrawInput<'_>) -> QuadDraws {
    let DrawInput {
        quads,
        entries,
        shadow_cells,
        hidden,
    } = input;
    let cores = hidden == HiddenFragments::Dropped;
    let rows = quads.key().iter().zip(quads.instance());
    draws.clear();
    draws.extend(rows.enumerate().map(|(i, (&key, quad))| match key {
        QuadKey::Fill(FillForm::BOX_SOLID) if cores && is_core(quad) => QuadDraw::Core,
        QuadKey::Fill(form) => QuadDraw::Fill(form),
        QuadKey::Shadow => match shadow_cells {
            ShapeCells::Template => QuadDraw::Shadow(entries[i]),
            #[cfg(feature = "internals")]
            ShapeCells::OneQuad => QuadDraw::Shadow(ShadowEntry::General),
        },
    }));
    draws.iter().copied().collect()
}

#[cfg(test)]
mod tests;
