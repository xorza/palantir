//! Canonical shaped-run identity: shaping parameters quantized into a stable, purely integral
//! cache key.

use crate::common::content_hash::ContentHash;
use crate::common::hash;
use crate::primitives::layout::align::HAlign;
use crate::primitives::math::domain::{self, EPS};
use crate::primitives::math::num::F32Px;
use crate::text::RENDERED_RUN_KEEP_SPREAD_MASK;
use crate::text::family_keys::{FamilyKey, FamilyKeys};
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::text::glyph_font::GlyphFont;
use crate::text::run::TextRun;
use crate::text::shaping_font::ShapingFont;
use crate::text::text_cut::{CutEnd, TextCut};
use crate::text::wrap::LineFit;

/// The face a [`TextShapeKey`] is measured at: size, family, weight and slant, without text or
/// width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct QuantizedFace {
    size_q: u32,
    family_q: u16,
    style: StyleBits,
}

/// Canonical shaping parameters and stable shaped-buffer identity. Lossless, not a digest: the
/// restore path rebuilds the shape from the key and its text alone.
///
/// It names what a run shows, not what it was asked for: a truncating run's key holds its
/// `TextCut`, which every width and fit that shows the same shares, so a resize drag keeps one
/// buffer, one encoded run and no damage between two cuts. Refused: the width of a cut in its key,
/// which made a shape a width; the key of the width that cut alike before, which made a key depend
/// on the frames before it.
///
/// Absence is `Option<Self>`, free at 32 bytes in the tag of `KeyLayout`.
#[derive(Clone, Copy, Hash, Eq, PartialEq, Debug)]
pub struct TextShapeKey {
    /// Every cache verifies source bytes on a hit, so a hash collision cannot serve another
    /// string's layout; keeping the source here would make the key larger and non-`Copy`.
    pub(crate) text_hash: ContentHash,
    size_q: u32,
    line_height_q: u32,
    layout: KeyLayout,
    /// Meaningless outside the shaper that keyed it, so keys are never persisted.
    family_q: u16,
    style: StyleBits,
}

/// How the text of a [`TextShapeKey`] is laid out.
#[derive(Clone, Copy, Hash, Eq, PartialEq, Debug)]
enum KeyLayout {
    /// Whole, a line per hard line: the root every bound shape starts from.
    Unbounded,
    /// Whole, wrapped at `width_q`, a multiple of 64 as [`WrapBound::new`] snaps to whole px.
    Wrapped { width_q: u32, align: LineAlign },
    /// On one line, less what was cut. Its align is the encoder's, which places the block.
    Cut(TextCut),
}

impl TextShapeKey {
    /// Share of the retention spread of the caches that key a run, see
    /// [`RENDERED_RUN_KEEP_SPREAD_MASK`].
    /// Mixes layout and size in, as identical labels at different widths are many keys; a width's
    /// low six bits are always zero, so it is shifted down.
    pub const fn keep_spread(self) -> u64 {
        let layout = match self.layout {
            KeyLayout::Unbounded => 0,
            KeyLayout::Wrapped { width_q, .. } => width_q >> 6,
            KeyLayout::Cut(TextCut { prefix_end, end }) => match end {
                CutEnd::Flush | CutEnd::Ellipsis => prefix_end,
                CutEnd::Joined { suffix_start } => prefix_end ^ suffix_start,
            },
        };
        (self.text_hash.as_u64() ^ layout as u64 ^ self.size_q as u64)
            & RENDERED_RUN_KEEP_SPREAD_MASK
    }

    /// The key `run`'s unbounded shape is cached under, even with nothing to shape, as the probe's
    /// metrics live on it. `None` for a face the shaper can't be asked for, where a probe reports
    /// zero line height.
    pub fn of_run(run: &TextRun<'_>, keys: &FamilyKeys) -> Option<Self> {
        Self::for_text(run.text, ShapingFont::new(run.font, keys))
    }

    /// The unbounded key for `text` at `font`, `None` where the face has no valid metrics. Unlike
    /// [`TextShapeRequest::unbounded`](crate::text::request::TextShapeRequest::unbounded), keeps
    /// empty text.
    pub(crate) fn for_text(text: &str, font: ShapingFont) -> Option<Self> {
        font.metrics_valid()
            .then(|| Self::unbounded(hash::str(text), font))
    }

