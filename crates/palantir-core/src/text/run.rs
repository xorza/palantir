//! Describing a run to probe: the input half of the public text-geometry surface. This and
//! [`probe`](crate::text::probe) map byte offsets to positions inside a run, for carets, clicks
//! and selections; layout already measures and paints a [`TextShape`](crate::TextShape).

use crate::primitives::layout::align::Align;
use crate::text::family_keys::FamilyKeys;
use crate::text::glyph_font::GlyphFont;
use crate::text::key::TextShapeKey;
use crate::text::request::TextShapeRequest;
use crate::text::shaping_font::ShapingFont;
use crate::text::wrap::TextWrap;

/// One text run, described as a [`TextShape`](crate::TextShape) describes one.
///
/// **The spelling mirrors `TextShape` on purpose:** a probe describing a different run than the
/// paint misplaces the caret invisibly. Paint-only fields (`color`, `local_origin`) are absent;
/// they never change shaping.
#[derive(Clone, Copy, Debug)]
pub struct TextRun<'a> {
    /// The characters to shape.
    pub text: &'a str,
    /// The face and metrics the run is shaped in: the [`GlyphFont`] a `TextShape`
    /// carries.
    pub font: GlyphFont,
    /// Whether the run breaks to the shaping width, and how.
    pub wrap: TextWrap,
    /// Only the horizontal half is read; the vertical half places the block in its owner, the
    /// encoder's business.
    pub align: Align,
    /// The width the run is shaped against, or `None` for unbounded.
    ///
    /// The one field `TextShape` lacks: a painted run's width comes from the arranged rect, so a
    /// probe must say which width (the inner width) it means. Inert for [`TextWrap`] policies
    /// that read no width (e.g. `SingleLine`) and for a non-finite width.
    pub max_width: Option<f32>,
}

impl<'a> TextRun<'a> {
    /// `text` in `font` on one line, left-aligned and unbounded, as
    /// [`Shape::text`](crate::Shape::text) starts.
    pub const fn new(text: &'a str, font: GlyphFont) -> Self {
        Self {
            text,
            font,
            wrap: TextWrap::SingleLine,
            align: Align::LEFT,
            max_width: None,
        }
    }

    /// Whether the run breaks to its width, and how ([`Self::wrap`]).
    #[must_use]
    pub const fn with_wrap(mut self, wrap: TextWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// The horizontal alignment of its lines ([`Self::align`]).
    #[must_use]
    pub const fn with_align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// The width the run is shaped against ([`Self::max_width`]): one that is not finite shapes it
    /// unbounded, and a negative one reads as 0.
    #[must_use]
    pub const fn with_max_width(mut self, max_width: f32) -> Self {
        self.max_width = Some(max_width);
        self
    }

    /// Lowers to the shaper's *unbounded* request, the run's root before any width is bound.
    /// `None` for nothing to shape; [`TextShaper::layout`](crate::TextShaper) answers that with
    /// an empty probe.
    ///
    /// Binding isn't done here: the committed width depends on the root (a truncating fit that
    /// already fits keeps the unbounded buffer; `WrapWithOverflow` raises a narrow width to the
    /// wrap floor), which needs a shaping call, so [`TextShaper::layout`](crate::TextShaper)
    /// applies it.
    pub(crate) fn unbounded_request(&self, keys: &FamilyKeys) -> Option<TextShapeRequest<'a>> {
        TextShapeRequest::unbounded(self.text, ShapingFont::new(self.font, keys))
    }

    /// The key this run's unbounded shape is cached under, even with nothing to shape, as the
    /// probe's metrics live on it. `None` for a face the shaper can't be asked for, where a probe
    /// reports zero line height.
    #[doc(hidden)]
    pub fn unbounded_key(&self, keys: &FamilyKeys) -> Option<TextShapeKey> {
        TextShapeKey::for_text(self.text, ShapingFont::new(self.font, keys))
    }

    /// The width this run binds to, or `None`. [`Self::max_width`] comes from a caller's
    /// arithmetic, so "no width" arrives as absent or non-finite; both keep the unbounded shape,
    /// and answering here keeps a non-finite width out of `WrapBound`'s quantization.
    pub(crate) fn wrap_width(&self) -> Option<f32> {
        self.max_width.filter(|width| width.is_finite())
    }
}
