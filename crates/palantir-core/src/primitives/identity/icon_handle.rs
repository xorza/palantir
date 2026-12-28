//! [`IconHandle`] — one icon of one loaded set. Lives in `primitives` because `shape` records it.

use crate::primitives::geometry::size::Size;
use crate::primitives::identity::icon_ref::IconRef;

/// Names one icon of one loaded set, with the size its artwork was drawn at. `Copy`, so it carries
/// `view_box` and icon-fit resolution needs no registry lookup.
///
/// **It owns nothing**, unlike [`ImageHandle`](crate::ImageHandle): the [`IconSet`](crate::IconSet)
/// keeps the set loaded, and a handle outliving every clone of it panics when drawn. From
/// [`IconSet::by_name`](crate::IconSet::by_name); consumed by [`IconPaint`](crate::IconPaint).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconHandle {
    #[doc(hidden)]
    pub icon: IconRef,
    /// The artwork's viewBox extent in logical px. Read-only: the shape hash omits it because one
    /// `(set, icon)` pair has one value, so a writable field could move the painted rect unseen.
    view_box: Size,
}

impl IconHandle {
    pub(crate) const fn new(icon: IconRef, view_box: Size) -> Self {
        Self { icon, view_box }
    }

    /// The size the artwork was drawn at in logical px, the size to give its node: the SVG's width
    /// and height, or its viewBox's extent where it has none. Valid to read after the set is gone;
    /// drawing is not.
    #[inline]
    pub const fn view_box(self) -> Size {
        self.view_box
    }
}
