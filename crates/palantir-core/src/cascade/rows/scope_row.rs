//! One declared input scope.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::claim::Claim;
use crate::primitives::input::key_scope::KeyScope;
use crate::scene::plane::Plane;

/// One declared input scope, in paint order across every plane; the table
/// [`crate::input::Input`] resolves a key press against.
///
/// Not a column on [`EntryRow`](crate::cascade::rows::entry_row::EntryRow): scopes are a handful
/// per frame, and containment is answered by
/// [`Cascade::is_within`](crate::cascade::Cascade::is_within). Cleared on a full rebuild and
/// refilled by that walk; a refresh keeps it as is, as the cascade key proves it unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScopeRow {
    pub(crate) plane: Plane,
    pub(crate) id: WidgetId,
    pub(crate) keys: KeyScope,
    pub(crate) claim: Claim,
}
