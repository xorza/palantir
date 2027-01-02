//! One interactive node's row in the hit-test table.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;

/// One interactive row: a node whose effective `sense` is nonempty or which is focusable. Pushed
/// in paint order, so a reverse scan yields topmost-first.
///
/// Self-sufficient on purpose: carrying geometry and gates makes a hit test a dense sequential
/// scan over interactive rows, instead of a random access into its plane's
/// entry rows per candidate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitRow {
    /// Visible screen rect, the same as `EntryRow::rect`; duplicated to keep the scan sequential.
    pub rect: Rect,
    pub widget_id: WidgetId,
    /// Pointer interactions this row participates in, already cascaded: `Sense::NONE` for an
    /// invisible subtree, as declared for a disabled one, which keeps absorbing what it covers.
    pub sense: Sense,
    /// The scroll axes the widget takes the keys of, as
    /// [`Window::scroll_key_target`](crate::Window::scroll_key_target) looks for; none in a disabled
    /// or invisible subtree.
    pub key_scroll: Sense,
    /// Focus eligibility, checked by the focusable hit-test only; always `false` in a disabled or
    /// invisible subtree.
    pub focusable: bool,
    /// Disabled (this widget or any ancestor), as
    /// [`EntryRow::disabled`](crate::cascade::rows::entry_row::EntryRow::disabled). The pointer
    /// walks ignore it, as `Input::response` shows no press on a disabled widget. Focus reads it:
    /// [`Cascade::hit_test_press`](crate::cascade::Cascade::hit_test_press) ends its walk here, so a
    /// press this row absorbed focuses nothing beneath it.
    pub disabled: bool,
}
