//! [`Stack`]: how a [`Widget::hstack`](crate::widget::Widget::hstack) and a
//! [`Widget::vstack`](crate::widget::Widget::vstack) put their children.

use crate::panels::axis_share;
use crate::panels::fill_item::{FillDemand, FillItem};
use crate::panels::hug_item::HugItem;
use crate::panels::justify_offsets::{JustifyOffsets, JustifyRow};
use crate::panels::layers::Layers;
use crate::panels::layout::Layout;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::place_ctx::PlaceCtx;
use crate::panels::placed_children::PlacedChildren;
use crate::primitives::layout::axis::{Axis, AxisExtent};
use crate::primitives::layout::justify::Justify;
use crate::primitives::layout::layout_child::LayoutChild;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use crate::primitives::math::num::F32Px;
use bytemuck::NoUninit;

/// The children in a row along one axis, which they share through [`axis_share`] as grid tracks do:
/// the floors of the `Fill` children are set aside, the others give way from what they want toward
/// their floors, and the `Fill` children divide the rest.
///
/// **Width in, height out.** Text wraps to the width it is given, so a row shares its width before
/// its children measure, each at its share. A height is what a child measures *to*, so the children
/// of a column measure in all of it, and their heights are shared as it places them.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
pub(crate) struct Stack {
    gap: f32,
    axis: Axis,
    justify: Justify,
    _pad: [u8; 2],
}

/// The children of a stack as they share its axis, each by its index, in record order.
#[derive(Debug, Default)]
pub(crate) struct StackWork {
    fills: Vec<FillItem<usize>>,
    /// The ones that do not fill.
    hugs: Vec<HugItem<usize>>,
    /// What each child takes of the axis.
    shares: Vec<f32>,
}

impl Stack {
    pub(crate) const fn new(axis: Axis, gap: f32, justify: Justify) -> Self {
        Self {
            gap,
            axis,
            justify,
            _pad: [0; 2],
        }
    }
}

impl Layout for Stack {
    type List = ();
    type Kept = ();
    type Work = StackWork;

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx { work, children, .. } = ctx;
        let axis = self.axis;
        let gaps = self.gap.gaps_between(children.count());
        let StackWork {
            fills,
            hugs,
            shares: _,
        } = work;
        fills.clear();
        hugs.clear();
        for idx in 0..children.count() {
            let child = children.child(idx);
            if let Some(weight) = axis.main_sizing(child.size).fill_weight() {
                let floor = children.min_content(idx, axis);
                let cap = cap(child, axis);
                fills.push(FillItem::new(idx, FillDemand { weight, floor, cap }));
            } else if axis == Axis::X {
                // The most first, as the walk for it finds the least too.
                let most = children.max_content(idx, axis);
                let least = children.min_content(idx, axis);
                hugs.push(HugItem::new(idx, least, most.max(least)));
            } else {
                hugs.push(HugItem::new(idx, 0.0, 0.0));
            }
        }
        let squeezed = axis == Axis::X && !hugs.is_empty() && {
            let rest = fills.iter().map(FillItem::floor).sum::<f32>() + gaps;
            let squeezed = !children.fits(axis, HugItem::wants(hugs) + rest);
            let budget = if squeezed {
                children.offer(axis) - rest
            } else {
                f32::INFINITY
            };
            HugItem::share(hugs, budget);
            squeezed
        };

