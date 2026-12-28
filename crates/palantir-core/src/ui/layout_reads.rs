//! [`LayoutReads`]: what a record pass took from the layout before it, checked against its own.

use glam::Vec2;

use crate::input::arranged::Arranged;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::math::domain::EPS;
use crate::scene::scrollbars_def::{PanBand, ScrollBounds, ScrollbarsDef};

/// How far, in logical px, a widget may stand from where a pass took it to be with nothing to record
/// again: a center is a difference of two places on the surface, which an `f32` holds to 1/128 px at
/// 100,000 px, so a widget that moves with its base rounds apart by that much. A 32nd of a pixel
/// does not show.
const PLACE_SLACK: f32 = 1.0 / 32.0;

/// What this pass took from the layout before it that its own layout may leave false. Cleared as a
/// pass opens, capacity kept. At most one hold a scroll away from its start, one anchor an open
/// overlay, one size a widget that records from its own, one fit a tab strip, one view a text field,
/// and one center a widget that something is drawn to.
#[derive(Debug, Default)]
pub(crate) struct LayoutReads {
    scrolls: Vec<ScrollHold>,
    anchors: Vec<AnchorRead>,
    sizes: Vec<SizeRead>,
    fits: Vec<FitRead>,
    views: Vec<ViewRead>,
    centers: Vec<CenterRead>,
}

/// A scroll recorded away from its start: the offset its bars hold, which was settled in the box
/// and on the content of the layout before.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct ScrollHold {
    /// The widget whose box the bars were given.
    pub outer: WidgetId,
    pub bars: ScrollbarsDef,
    pub content_margin: Spacing,
    pub band: PanBand,
}

/// Where an open overlay hung from; `None` where its trigger had no rect yet.
#[derive(Clone, Copy, Debug)]
struct AnchorRead {
    widget: WidgetId,
    rect: Option<Rect>,
}

/// The size `widget` had; `None` where that layout held no such widget.
#[derive(Clone, Copy, Debug)]
struct SizeRead {
    widget: WidgetId,
    size: Option<Size>,
}

/// Where the pass took `widget` to stand in `within`; `None` where it did not know.
#[derive(Clone, Copy, Debug)]
struct CenterRead {
    widget: WidgetId,
    within: WidgetId,
    center: Option<Vec2>,
}

/// Content that scrolls along x in a room of another widget's width.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct RowFit {
    /// The scroll viewport whose content it is.
    pub content: WidgetId,
    pub room: WidgetId,
    /// What the room keeps for itself of its width.
    pub inset: f32,
}

/// Whether the content was taken to overflow its room.
#[derive(Clone, Copy, Debug)]
struct FitRead {
    fit: RowFit,
    overflows: bool,
}

/// Content whose size the record knows, panned in the box of the widget that holds it.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct PannedContent {
    pub widget: WidgetId,
    /// What the widget's box keeps around the view.
    pub padding: Spacing,
    pub content: Size,
    /// Whether the content was wrapped in the view's width, so another width makes other content.
    pub wraps: bool,
}

/// The size the content's widget had; `None` before its first layout.
#[derive(Clone, Copy, Debug)]
struct ViewRead {
    panned: PannedContent,
    size: Option<Size>,
}

impl LayoutReads {
    pub(crate) fn clear(&mut self) {
        self.scrolls.clear();
        self.anchors.clear();
        self.sizes.clear();
        self.fits.clear();
        self.views.clear();
        self.centers.clear();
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

    pub(crate) fn view(&mut self, panned: PannedContent, size: Option<Size>) {
        self.views.push(ViewRead { panned, size });
    }

    pub(crate) fn center(&mut self, widget: WidgetId, within: WidgetId, center: Option<Vec2>) {
        self.centers.push(CenterRead {
            widget,
            within,
            center,
        });
    }

    /// Whether the layout just made leaves any of them false. Compared exactly, as the next pass
    /// reads the same values, but for a center ([`PLACE_SLACK`]).
    pub(crate) fn is_stale(&self, arranged: &Arranged) -> bool {
        self.scrolls.iter().any(|hold| hold.is_stale(arranged))
            || self
                .anchors
                .iter()
                .any(|read| arranged.cascade.screen_rect(read.widget) != read.rect)
            || self
                .sizes
                .iter()
                .any(|read| arranged.size(read.widget) != read.size)
            || self
                .fits
                .iter()
                .any(|read| read.fit.overflows(arranged) != read.overflows)
            || self.views.iter().any(|read| read.is_stale(arranged))
            || self.centers.iter().any(|read| read.is_stale(arranged))
    }
}

impl CenterRead {
    /// A widget the layout does not hold stands nowhere else.
    fn is_stale(self, arranged: &Arranged) -> bool {
        arranged
            .center_in(self.widget, self.within)
            .is_some_and(|now| {
                self.center
                    .is_none_or(|taken| (now - taken).abs().max_element() > PLACE_SLACK)
            })
    }
}

impl PannedContent {
    /// The view the content has in a widget of `size`.
    pub(crate) fn view(self, size: Size) -> Size {
        size.deflated_by(self.padding)
    }

    fn pans_in(self, size: Size) -> bool {
        ScrollBounds {
            content: self.content,
            viewport: self.view(size),
            content_margin: Spacing::ZERO,
        }
        .pans()
    }
}

impl ViewRead {
    /// Another size changes nothing for content that fits in both, unless it wraps and the width is
    /// another.
    fn is_stale(self, arranged: &Arranged) -> bool {
        let now = arranged.size(self.panned.widget);
        if now == self.size {
            return false;
        }
        let width = |size: Option<Size>| size.map(|size| size.w);
        (self.panned.wraps && width(now) != width(self.size))
            || [self.size, now]
                .into_iter()
                .any(|size| size.is_none_or(|size| self.panned.pans_in(size)))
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
                let ScrollbarsDef { offset, zoom, .. } = self.bars;
                bounds.settled(offset, zoom, self.band) != offset
            })
    }
}