    /// The key `text_hash` shapes under at `font`, before any width. Callers screen the face
    /// first, so an invalid one is a logic error (debug-asserted); a NaN size would quantize
    /// silently.
    pub fn unbounded(text_hash: ContentHash, font: ShapingFont) -> Self {
        let ShapingFont {
            font_size,
            line_height,
            family,
            weight,
            slant,
        } = font;
        debug_assert!(
            GlyphFont::metrics_are_valid(font_size, line_height),
            "{}",
            domain::FONT_LENGTH_RULE,
        );
        Self {
            text_hash,
            size_q: quantize_metric(font_size),
            line_height_q: quantize_metric(line_height),
            layout: KeyLayout::Unbounded,
            family_q: family.get(),
            style: StyleBits::new(weight, slant),
        }
    }

    /// The run wrapped at `bound`, whose fit wraps.
    pub(super) const fn wrapped(self, bound: WrapBound) -> Self {
        debug_assert!(
            matches!(bound.fit, LineFit::Wrap),
            "a truncating bound is a cut"
        );
        Self {
            layout: KeyLayout::Wrapped {
                width_q: bound.width_q,
                align: bound.align,
            },
            ..self
        }
    }

    /// The run cut to `cut`.
    pub(super) const fn cut_to(self, cut: TextCut) -> Self {
        Self {
            layout: KeyLayout::Cut(cut),
            ..self
        }
    }

    pub(super) const fn is_unbounded(self) -> bool {
        matches!(self.layout, KeyLayout::Unbounded)
    }

    pub(super) const fn cut(self) -> Option<TextCut> {
        match self.layout {
            KeyLayout::Cut(cut) => Some(cut),
            KeyLayout::Unbounded | KeyLayout::Wrapped { .. } => None,
        }
    }

    /// What the run's shape depends on: its text and face, not its size, leading, width or fit.
    /// Shaping runs unhinted, so glyphs are in em units and two keys of one identity shape alike.
    /// Holds while no font axis follows the size, as an optical size (`opsz`) would; one that
    /// does must join the identity.
    pub(super) const fn shape_identity(self) -> ShapeIdentity {
        ShapeIdentity {
            text_hash: self.text_hash,
            family_q: self.family_q,
            style: self.style,
        }
    }

    pub(super) const fn shares_metrics(self, other: Self) -> bool {
        self.size_q == other.size_q && self.line_height_q == other.line_height_q
    }

    /// The face without text or width, so an ellipsis memo survives width changes.
    pub(super) const fn face(self) -> QuantizedFace {
        QuantizedFace {
            size_q: self.size_q,
            family_q: self.family_q,
            style: self.style,
        }
    }

    pub(super) const fn font_size(self) -> f32 {
        dequantize(self.size_q)
    }

    pub(super) const fn line_height(self) -> f32 {
        dequantize(self.line_height_q)
    }

    /// `line_height` snapped to the key's 1/64 px grid; values no key accepts are unchanged.
    pub(crate) fn leading_on_grid(line_height: f32) -> f32 {
        if line_height.is_finite() && line_height > EPS {
            dequantize(quantize_metric(line_height))
        } else {
            line_height
        }
    }

    /// The width the run wraps at, `None` where it is whole or cut.
    pub const fn wrap_width(self) -> Option<f32> {
        match self.layout {
            KeyLayout::Wrapped { width_q, .. } => Some(dequantize(width_q)),
            KeyLayout::Unbounded | KeyLayout::Cut(_) => None,
        }
    }

    /// The face the run is shaped in, its two lengths on the key's 1/64 px grid. `keys` is the
    /// table of the shaper the key was minted for.
    pub fn font(self, keys: &FamilyKeys) -> GlyphFont {
        GlyphFont {
            font_size: self.font_size(),
            line_height: self.line_height(),
            family: keys.family(self.family()),
            weight: self.weight(),
            slant: self.slant(),
        }
    }

    pub(super) const fn family(self) -> FamilyKey {
        FamilyKey::from_raw(self.family_q)
    }

    pub(super) const fn weight(self) -> FontWeight {
        self.style.weight()
    }

    pub(super) const fn slant(self) -> FontSlant {
        self.style.slant()
    }

    /// The per-line align a wrapped run is laid out in; any other's lines take none.
    pub const fn line_align(self) -> LineAlign {
        match self.layout {
            KeyLayout::Wrapped { align, .. } => align,
            KeyLayout::Unbounded | KeyLayout::Cut(_) => LineAlign::Auto,
        }
    }
}