        let mut row = MeasuredRow::new(axis);
        for item in hugs.iter_mut() {
            // A share may be more than all the room, beside a sibling that gives some back by a
            // negative margin.
            let room = if squeezed || !children.fits(axis, item.size) {
                Room::Exact(item.size)
            } else {
                Room::ALL
            };
            let child = row.measure(children, item.key, room);
            // What `place` lets it give way to, so the `Fill` shares match its: no width, as the
            // text in it is shaped.
            let floor = match axis {
                Axis::X => child.size.w,
                Axis::Y => child.floor.h,
            };
            *item = HugItem::new(item.key, floor, axis.main(child.size));
        }
        if !fills.is_empty() {
            axis_share::solve(hugs, fills, children.offer(axis) - gaps);
            for item in fills.iter() {
                row.measure(children, item.key, Room::Exact(item.size));
            }
        }
        row.measured(gaps)
    }

    // Inlined into the run that asks for it, where the compiler sees the pass behind the children
    // and calls it directly: out of line, a tree of small stacks takes a tenth longer to measure.
    #[inline]
    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        let children = ctx.children;
        if axis != self.axis {
            return Some(Layers::largest(children, axis, req));
        }
        let mut size = 0.0_f32;
        for idx in 0..children.count() {
            size += match req {
                LenReq::MinContent => children.min_content(idx, axis),
                LenReq::MaxContent => children.max_content(idx, axis),
            };
        }
        Some(size + self.gap.gaps_between(children.count()))
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx { work, children, .. } = ctx;
        let axis = self.axis;
        let count = children.count();
        let room = axis.main(children.size) - self.gap.gaps_between(count);
        let mut taken = 0.0_f32;
        let mut shared = false;
        for idx in 0..count {
            taken += axis.main(children.measured(idx).size);
            let sizing = axis.main_sizing(children.child(idx).size);
            shared |= sizing.fill_weight().is_some();
        }
        // Where none fills and all fit, each has what it measured to.
        shared |= taken > room;
        let (taken, shares) = if shared {
            let taken = work.share(children, axis, room);
            (taken, Some(work.shares.as_slice()))
        } else {
            (taken, None)
        };
        let JustifyOffsets { start, gap } = JustifyOffsets::new(
            self.justify,
            JustifyRow {
                leftover: (room - taken).max(0.0),
                gap: self.gap,
                count,
            },
        );

        let cross = AxisExtent::new(0.0, axis.cross(children.size));
        let mut at = start;
        for idx in 0..count {
            let extent = match shares {
                Some(shares) => shares[idx],
                None => axis.main(children.measured(idx).size),
            };
            let slot = axis.compose_rect(AxisExtent::new(at, extent), cross);
            children.place(idx, children.fit(idx, slot));
            at += extent + gap;
        }
    }
}

impl StackWork {
    /// Shares `room` among the measured children and answers what they take together.
    fn share(&mut self, children: &PlacedChildren<'_>, axis: Axis, room: f32) -> f32 {
        let Self {
            fills,
            hugs,
            shares,
        } = self;
        fills.clear();
        hugs.clear();
        for idx in 0..children.count() {
            let measured = children.measured(idx);
            let child = children.child(idx);
            let floor = axis.main(measured.floor);
            if let Some(weight) = axis.main_sizing(child.size).fill_weight() {
                let cap = cap(child, axis);
                fills.push(FillItem::new(idx, FillDemand { weight, floor, cap }));
            } else {
                hugs.push(HugItem::new(idx, floor, axis.main(measured.size)));
            }
        }
        axis_share::solve(hugs, fills, room);
        shares.clear();
        shares.resize(children.count(), 0.0);
        let mut taken = 0.0_f32;
        let hugs = hugs.iter().map(|item| (item.key, item.size));
        let fills = fills.iter().map(|item| (item.key, item.size));
        for (idx, share) in hugs.chain(fills) {
            shares[idx] = share;
            taken += share;
        }
        taken
    }
}

/// The most a child takes along `axis`, its margin in it.
fn cap(child: LayoutChild, axis: Axis) -> f32 {
    axis.main(child.max_size) + axis.spacing(child.margin)
}

/// What the children measured so far come to: a sum along the stack, the most across it.
#[derive(Debug)]
struct MeasuredRow {
    axis: Axis,
    main: f32,
    main_floor: f32,
    cross: f32,
    cross_floor: f32,
}

impl MeasuredRow {
    const fn new(axis: Axis) -> Self {
        Self {
            axis,
            main: 0.0,
            main_floor: 0.0,
            cross: 0.0,
            cross_floor: 0.0,
        }
    }

    /// Measures child `idx` in `main` along the stack and in all the room across it.
    fn measure(&mut self, children: &mut MeasuredChildren<'_>, idx: usize, main: Room) -> Measured {
        let axis = self.axis;
        let child = match axis {
            Axis::X => children.measure(idx, main, Room::ALL),
            Axis::Y => children.measure(idx, Room::ALL, main),
        };
        self.main += axis.main(child.size);
        self.main_floor += axis.main(child.floor);
        self.cross = self.cross.max(axis.cross(child.size));
        self.cross_floor = self.cross_floor.max(axis.cross(child.floor));
        child
    }

    fn measured(self, gaps: f32) -> Measured {
        let Self {
            axis,
            main,
            main_floor,
            cross,
            cross_floor,
        } = self;
        Measured {
            size: axis.compose_size(main + gaps, cross),
            floor: axis.compose_size(main_floor + gaps, cross_floor),
        }
    }
}

#[cfg(test)]
mod tests;
