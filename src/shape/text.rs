//! The text-run builder; lowers to `ShapeRecord::Text`.

use glam::Vec2;

use crate::primitives::color::RgbaF32;
use crate::primitives::layout::align::Align;
use crate::primitives::math::domain::vec2;
use crate::primitives::text::text_input::TextInput;
use crate::shape::PaintedBy;
use crate::shape::draw::Draw;
use crate::shape::sealed;
use crate::text::glyph_font::GlyphFont;
use crate::text::wrap::TextWrap;

/// A shaped text run: its glyphs, font and layout in the owner's rect. Its ink color, straight
/// alpha linear, is its paint ([`Recorder::add_shape`](crate::widget::Recorder::add_shape)).
#[derive(Clone, Debug)]
#[must_use]
pub struct TextShape<'a> {
    /// `None`: the encoder places the glyph bbox in the owner's padded inner rect via `align`.
    /// `Some(origin)`: the widget positions it at `owner.min + origin`, as TextEdit does for
    /// scroll.
    pub(crate) local_origin: Option<Vec2>,
    pub(crate) text: TextInput<'a>,
    pub(crate) font: GlyphFont,
    pub(crate) wrap: TextWrap,
    /// Placement of the bbox (only when `local_origin = None`); `halign` also goes into cosmic's
    /// alignment and the text cache key.
    pub(crate) align: Align,
}

impl<'a> TextShape<'a> {
    pub(super) const fn new(text: TextInput<'a>, font: GlyphFont) -> Self {
        Self {
            local_origin: None,
            text,
            font,
            wrap: TextWrap::SingleLine,
            align: Align::TOP_LEFT,
        }
    }

    /// Places the glyph bbox origin at `owner.min + origin`; `align`'s placement axes go unread.
    /// Named `at_origin`, not `at`, since a run has a pen position rather than a box.
    ///
    /// # Panics
    ///
    /// Panics unless `origin` is an [offset](crate::widget::domain::is_offset).
    #[track_caller]
    pub const fn at_origin(mut self, origin: Vec2) -> Self {
        self.local_origin = Some(vec2::offset(origin));
        self
    }

    /// Whether the run breaks to the owner's width, and how.
    pub const fn wrap(mut self, wrap: TextWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// Unread once [`Self::at_origin`] takes placement over.
    pub fn align(mut self, a: impl Into<Align>) -> Self {
        self.align = a.into();
        self
    }
}

impl PaintedBy<RgbaF32> for TextShape<'_> {}

/// A text run inked in a color.
impl sealed::DrawWith<RgbaF32> for TextShape<'_> {
    type Prepared = RgbaF32;

    fn prepare(paint: RgbaF32) -> RgbaF32 {
        paint
    }

    /// # Panics
    ///
    /// Unless the ink is a [color](crate::widget::domain::is_color), and the font size and the
    /// line height are each a [length](crate::widget::domain::is_length).
    #[track_caller]
    fn check(&self, color: &RgbaF32) {
        color.validate();
        self.font.validate();
    }

    fn draw<'a>(&'a self, color: &'a RgbaF32) -> Draw<'a> {
        Draw::Text {
            shape: self,
            color: *color,
        }
    }
}
