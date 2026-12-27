//! Everything the painter needs to record one editor's frame.

use glam::Vec2;

use crate::display::Display;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::paint::chrome::Chrome;
use crate::shape::Shape;
use crate::shape::paint_animation::PaintAnimation;
use crate::text::probe::Caret;
use crate::text::wrap::TextWrap;
use crate::ui::recorder::Recorder;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::text_edit::text_geometry::TextGeometry;
use crate::widgets::text_edit::text_layout::TextLayout;

#[derive(Debug)]
pub(super) struct PaintInput<'a> {
    pub(super) chrome: Chrome,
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
    pub(super) text_color: RgbaF32,
    pub(super) placeholder_color: RgbaF32,
    pub(super) scroll: ScrollState,
    pub(super) caret: Option<CaretPaint>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CaretPaint {
    pub(super) pos: Caret,
    pub(super) width: f32,
    pub(super) color: RgbaF32,
    pub(super) animation: Option<PaintAnimation>,
}

impl PaintInput<'_> {
    /// Records `widget` with its `Hug` axes sized to the block. The block is the field's
    /// content, not a minimum, so an authored `Fixed` or max size wins and the text past it
    /// scrolls, as CSS's `height` beats an `<input>`'s line box. Refused: a minimum size of the
    /// block, which outranked every authored size.
    pub(super) fn record(self, ui: &mut Recorder, mut widget: Widget) {
        let layout = self.geometry.layout;
        widget.fit_scroll_content();

        let block = self.block(layout, ui.display());
        widget.record(ui, Some(&self.chrome), |ui| {
            block.record(ui, None, |ui| {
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
                            self.text_color,
                        ),
                    };
                    ui.add_shape(Shape::rect().at(at), color);
                }

                let (display, color) = if self.text.is_empty() {
                    (self.placeholder, self.placeholder_color)
                } else {
                    (self.text, self.text_color)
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
                    if let Some(added) = ui.add_shape(shape, caret.color)
                        && let Some(animation) = caret.animation
                    {
                        added.animate(animation);
                    }
                }
            });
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
        Widget::leaf()
            .id(self.block_id)
            .size((Sizing::fixed(size.w - lead), Sizing::fixed(size.h)))
            .margin(Spacing::new(lead, 0.0, 0.0, 0.0))
            .padding(Spacing::new(0.0, 0.0, trail, 0.0))
            .align(layout.text_align)
            .transform(self.scroll.transform(Vec2::ZERO, display))
    }
}
