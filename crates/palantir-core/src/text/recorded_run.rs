//! [`RecordedRun`]: one recorded text as the text system is asked about it.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::align::HAlign;
use crate::text::request::TextShapeRequest;
use crate::text::wrap::TextWrap;

/// One text run of a widget: what it shapes, and how a width binds it.
#[derive(Clone, Copy, Debug)]
pub struct RecordedRun<'a> {
    /// Its number in its plane, in record order. Here and not beside the run, as a pair of the two
    /// is one more copy of the run, which cost a cold grid of texts 10 % of its frame.
    pub idx: u32,
    pub slot: TextRunSlot,
    /// Unbounded: every bounded key is derived from it.
    pub request: TextShapeRequest<'a>,
    pub wrap: TextWrap,
    /// Part of a bounded shape, as cosmic-text bakes the offset of each line into the buffer.
    pub halign: HAlign,
}

/// Per-window reuse-slot address of one text run. A hint, not an identity:
/// [`TextSystem`](crate::text::system::TextSystem) validates the stored key, so a stale slot costs
/// one refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextRunSlot {
    pub widget_id: WidgetId,
    /// Its place among the texts its widget holds itself.
    pub ordinal: u16,
}
