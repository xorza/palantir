//! The layout-side result of shaping one text run.

use crate::text::extent::TextExtent;
use crate::text::key::TextShapeKey;

/// Result of shaping one `ShapeRecord::Text` in the measure pass; `Tree` records only the
/// authoring inputs.
#[derive(Clone, Copy, Debug)]
pub struct ShapedText {
    pub extent: TextExtent,
    /// What the renderer shapes the run by, or finds it shaped under.
    pub key: TextShapeKey,
}
