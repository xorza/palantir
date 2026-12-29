//! What is known about an editor's text box before the shape probe runs.

use glam::Vec2;
use palantir_core::{Align, GlyphFont, HAlign, Rect, Size, Spacing, TextRun, TextWrap, VAlign};

#[derive(Clone, Copy, Debug)]
pub(super) struct LayoutInput {
    /// The field's layout size, in whose width a multi-line one wraps; `None` before it is arranged.
    pub(super) size: Option<Size>,
    pub(super) padding: Spacing,
    pub(super) caret_width: f32,
    pub(super) font: GlyphFont,
    pub(super) multiline: bool,
    pub(super) text_align: Option<Align>,
}

/// The shaping parameters known before the shape probe runs, the same for a record and for the input
/// that hit-tests the last one; probe output lands in
/// [`TextGeometry`](crate::widgets::text_edit::text_geometry::TextGeometry).
#[derive(Clone, Copy, Debug)]
pub(super) struct TextLayout {
    pub(super) font: GlyphFont,
    pub(super) padding: Spacing,
    pub(super) multiline: bool,
    /// Where a multi-line field wraps; `None` for a single line, and before the field is arranged.
    wrap_width: Option<f32>,
    pub(super) text_align: Align,
    /// The caret's drawn width, clamped.
    pub(super) caret_room: f32,
}

impl TextLayout {
    /// The box the block aligns by: floored at one line, as
    /// [`TextStyle::block_height`](palantir_core::TextStyle::block_height) measures it, so an
    /// empty field is as high as its first character, as Flutter's `RenderEditable` floors at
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
            display.h.max(self.font.line_height.ceil()),
        )
    }

    /// Room the block keeps for the caret at both ends of a row.
    pub(super) const fn caret_reserve(&self) -> f32 {
        caret_reserve(self.caret_room)
    }

    pub(super) const fn caret_lead(&self) -> f32 {
        caret_lead(self.caret_reserve(), self.text_align.halign())
    }

    /// This field's shaping parameters as the run
    /// [`Recorder::probe_text`](palantir_core::widget::Recorder::probe_text) shapes: a multi-line
    /// field wraps at its inner width less [`Self::caret_reserve`], so the caret at the end of a
    /// full row stays inside; a single line is unbounded.
    pub(super) const fn run<'a>(&self, text: &'a str) -> TextRun<'a> {
        TextRun {
            text,
            font: self.font,
            wrap: if self.multiline {
                TextWrap::Wrap
            } else {
                TextWrap::SingleLine
            },
            align: Align::new(self.text_align.halign(), VAlign::Auto),
            max_width: self.wrap_width,
        }
    }

    pub(super) fn resolve(input: LayoutInput) -> Self {
        let caret_room = caret_room(input.caret_width);
        // Each inset clamps at zero, or an over-constrained field has a negative wrap width.
        let wrap_width = input.size.filter(|_| input.multiline).map(|size| {
            let inner = Rect {
                min: Vec2::ZERO,
                size,
            }
            .deflated_by(input.padding)
            .size;
            (inner.w - caret_reserve(caret_room)).max(0.0)
        });
        let text_align = input.text_align.unwrap_or(if input.multiline {
            Align::TOP_LEFT
        } else {
            Align::LEFT
        });
        Self {
            font: input.font,
            padding: input.padding,
            multiline: input.multiline,
            wrap_width,
            text_align,
            caret_room,
        }
    }
}

const fn caret_room(caret_width: f32) -> f32 {
    caret_width.max(0.0)
}

/// What a field adds to its text's width for the caret at either end, split around the glyphs by
/// [`caret_lead`].
const fn caret_reserve(caret_room: f32) -> f32 {
    2.0 * caret_room
}

/// The part of `reserve` before glyphs aligned by `halign`: half before centered glyphs so they
/// keep the box's center, none before the others so an end-of-text caret stays inside the box.
const fn caret_lead(reserve: f32, halign: HAlign) -> f32 {
    match halign {
        HAlign::Center => reserve * 0.5,
        HAlign::Auto | HAlign::Left | HAlign::Right | HAlign::Stretch => 0.0,
    }
}

/// `padding` widened by the caret reserve of an editor, so a label swapped for the
/// editor moves no glyph.
pub(crate) fn label_padding(padding: Spacing, caret_width: f32, halign: HAlign) -> Spacing {
    let reserve = caret_reserve(caret_room(caret_width));
    let lead = caret_lead(reserve, halign);
    let [left, top, right, bottom] = padding.to_array();
    Spacing::new(left + lead, top, right + reserve - lead, bottom)
}