/// A [`TextShapeKey`] less what changes only the layout of its shape.
#[derive(Clone, Copy, Hash, Eq, PartialEq, Debug)]
pub(super) struct ShapeIdentity {
    text_hash: ContentHash,
    family_q: u16,
    style: StyleBits,
}

/// Weight and slant in one 16-bit field, which keeps the key at 32 bytes.
#[derive(Clone, Copy, Default, Hash, Eq, PartialEq, Debug)]
struct StyleBits(u16);

const WEIGHT_MASK: u16 = (1 << 10) - 1;
const ITALIC: u16 = 1 << 10;
const _: () = assert!(FontWeight::MAX <= WEIGHT_MASK);

impl StyleBits {
    const fn new(weight: FontWeight, slant: FontSlant) -> Self {
        let italic = match slant {
            FontSlant::Normal => 0,
            FontSlant::Italic => ITALIC,
        };
        Self(weight.get() | italic)
    }

    const fn weight(self) -> FontWeight {
        FontWeight::from_raw(self.0 & WEIGHT_MASK)
    }

    const fn slant(self) -> FontSlant {
        match self.0 & ITALIC {
            0 => FontSlant::Normal,
            _ => FontSlant::Italic,
        }
    }
}

/// The per-line alignment a key stores. [`HAlign::Stretch`] folds into `Auto`, as cosmic treats
/// them alike; keeping them apart would reshape identical buffers.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum LineAlign {
    Auto,
    Left,
    Center,
    Right,
}

impl From<HAlign> for LineAlign {
    fn from(halign: HAlign) -> Self {
        match halign {
            HAlign::Auto | HAlign::Stretch => Self::Auto,
            HAlign::Left => Self::Left,
            HAlign::Center => Self::Center,
            HAlign::Right => Self::Right,
        }
    }
}

/// What a committed width asks of a run.
///
/// Owns width normalization: whole-px grid, negatives clamp to zero; non-finite widths must be
/// screened first. Separate from the key as a reuse row compares it alone, and as a truncating
/// fit's key is the cut it comes to, not the width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrapBound {
    width_q: u32,
    align: LineAlign,
    fit: LineFit,
}

impl WrapBound {
    /// The largest width a bound holds, whose 64ths still fit its `u32`: it cuts nothing, and a
    /// truncating run bound to it still keeps to one line.
    pub(super) const WIDEST: f32 = 67_108_860.0;

    pub fn new(max_width: f32, halign: HAlign, fit: LineFit) -> Self {
        debug_assert!(max_width.is_finite(), "text wrap width must be finite");
        let align = match fit {
            // A truncating fit is one line; nothing for align to move.
            LineFit::Wrap => LineAlign::from(halign),
            LineFit::Clip | LineFit::Ellipsis | LineFit::EllipsisMiddle => LineAlign::Auto,
        };
        Self {
            width_q: quantize(max_width.canonical_px()),
            align,
            fit,
        }
    }

    pub(super) const fn width(self) -> f32 {
        dequantize(self.width_q)
    }

    pub(super) const fn fit(self) -> LineFit {
        self.fit
    }
}

#[expect(
    clippy::cast_sign_loss,
    reason = "the value is held at zero or above before the cast"
)]
fn quantize(value: f32) -> u32 {
    (value.max(0.0) * 64.0).fast_round() as u32
}

/// [`quantize`] floored at 1: a zero size or leading shapes nothing.
fn quantize_metric(value: f32) -> u32 {
    quantize(value).max(1)
}

const fn dequantize(value: u32) -> f32 {
    value as f32 / 64.0
}

// Also built by the `text_atlas` benchmark.
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::common::content_hash::ContentHash;
    use crate::text::family_keys::FamilyKey;
    use crate::text::font_slant::FontSlant;
    use crate::text::font_weight::FontWeight;
    use crate::text::key::TextShapeKey;
    use crate::text::shaping_font::ShapingFont;

    impl TextShapeKey {
        /// A key for a run nothing resolves, for fixtures that only need an identity. In the
        /// first family a table keys, so it builds no table. Its [`Self::keep_spread`] is 0.
        pub fn fixture() -> Self {
            Self::unbounded(
                ContentHash::from_u64(16),
                ShapingFont {
                    font_size: 16.0,
                    line_height: 16.0,
                    family: FamilyKey::from_raw(0),
                    weight: FontWeight::REGULAR,
                    slant: FontSlant::Normal,
                },
            )
        }
    }
}
