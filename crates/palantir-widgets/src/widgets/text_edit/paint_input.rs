//! Everything the painter needs to record one editor's frame.

use glam::Vec2;

use crate::widgets::glyph::Glyph;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::text_edit::text_geometry::TextGeometry;
use crate::widgets::text_edit::text_layout::TextLayout;
use palantir_core::widget::{Leaf, Recorder, Widget};
use palantir_core::{
    Align, Caret, Chrome, Configure, Display, HAlign, Layers, PaintAnimation, Rect, RgbaF32, Shape,
    Size, Spacing, TextStyle, TextWrap, WidgetId,
};

#[derive(Debug)]
pub(super) struct PaintInput<'a> {
    pub(super) chrome: Chrome,
    pub(super) icon: Option<FieldIcon<'a>>,
    /// The text block's node, a child of the field so the layout engine places it.
    pub(super) block_id: WidgetId,
    pub(super) text: &'a str,
    /// `Some(width)` while an input method composes: the wash rects cover the composition and
    /// paint as underlines `width` thick in the text color.
    pub(super) preedit_underline: Option<f32>,
    pub(super) placeholder: &'a str,
    pub(super) geometry: TextGeometry,
    pub(super) selection_rects: &'a [Rect],
    pub(super) selection_color: RgbaF32,
    pub(super) text_style: TextStyle,
    pub(super) placeholder_color: RgbaF32,
    pub(super) scroll: ScrollState,
    pub(super) caret: Option<CaretPaint>,
}

/// The icon of a field, and what stands the text off it.
#[derive(Clone, Copy, Debug)]
pub(super) struct FieldIcon<'a> {
    pub(super) glyph: Glyph<'a>,
    pub(super) id: WidgetId,
    /// The box the text pans in, past the icon.
    pub(super) text_box: WidgetId,
    pub(super) gap: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CaretPaint {
    pub(super) pos: Caret,
    pub(super) width: f32,
    pub(super) color: RgbaF32,
    pub(super) animation: Option<PaintAnimation>,
}

impl PaintInput<'_> {
    /// Records `widget`, whose `Hug` axes fit the block. The block is the field's
    /// content, not a minimum, so an authored `Fixed` or max size wins and the text past it
    /// scrolls, as CSS's `height` beats an `<input>`'s line box. Refused: a minimum size of the
    /// block, which outranked every authored size.
    ///
    /// The field's clip ends at its padding, which would cut an icon away, so with one the padding,
    /// the clip and the pan go to a box of their own past it, as a `Scroll` holds its viewport.
    pub(super) fn record(self, ui: &mut Recorder, mut widget: Widget) {
        let chrome = Some(&self.chrome);
        let Some(icon) = self.icon else {
            return widget.record(ui, chrome, Layers::new(), |ui| self.record_block(ui));
        };
        let padding = widget.authored().padding().unwrap_or(Spacing::ZERO);
        let [left, top, _, bottom] = padding.to_array();
        let align = Align::new(HAlign::Left, self.geometry.layout.text_align.valign());
        let stand = Widget::new()
            .id(icon.id)
            .align(align)
            .margin(Spacing::new(left, top, 0.0, bottom));
        let lead = self.text_style.line_height() + icon.gap;
        let text_box = widget
            .split_body(icon.text_box)
            .margin(Spacing::ZERO.with_left(lead));
        widget.record(ui, chrome, Layers::new(), |ui| {
            icon.glyph.record(ui, stand, &self.text_style);
            text_box.record(ui, None, Layers::new(), |ui| self.record_block(ui));
        });
    }

    fn record_block(&self, ui: &mut Recorder) {
        let layout = self.geometry.layout;
        let text_color = self.text_style.color;
        self.block(layout, ui.display())
            .record(ui, None, Leaf, |ui| {
                for rect in self.selection_rects {
                    let (at, color) = match self.preedit_underline {
                        None => (*rect, self.selection_color),
                        Some(width) => (
                            Rect::new(
                                rect.min.x,
                                rect.min.y + rect.size.h - width,
                                rect.size.w,
                                width,
                            ),
                            text_color,
                        ),
                    };
                    ui.add_shape(Shape::rect().at(at), color);
                }

                let (display, color) = if self.text.is_empty() {
                    (self.placeholder, self.placeholder_color)
                } else {
                    (self.text, text_color)
                };
                if !display.is_empty() {
                    ui.add_shape(
                        Shape::text(display, layout.font)
                            .at_origin(Vec2::ZERO)
                            .wrap(if layout.multiline {
                                TextWrap::Wrap
                            } else {
                                TextWrap::Scroll
                            })
                            .align(layout.text_align),
                        color,
                    );
                }

                if let Some(caret) = self.caret {
                    // Block-local and unclamped: a clamp would use the widget's box, which is
                    // still a frame stale; the field's clip keeps the caret inside.
                    let rect = Rect::new(
                        caret.pos.x,
                        caret.pos.y_top,
                        caret.width,
                        caret.pos.line_height,
                    );
                    let shape = Shape::rect().at(rect);
                    let added = ui.add_shape(shape, caret.color);
                    if let Some(animation) = caret.animation {
                        added.animate(animation);
                    }
                }
            });
    }

    fn block_size(&self, layout: TextLayout) -> Size {
        layout.block_size(self.geometry.display_size)
    }

    /// The node the run, the wash and the caret are recorded against.
    ///
    /// Its place inside the inner rect is the layout engine's: an alignment needs the rect, which
    /// record time lacks, so `arrange` resolves it and the field aligns right on its first frame.
    ///
    /// Pinned to what the probe measured, since hugging would take the minimum a scrolling run
    /// reports (nothing). Not held to the field's width: a panned axis reports no min-content.
    ///
    /// The caret's reserve is added, not deflated out of the aligned rect, so an end-of-line
    /// caret falls inside its block. Its lead is a margin, so the block's origin is the glyphs', and
    /// the rest is padding, so the run wraps at the width the probe measured it to.
    ///
    /// The scroll rides as a transform ([`ScrollState::transform`], as a `Scroll` viewport does),
    /// keeping the three shapes in one frame of reference.
    fn block(&self, layout: TextLayout, display: Display) -> Widget {
        let size = self.block_size(layout);
        let lead = layout.caret_lead();
        let trail = layout.caret_reserve() - lead;
        Widget::new()
            .id(self.block_id)
            .size((size.w - lead, size.h))
            .margin(Spacing::ZERO.with_left(lead))
            .padding(Spacing::ZERO.with_right(trail))
            .align(layout.text_align)
            .transform(self.scroll.transform(Vec2::ZERO, display))
    }
}
