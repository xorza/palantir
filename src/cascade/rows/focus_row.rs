//! One focusable node.

use crate::primitives::identity::widget_id::WidgetId;
use crate::scene::plane::Plane;

/// One node that takes focus, in paint order across every plane: focusable, and neither disabled nor
/// invisible (the rule [`HitRow::focusable`](crate::cascade::rows::hit_row::HitRow::focusable) applies to
/// a press). Same lifecycle as [`ScopeRow`](crate::cascade::rows::scope_row::ScopeRow).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FocusRow {
    pub(crate) plane: Plane,
    /// The root of the tree the node was recorded under; what a trap domain is named by.
    pub(crate) root: WidgetId,
    pub(crate) id: WidgetId,
    pub(crate) idx: i16,
    /// Tab lands here, as it kept its [`Configure::tab_stop`](crate::Configure::tab_stop), and does
    /// not only go on from here.
    pub(crate) stop: bool,
}
