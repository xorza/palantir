//! Source text paired with the canonical parameters it shapes under.

use crate::common::hash;
use crate::text::key::{TextShapeKey, WrapBound};
use crate::text::shaping_font::ShapingFont;

/// Source text paired with its canonical shaping parameters.
///
/// **The crate's one nothing-to-shape boundary.** A run with no bytes, or whose face names no
/// usable size, shapes nothing: both constructors answer `None` and the fields are private, so
/// every layer past this type holds a shapeable run and needs no guard.
#[derive(Clone, Copy, Debug)]
pub struct TextShapeRequest<'a> {
    pub(super) text: &'a str,
    pub(super) key: TextShapeKey,
}

#[doc(hidden)]
impl<'a> TextShapeRequest<'a> {
    /// **Where a face is screened**, since `font` can arrive straight from a public
    /// [`TextRun`](crate::TextRun) or [`TextGlyphs`](crate::TextGlyphs) call. Hashes `text`
    /// itself; a caller holding the hash uses [`Self::for_key`]. `None` for empty text or an
    /// unusable face.
    pub fn unbounded(text: &'a str, font: ShapingFont) -> Option<Self> {
        let key = TextShapeKey::for_text(text, font)?;
        (!text.is_empty()).then_some(Self { text, key })
    }

    /// Pairs `text` with a key already minted for it, checked in debug builds only, as
    /// re-hashing costs `O(n)` per run per frame. A cached buffer is reused only when its bytes
    /// match, so a key two texts share is safe. `None` for empty text.
    pub fn for_key(text: &'a str, key: TextShapeKey) -> Option<Self> {
        debug_assert_eq!(
            key.text_hash,
            hash::str(text),
            "text paired with a key minted from different bytes",
        );
        (!text.is_empty()).then_some(Self { text, key })
    }

    pub const fn text(self) -> &'a str {
        self.text
    }

    #[must_use]
    pub const fn with_bound(self, bound: WrapBound) -> Self {
        Self {
            key: self.key.with_bound(bound),
            ..self
        }
    }

    pub(super) const fn unbounded_version(self) -> Self {
        Self {
            key: self.key.unbounded_version(),
            ..self
        }
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use super::*;
    use crate::primitives::layout::align::HAlign;
    use crate::text::family_keys::FamilyKeys;
    use crate::text::font_family::FontFamily;
    use crate::text::font_slant::FontSlant;
    use crate::text::font_weight::FontWeight;
    use crate::text::glyph_font::GlyphFont;
    use crate::text::wrap::LineFit;

    /// A request's parameters without its text, so a test describes a face once.
    #[derive(Clone, Copy, Debug)]
    pub struct TestShape {
        pub font: GlyphFont,
        pub max_width: Option<f32>,
        pub halign: HAlign,
    }

    impl TextShapeRequest<'_> {
        pub const fn key(self) -> TextShapeKey {
            self.key
        }

        pub fn max_width(self) -> Option<f32> {
            self.key.max_width()
        }
    }

    impl TestShape {
        pub const fn new(font: GlyphFont) -> Self {
            Self {
                font,
                max_width: None,
                halign: HAlign::Auto,
            }
        }

        /// Fixtures always name text and a usable face, so nothing-to-shape is a wiring bug here.
        /// `keys` is the table of the shaper that shapes it.
        pub fn unbounded_request_in<'a>(
            self,
            keys: &FamilyKeys,
            text: &'a str,
        ) -> TextShapeRequest<'a> {
            TextShapeRequest::unbounded(text, ShapingFont::new(self.font, keys))
                .expect("a shaping fixture needs text and a usable face")
        }

        /// [`Self::unbounded_request_in`] for a bundled family, which every table keys alike.
        pub fn unbounded_request(self, text: &str) -> TextShapeRequest<'_> {
            self.unbounded_request_in(&self.bundled_keys(), text)
        }

        /// A table of its own, right only for the bundled families every table keys first.
        fn bundled_keys(self) -> FamilyKeys {
            assert!(
                matches!(self.font.family, FontFamily::SANS | FontFamily::MONO),
                "a test shape in another family keys through its measurer's table",
            );
            FamilyKeys::default()
        }

        #[must_use]
        pub const fn font_size(self, font_size: f32) -> Self {
            Self {
                font: GlyphFont {
                    font_size,
                    ..self.font
                },
                ..self
            }
        }

        #[must_use]
        pub const fn leading(self, line_height: f32) -> Self {
            Self {
                font: GlyphFont {
                    line_height,
                    ..self.font
                },
                ..self
            }
        }

        #[must_use]
        pub const fn width(self, max_width: f32) -> Self {
            Self {
                max_width: Some(max_width),
                ..self
            }
        }

        #[must_use]
        pub const fn unbounded(self) -> Self {
            Self {
                max_width: None,
                halign: HAlign::Auto,
                ..self
            }
        }

        #[must_use]
        pub const fn halign(self, halign: HAlign) -> Self {
            Self { halign, ..self }
        }

        #[must_use]
        pub const fn family(self, family: FontFamily) -> Self {
            Self {
                font: GlyphFont {
                    family,
                    ..self.font
                },
                ..self
            }
        }

        #[must_use]
        pub const fn weight(self, weight: FontWeight) -> Self {
            Self {
                font: GlyphFont {
                    weight,
                    ..self.font
                },
                ..self
            }
        }

        #[must_use]
        pub const fn slant(self, slant: FontSlant) -> Self {
            Self {
                font: GlyphFont { slant, ..self.font },
                ..self
            }
        }

        /// Bound to this shape's width under `fit`, or unbounded where it has none. Takes the
        /// [`LineFit`] rather than a [`TextWrap`](crate::TextWrap), as this is a shaper-level
        /// fixture gated on a width alone where `TextShaper::layout` gates on
        /// `(width, wrap.line_fit())`. Both bind through [`WrapBound::new`].
        pub fn request_in<'a>(
            self,
            keys: &FamilyKeys,
            text: &'a str,
            fit: LineFit,
        ) -> TextShapeRequest<'a> {
            let request = self.unbounded_request_in(keys, text);
            match self.max_width {
                Some(width) => request.with_bound(WrapBound::new(width, self.halign, fit)),
                None => request,
            }
        }

        /// [`Self::request_in`] for a bundled family.
        pub fn request(self, text: &str, fit: LineFit) -> TextShapeRequest<'_> {
            self.request_in(&self.bundled_keys(), text, fit)
        }
    }
}
