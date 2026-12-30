//! A child as its parent places it: the extent and alignment offset a slot gives it.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::{Align, AxisAlign};
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::layout_core::LayoutCore;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::sizing::Sizing;
use glam::{BVec2, Vec2};

/// A child about to be placed: its box and what it measured to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedChild<'a> {
    pub(crate) layout: &'a LayoutCore,
    pub(crate) bounds: &'a BoundsExtras,
    /// Its width has no give; see [`Measured::with_width_kept`].
    pub(crate) measured: Measured,
    /// The axes whose parent scrolls, on which nothing gives way.
    pub(crate) rigid: BVec2,
}

impl PlacedChild<'_> {
    /// This child with no give on the axes `rigid` sets.
    pub(crate) const fn rigid_on(self, rigid: BVec2) -> Self {
        Self {
            measured: self.measured.rigid_on(rigid),
            rigid,
            ..self
        }
    }

    /// Placed into `slot` on both axes, an axis its own align leaves `Auto` by `fallback`.
    #[inline]
    pub(crate) fn arrange_rect(self, fallback: Align, slot: Rect) -> Rect {
        self.fit(self.layout.meta.align().or(fallback), slot)
    }

    /// Outer size arranged into `slot` with no alignment, for callers that place by other means.
    pub(crate) fn arrange_size(self, slot: Size) -> Size {
        let slot = Rect {
            min: Vec2::ZERO,
            size: slot,
        };
        self.fit(Align::default(), slot).size
    }

    #[inline]
    fn fit(self, align: Align, slot: Rect) -> Rect {
        let Self {
            layout,
            bounds,
            measured,
            rigid: _,
        } = self;
        let margin = layout.margin.sums();
        let floor = self.give_way_floor();
        let x = AxisFit {
            sizing: layout.size.w(),
            min: bounds.min_size.w + margin.w,
            max: bounds.max_size.w + margin.w,
            desired: measured.size.w,
            floor: floor.w,
        }
        .place(align.axis(Axis::X), slot.size.w);
        let y = AxisFit {
            sizing: layout.size.h(),
            min: bounds.min_size.h + margin.h,
            max: bounds.max_size.h + margin.h,
            desired: measured.size.h,
            floor: floor.h,
        }
        .place(align.axis(Axis::Y), slot.size.h);
        Rect {
            min: slot.min + Vec2::new(x.offset, y.offset),
            size: Size::new(x.size, y.size),
        }
    }

    /// What this child gives way to in a slot smaller than it measured to: its floor (see
    /// [`Measured::with_width_kept`]). Content that cannot shrink overflows its parent; a stack,
    /// grid or scroll that can shrink shares the slot.
    ///
    /// A `Scroll` viewport gives way fully, since it clips, but not where its parent scrolls, as the
    /// parent's content extent is what it measured, nor where it is `Fixed`, which overflows its
    /// parent in every mode: a field that may shrink is `Fill` with a maximum. Refused: a viewport
    /// that gives way whatever its sizing, as a flex item does in CSS, which gives `Fixed` two
    /// meanings.
    #[inline]
    const fn give_way_floor(&self) -> Size {
        let Self {
            layout,
            measured,
            rigid,
            ..
        } = self;
        if !layout.meta.pans().is_any() {
            return measured.floor;
        }
        let kept = BVec2::new(
            rigid.x || layout.size.w().fixed_value().is_some(),
            rigid.y || layout.size.h().fixed_value().is_some(),
        );
        measured.size.select(kept, Size::ZERO)
    }
}

/// One axis of a child about to take a slot, each length margin included.
#[derive(Clone, Copy, Debug)]
struct AxisFit {
    sizing: Sizing,
    min: f32,
    max: f32,
    /// What it measured to.
    desired: f32,
    /// What it gives way to in a slot smaller than `desired`.
    floor: f32,
}

/// One axis's arranged extent and its alignment offset.
#[derive(Debug)]
struct AxisPlacement {
    size: f32,
    offset: f32,
}

impl AxisFit {
    /// `Fixed` keeps its measured extent; `Fill` and `Stretch` grow to the slot. In a smaller slot
    /// a child gives way, not below its floor.
    #[inline]
    const fn place(self, align: AxisAlign, slot: f32) -> AxisPlacement {
        let Self {
            sizing,
            min,
            max,
            desired,
            floor,
        } = self;
        let stretch = sizing.fill_weight().is_some()
            || matches!(align, AxisAlign::Stretch) && sizing.fixed_value().is_none();
        let room = slot.max(floor);
        let size = if stretch { room } else { desired.min(room) }.clamp(min, max);
        // Floored at zero like `Align::place_in`: oversized content pins to the leading edge.
        let offset = align.offset_in(slot, size).max(0.0);
        AxisPlacement { size, offset }
    }
}
