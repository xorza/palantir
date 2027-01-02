//! [`ShapedText`]: what a run shapes to.

use crate::text::extent::TextExtent;
use crate::text::key::TextShapeKey;

/// What a run shapes to at the width it commits to: in the layout, the answer of one
/// `ShapeRecord::Text`, of which a `Tree` records only the authoring inputs.
#[derive(Clone, Copy, Debug)]
pub struct ShapedText {
    pub extent: TextExtent,
    /// What the renderer shapes the run by, or finds it shaped under. Of a mono shaper, which files
    /// no buffer, the unbounded one.
    pub key: TextShapeKey,
}
