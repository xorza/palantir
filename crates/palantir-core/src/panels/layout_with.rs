//! [`LayoutWith`]: a layout with what it reads beside its settings.

use crate::panels::layout::Layout;
use crate::primitives::identity::widget_id::WidgetId;

/// A [`Layout`] with what it reads beside its settings, from [`Layout::with_list`] and
/// [`Layout::beside`], for [`Widget::record`](crate::widget::Widget::record).
#[derive(Clone, Copy, Debug)]
#[must_use = "a layout does nothing until a widget records by it"]
pub struct LayoutWith<L, I> {
    pub(crate) layout: L,
    pub(crate) list: I,
    pub(crate) viewport: Option<WidgetId>,
}

impl<L: Layout, I> LayoutWith<L, I> {
    pub(crate) const fn new(layout: L, list: I) -> Self {
        Self {
            layout,
            list,
            viewport: None,
        }
    }

    /// Beside `viewport` too, as [`Layout::beside`].
    pub fn beside(self, viewport: WidgetId) -> Self {
        Self {
            viewport: Some(viewport),
            ..self
        }
    }
}
