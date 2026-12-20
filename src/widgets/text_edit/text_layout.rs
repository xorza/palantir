//! What is known about an editor's text box before the shape probe runs.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::align::VAlign;
use crate::primitives::layout::align::{Align, HAlign};
use crate::text::extent;
use crate::text::glyph_font::GlyphFont;
use crate::text::run::TextRun;
use crate::text::wrap::TextWrap;
use glam::Vec2;

#[derive(Clone, Copy, Debug)]
pub(super) struct LayoutInput {
    pub(super) response_rect: Option<Rect>,
    pub(super) padding: Spacing,
    pub(super) caret_width: f32,
    pub(super) font: GlyphFont,
    pub(super) multiline: bool,
    pub(super) text_align: Option<Align>,
    pub(super) prev_block_offset: Vec2,
}

/// The text box and shaping parameters known before the shape probe runs. The input pass
/// hit-tests against this (last frame's layout); probe output lands in
/// [`TextGeometry`](crate::widgets::text_edit::text_geometry::TextGeometry).
#[derive(Clone, Copy, Debug)]
pub(super) struct TextLayout {
    pub(super) font: GlyphFont,
    pub(super) padding: Spacing,
    pub(super) multiline: bool,
    pub(super) text_align: Align,
    /// The caret's drawn width, clamped.
    pub(super) caret_room: f32,
    /// The field's rect less padding; `None` before it is arranged.
    pub(super) inner: Option<Rect>,
    /// Where the shaped block sat when last painted; a click this frame was aimed at that
    /// layout, so hit-testing offsets by this.
    pub(super) prev_block_offset: Vec2,
}

impl TextLayout {
    /// The alignment the block is placed by; a multi-line field aligns vertically and lets the
    /// shaper align each line.
    pub(super) const fn block_align(&self) -> Align {
        if self.multiline {
            Align::new(HAlign::Auto, self.text_align.valign())
        } else {
            self.text_align
        }
    }

    /// The box the block aligns by: floored at one line ([`extent::block_height`]), so an empty
    /// field is as high as its first character, as Flutter's `RenderEditable` floors at
    /// `preferredLineHeight`; widened by [`Self::caret_reserve`], [`Self::caret_lead`] of it
    /// before the glyphs.
    ///
    /// The reserve is the one the field's `Hug` width and scroll extent take, so a field that
    /// hugs its text does not scroll, and a label reserving the same, as
    /// [`EditableLabel`](crate::EditableLabel) and [`DragValue`](crate::DragValue) do, puts its
    /// glyphs where the editor puts them under every alignment.
    pub(super) fn block_size(&self, display: Size) -> Size {
        Size::new(
            display.w + self.caret_reserve(),
            display
                .h
                .max(extent::block_height(self.font.line_height, 1)),
        )
    }

    /// Room a single line keeps for the caret at both ends; none for a wrapped block.
    pub(super) const fn caret_reserve(&self) -> f32 {
        if self.multiline {
            0.0
        } else {
            single_line_caret_reserve(self.caret_room)
        }
    }

    pub(super) const fn caret_lead(&self) -> f32 {
        single_line_caret_lead(self.caret_reserve(), self.text_align.halign())
    }

    /// [`Self::inner`]'s extent, zero before the first arrange (the scroll view wants the absence
    /// instead).
    pub(super) fn inner_size(&self) -> Size {
        self.inner.map_or(Size::ZERO, |rect| rect.size)
    }

    /// This field's shaping parameters as the run [`Ui::probe_text`](crate::Ui::probe_text)
    /// shapes: a multi-line field wraps at its inner width; a single line is unbounded.
    pub(super) fn run<'a>(&self, text: &'a str) -> TextRun<'a> {
        TextRun {
            text,
            font: self.font,
            wrap: if self.multiline {
                TextWrap::Wrap
            } else {
                TextWrap::SingleLine
            },
            align: Align::new(self.text_align.halign(), VAlign::Auto),
            max_width: self
                .inner
                .filter(|_| self.multiline)
                .map(|rect| rect.size.w),
        }
    }

    pub(super) fn resolve(input: LayoutInput) -> Self {
        let caret_room = caret_room(input.caret_width);
        // One deflation, so the wrap width and measured box agree; a raw subtraction would give
        // an over-constrained field a negative wrap width.
        let inner = input
            .response_rect
            .map(|rect| rect.deflated_by(input.padding));
        let text_align = input.text_align.unwrap_or(if input.multiline {
            Align::TOP_LEFT
        } else {
            Align::LEFT
        });
        Self {
            font: input.font,
            padding: input.padding,
            multiline: input.multiline,
            text_align,
            caret_room,
            inner,
            prev_block_offset: input.prev_block_offset,
        }
    }
}

const fn caret_room(caret_width: f32) -> f32 {
    caret_width.max(0.0)
}

/// What a single-line field adds to its text's width for the caret at either end, split around
/// the glyphs by [`single_line_caret_lead`].
const fn single_line_caret_reserve(caret_room: f32) -> f32 {
    2.0 * caret_room
}

/// The part of `reserve` before glyphs aligned by `halign`: half before centered glyphs so they
/// keep the box's center, none before the others so an end-of-text caret stays inside the box.
const fn single_line_caret_lead(reserve: f32, halign: HAlign) -> f32 {
    match halign {
        HAlign::Center => reserve * 0.5,
        HAlign::Auto | HAlign::Left | HAlign::Right | HAlign::Stretch => 0.0,
    }
}

/// `padding` widened by the caret reserve of a single-line editor, so a label swapped for the
/// editor moves no glyph.
pub(crate) fn label_padding(padding: Spacing, caret_width: f32, halign: HAlign) -> Spacing {
    let reserve = single_line_caret_reserve(caret_room(caret_width));
    let lead = single_line_caret_lead(reserve, halign);
    let [left, top, right, bottom] = padding.to_array();
    Spacing::new(left + lead, top, right + reserve - lead, bottom)
}
