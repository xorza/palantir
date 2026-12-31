//! One recorded plane root.

use crate::primitives::identity::widget_id::WidgetId;
use crate::scene::plane::Plane;

/// One root a plane recorded, in paint order across every plane, for the focus to find the overlay a
/// widget sits in. Same lifecycle as
/// [`ScopeRow`](crate::cascade::rows::scope_row::ScopeRow).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootRow {
    pub plane: Plane,
    pub id: WidgetId,
}
