//! Builders for patterns the cross-driver tests share: chat-message HStacks, two-column grids with wrapping text, and the paragraph they wrap. Keep narrow; generalize on a third caller.

use palantir_core::suite_internals::{NodeRecorder, TextRun};
use palantir_core::widget::Widget;
use palantir_core::{Configure, SizeSpec, TextWrap};
use palantir_widgets::{GridCell, GridLayout, Stack, Track};

/// The paragraph the wrapping cases shape: nine words, so every narrow width breaks it.
pub(crate) const PARAGRAPH: &str = "the quick brown fox jumps over the lazy dog";

/// A grid with two `Hug` columns and one `Hug` row: `paragraph` wrapping at 16 px in column 0,
/// under the id `wrapping`, and a "right column" label in column 1 that keeps it from collapsing.
pub(super) fn two_hug_cols_with_wrap(rec: &mut NodeRecorder<'_>, paragraph: &str) {
    rec.node(
        "grid",
        Widget::new(),
        GridLayout::new().tracks(&[Track::HUG], &[Track::HUG, Track::HUG]),
        |rec| {
            let wrapping = TextRun::new(paragraph, 16.0, TextWrap::WrapWithOverflow);
            rec.with_child_data(GridCell::at(0, 0), |rec| {
                rec.text_leaf("wrapping", Widget::new(), wrapping);
            });
            let label = TextRun::new("right column", 16.0, TextWrap::SingleLine);
            rec.with_child_data(GridCell::at(0, 1), |rec| {
                rec.text_leaf("right", Widget::new(), label);
            });
        },
    );
}

/// A VStack holding a `(Fill × Hug)` HStack of a Fixed `avatar_w` avatar and a `Fill` text
/// `message` wrapping at `text_px` (the chat-message pattern).
#[derive(Clone, Copy, Debug)]
pub(super) struct ChatMessage {
    pub(super) avatar_w: f32,
    pub(super) text: &'static str,
    pub(super) text_px: f32,
}

impl ChatMessage {
    pub(super) fn record(self, rec: &mut NodeRecorder<'_>) {
        rec.node("column", Widget::new(), Stack::col(), |rec| {
            rec.node(
                "row",
                Widget::new().size(SizeSpec::FILL_W),
                Stack::row(),
                |rec| {
                    rec.leaf("avatar", Widget::new().size((self.avatar_w, 40.0)));
                    let message = TextRun::new(self.text, self.text_px, TextWrap::WrapWithOverflow);
                    rec.text_leaf("message", Widget::new().size(SizeSpec::FILL_W), message);
                },
            );
        });
    }
}
