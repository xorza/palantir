//! The editor's text layout plus everything only the shape probe answers.

use std::ops::Range;

use crate::widgets::text_edit::text_layout::TextLayout;
use palantir_core::parts::TextPos;
use palantir_core::widget::Recorder;
use palantir_core::{Caret, Rect, Size};

#[derive(Clone, Copy, Debug)]
struct Probed {
    measured: Size,
    caret_pos: Caret,
}

#[derive(Debug)]
pub(super) struct GeometryInput<'a> {
    pub(super) layout: TextLayout,
    pub(super) text: &'a str,
    pub(super) placeholder: &'a str,
    pub(super) caret: TextPos,
    pub(super) selection: Option<Range<usize>>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TextGeometry {
    pub(super) layout: TextLayout,
    pub(super) content_size: Size,
    /// [`Self::content_size`], or the placeholder's size for an empty run with one.
    pub(super) display_size: Size,
    pub(super) caret_pos: Caret,
}

impl TextGeometry {
    pub(super) fn resolve(
        ui: &mut Recorder,
        input: GeometryInput<'_>,
        selection_rects: &mut Vec<Rect>,
    ) -> Self {
        let layout = input.layout;
        // Scoped: the content probe's exclusive shaper borrow must end before the next probe.
        let Probed {
            measured,
            caret_pos,
        } = {
            let probe = ui.probe_text(layout.run(input.text));
            match input.selection {
                Some(selection) => probe.selection_rects(selection, selection_rects),
                None => selection_rects.clear(),
            }
            Probed {
                measured: probe.size(),
                caret_pos: probe.caret(input.caret),
            }
        };
        let placeholder_measured = if input.text.is_empty() && !input.placeholder.is_empty() {
            ui.probe_text(layout.run(input.placeholder)).size()
        } else {
            measured
        };
        Self {
            layout,
            content_size: measured,
            display_size: placeholder_measured,
            caret_pos,
        }
    }

    /// What the view pans over: one axis, with nothing on the other. The caret's room past the last
    /// glyph scrolls with a single line.
    pub(super) fn scroll_content(&self) -> Size {
        let Size { w, h } = self.content_size;
        if self.layout.multiline {
            Size::new(0.0, h)
        } else {
            Size::new(w + self.layout.caret_reserve(), 0.0)
        }
    }
}
