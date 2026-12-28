//! [`Arranged`]: the latest arranged frame, which an input event means something against.

use glam::Vec2;

use crate::cascade::Cascade;
use crate::layout::Layout;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;

/// The latest record pass's cascade and layout, read together: the cascade locates a widget and
/// holds its transform, the layout its arranged rect. The encoder reads this too, under a type
/// named for input, which is why it keeps a name of its own.
#[derive(Debug, Default)]
pub(crate) struct Arranged {
    pub(crate) cascade: Cascade,
    pub(crate) layout: Layout,
}

impl Arranged {
    /// The size the layout gave `id`, or `None` where that pass holds no such widget.
    pub(crate) fn size(&self, id: WidgetId) -> Option<Size> {
        self.cascade
            .endpoint(id)
            .map(|at| self.layout.arranged_rect(at).size)
    }

    /// The center of `id` from the corner of `within`, each as laid out; `None` where that pass does
    /// not hold both.
    pub(crate) fn center_in(&self, id: WidgetId, within: WidgetId) -> Option<Vec2> {
        let rect = |id| {
            let at = self.cascade.endpoint(id)?;
            Some(self.layout.arranged_rect(at))
        };
        Some(rect(id)?.center() - rect(within)?.min)
    }

    /// Where `local`, from the origin of `id`'s layout rect, stands on the surface, unclipped;
    /// `None` where that pass holds no such widget.
    pub(crate) fn on_surface(&self, id: WidgetId, local: Rect) -> Option<Rect> {
        let at = self.cascade.endpoint(id)?;
        Some(self.cascade.entry(at).transform.apply_rect(Rect {
            min: self.layout.arranged_rect(at).min + local.min,
            size: local.size,
        }))
    }

    /// The content extent the scroll viewport `id` measured in that pass, before zoom;
    /// `Size::ZERO` for a non-viewport or a widget not yet laid out.
    #[inline]
    pub(crate) fn scroll_content(&self, id: WidgetId) -> Size {
        self.cascade
            .endpoint(id)
            .map_or(Size::ZERO, |endpoint| self.layout.scroll_content(endpoint))
    }
}
