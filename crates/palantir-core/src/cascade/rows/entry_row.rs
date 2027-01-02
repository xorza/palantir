//! One node's row in the cascade's response-lookup table.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;

/// One per-node cascade row, in its plane's
/// [`PlaneCascade`](crate::cascade::plane_cascade::PlaneCascade).
///
/// Array-of-structs on purpose: every consumer is a single-index gather ([`crate::widget::Recorder::response_for`]
/// reads the whole row once per widget per frame), so interleaving them puts a lookup on one
/// cache line, where columns used three. The opposite call from `Recorded.nodes: NodeRecords`,
/// whose columns the measure/arrange passes walk. Hit testing reads
/// [`HitRow`](crate::cascade::rows::hit_row::HitRow), not this table.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntryRow {
    pub rect: Rect,
    /// The cumulative ancestor transform mapping this node's layout rect into unclipped surface
    /// space, `IDENTITY` when untransformed. Surfaced via `Response::transform`.
    pub transform: TranslateScale,
    /// Effective disabled (self or any ancestor), on which `Input::response` shows no press.
    pub disabled: bool,
    /// Hidden, collapsed or put nowhere by its panel, itself or by any ancestor.
    pub invisible: bool,
}
