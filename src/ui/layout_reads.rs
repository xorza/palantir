//! [`LayoutReads`]: what a record pass took from the layout before it, checked against its own.

use crate::input::arranged::Arranged;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::math::domain::EPS;
use crate::scene::scrollbars_def::ScrollbarsDef;

/// What this pass took from the layout before it that its own layout may leave false. Cleared as a
/// pass opens, capacity kept. At most one hold a scroll away from its start, one anchor an open
/// overlay, one size a widget that records from its own, and one fit a tab strip.
#[derive(Debug, Default)]
pub(crate) struct LayoutReads {
    scrolls: Vec<ScrollHold>,
    anchors: Vec<AnchorRead>,
    sizes: Vec<SizeRead>,
    fits: Vec<FitRead>,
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

/// The size `widget`'s content was recorded for; `None` for none.
#[derive(Clone, Copy, Debug)]
struct SizeRead {
    widget: WidgetId,
    size: Option<Size>,
}

/// Content that scrolls along x in a room of another widget's width.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowFit {
    /// The scroll viewport whose content it is.
    pub(crate) content: WidgetId,
    pub(crate) room: WidgetId,
    /// What the room keeps for itself of its width.
    pub(crate) inset: f32,
}

/// Whether the content was taken to overflow its room.
#[derive(Clone, Copy, Debug)]
struct FitRead {
    fit: RowFit,
    overflows: bool,
}

impl LayoutReads {
    pub(crate) fn clear(&mut self) {
        self.scrolls.clear();
        self.anchors.clear();
        self.sizes.clear();
        self.fits.clear();
    }

    pub(crate) fn hold_scroll(&mut self, hold: ScrollHold) {
        self.scrolls.push(hold);
    }

    pub(crate) fn anchor(&mut self, widget: WidgetId, rect: Option<Rect>) {
        self.anchors.push(AnchorRead { widget, rect });
    }

    pub(crate) fn size(&mut self, widget: WidgetId, size: Option<Size>) {
        self.sizes.push(SizeRead { widget, size });
    }

    pub(crate) fn fit(&mut self, fit: RowFit, overflows: bool) {
        self.fits.push(FitRead { fit, overflows });
    }

    /// Whether the layout just made leaves any of them false. Compared exactly, as the next pass
    /// reads the same values. A widget the layout does not hold shows no size to be wrong about.
    pub(crate) fn is_stale(&self, arranged: &Arranged) -> bool {
        self.scrolls.iter().any(|hold| hold.is_stale(arranged))
            || self
                .anchors
                .iter()
                .any(|read| arranged.cascade.screen_rect(read.widget) != read.rect)
            || self.sizes.iter().any(|read| {
                let size = arranged.size(read.widget);
                size.is_some() && size != read.size
            })
            || self
                .fits
                .iter()
                .any(|read| read.fit.overflows(arranged) != read.overflows)
    }
}

impl RowFit {
    /// Whether the content is wider than its room; not before the room's first layout.
    pub(crate) fn overflows(self, arranged: &Arranged) -> bool {
        let content = arranged.scroll_content(self.content).w;
        // Compared at `EPS` so an exact fit can't flicker.
        arranged
            .size(self.room)
            .is_some_and(|room| content > (room.w - self.inset).max(0.0) + EPS)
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
