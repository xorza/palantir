//! [`LayoutReads`]: what a record pass took from the layout before it, checked against its own.

use crate::input::arranged::Arranged;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::scene::scrollbars_def::ScrollbarsDef;

/// What this pass took from the layout before it that its own layout may leave false. Cleared as a
/// pass opens, capacity kept. At most one hold a scroll away from its start and one anchor an open
/// overlay.
#[derive(Debug, Default)]
pub(crate) struct LayoutReads {
    scrolls: Vec<ScrollHold>,
    anchors: Vec<AnchorRead>,
}

/// A settled scroll recorded away from its start: the offset its bars hold, which was clamped to
/// the box and the content of the layout before.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollHold {
    /// The widget whose box the bars were given.
    pub(crate) outer: WidgetId,
    pub(crate) bars: ScrollbarsDef,
    pub(crate) content_margin: Spacing,
}

/// Where an open overlay hung from; `None` where its trigger had no rect yet.
#[derive(Clone, Copy, Debug)]
struct AnchorRead {
    widget: WidgetId,
    rect: Option<Rect>,
}

impl LayoutReads {
    pub(crate) fn clear(&mut self) {
        self.scrolls.clear();
        self.anchors.clear();
    }

    pub(crate) fn hold_scroll(&mut self, hold: ScrollHold) {
        self.scrolls.push(hold);
    }

    pub(crate) fn anchor(&mut self, widget: WidgetId, rect: Option<Rect>) {
        self.anchors.push(AnchorRead { widget, rect });
    }

    /// Whether the layout just made leaves any of them false. Compared exactly, as the next pass
    /// reads the same values.
    pub(crate) fn is_stale(&self, arranged: &Arranged) -> bool {
        self.scrolls.iter().any(|hold| hold.is_stale(arranged))
            || self
                .anchors
                .iter()
                .any(|read| arranged.cascade.screen_rect(read.widget) != read.rect)
    }
}

impl ScrollHold {
    fn is_stale(&self, arranged: &Arranged) -> bool {
        let Some(at) = arranged.cascade.endpoint(self.outer) else {
            return false;
        };
        let outer = arranged.layout.arranged_rect(at).size;
        let content = arranged.scroll_content(self.bars.content);
        self.bars
            .bounds(outer, content, self.content_margin)
            .is_some_and(|bounds| {
                self.bars
                    .offset
                    .cmpgt(bounds.farthest(self.bars.zoom))
                    .any()
            })
    }
}
