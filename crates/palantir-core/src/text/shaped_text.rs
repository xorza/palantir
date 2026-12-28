//! The layout-side result of shaping one text run.

use crate::text::extent::TextExtent;
use crate::text::key::TextShapeKey;

/// Result of shaping one `ShapeRecord::Text` in the measure pass; `Tree` records only the
/// authoring inputs.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct ShapedText {
    pub extent: TextExtent,
    /// The buffer the renderer replays; `None` where the run shaped none (never in production,
    /// every run under the gated mono metric).
    pub key: Option<TextShapeKey>,
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::text::key::TextShapeKey;
    use crate::text::shaped_text::ShapedText;

    impl ShapedText {
        /// The key of the buffer this run shaped under; panics where none was shaped.
        pub const fn buffer_key(&self) -> TextShapeKey {
            self.key.expect("this fixture shapes a buffer")
        }
    }
}
