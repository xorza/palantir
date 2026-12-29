//! [`PannedText`]: a field's text, panned in the field's box.

use crate::widgets::scroll::scrollbars_def::ScrollBounds;
use palantir_core::{Size, Spacing, WidgetId, Window};

/// Text of a size the record knows, panned in the box of the field that holds it.
#[derive(Clone, Copy, Debug)]
pub(super) struct PannedText {
    pub(super) field: WidgetId,
    /// What the field's box keeps around the view.
    pub(super) padding: Spacing,
    pub(super) content: Size,
    /// Whether the text was wrapped in the view's width, so another width makes other text.
    pub(super) wraps: bool,
}

/// All a record sees of its field's box: a box of the same fit shows the text alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ViewFit {
    /// The field has no box yet.
    Unplaced,
    /// The text pans in this view.
    Pans(Size),
    /// The view shows all of the text, wrapped in the width given.
    Holds { wrapped_in: Option<f32> },
}

impl PannedText {
    /// The view the text has in the box `window` gives the field; `None` before its first layout.
    pub(super) fn view(&self, window: &Window) -> Option<Size> {
        let rect = window.layout_rect(self.field)?;
        Some(rect.deflated_by(self.padding).size)
    }

    pub(super) fn fit(&self, window: &Window) -> ViewFit {
        let Some(viewport) = self.view(window) else {
            return ViewFit::Unplaced;
        };
        let bounds = ScrollBounds {
            content: self.content,
            viewport,
            content_margin: Spacing::ZERO,
        };
        if bounds.pans() {
            ViewFit::Pans(viewport)
        } else {
            ViewFit::Holds {
                wrapped_in: self.wraps.then_some(viewport.w),
            }
        }
    }
}
