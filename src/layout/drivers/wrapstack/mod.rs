//! WrapStack driver: HStack/VStack that wraps to a new line when the next child would not fit
//! the remaining main-axis budget. Cross extent = sum of line cross-extents plus line gaps.
//!
//! `gap` is within-line spacing; `line_gap` is between lines. Main-axis `Sizing::fill` is treated
//! as `Hug`, since consuming the row leftover would need a per-line distribution this driver does
//! not define. Cross-axis Fill works as in Stack: each line's cross size is the max child cross,
//! and Fill children grow to it without shrinking below their measured content.

use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::layout::offer;
use crate::scene::tree::Tree;

use crate::layout::depth_scratch::DepthScratch;
use crate::layout::drivers::LayoutDriver;
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_range::IntrinsicRange;
use crate::layout::intrinsic::len_req::LenReq;
use crate::layout::justify_offsets::{JustifyOffsets, JustifyRow};
use crate::layout::measured::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::{Axis, AxisExtent};
use crate::primitives::math::num::F32Px;
use crate::scene::tree::node_id::NodeId;

/// One child's measured contribution to the current line.
#[derive(Clone, Copy, Debug)]
struct ChildPack {
    main: f32,
    cross: f32,
}

impl ChildPack {
    #[inline]
    const fn on(axis: Axis, d: Size) -> Self {
        Self {
            main: axis.main(d),
            cross: axis.cross(d),
        }
    }
}

/// The extent of the children on one line.
#[derive(Clone, Copy, Debug)]
struct LinePack {
    main: f32,
    /// The longest the line was as it filled. A child pulled back by a negative margin shortens the
    /// line after others had to fit it, so this is the extent that keeps the line whole.
    main_peak: f32,
    /// Not under zero where margins pull every child out past its size, as a stack's.
    cross: f32,
}

/// How far a line may pass its budget, logical px: a Hug stack is arranged at its own widest line,
/// which comes back through its padding a rounding step short.
const FIT_TOLERANCE: f32 = 1.0 / 64.0;

/// The line being filled, and what it breaks against. The wrap decision and line-extent
/// arithmetic live here so measure and arrange cannot drift.
#[derive(Debug)]
struct LinePacker {
    /// `None` before the first child.
    line: Option<LinePack>,
    gap: f32,
    /// The main-axis extent a line breaks against.
    budget: f32,
}

impl LinePacker {
    #[inline]
    const fn new(gap: f32, budget: f32) -> Self {
        Self {
            line: None,
            gap,
            budget,
        }
    }

    /// Advance the line by one child. One that would push the line past [`Self::budget`] starts a
    /// fresh line, and `complete_line` runs for the finished one; the first child on a line never
    /// wraps.
    ///
    /// Compared exactly but for [`FIT_TOLERANCE`], as Flexbox breaks a line
    /// ([9.3](https://www.w3.org/TR/css-flexbox-1/#algo-line-break)). Refused: both extents on the
    /// whole-pixel grid, which lets a line run 63/64 px past its container and only moves where a
    /// sub-pixel offer flips it.
    #[inline]
    fn push(&mut self, pack: ChildPack, complete_line: impl FnOnce(LinePack)) {
        let ChildPack { main, cross } = pack;
        let most = self.budget + FIT_TOLERANCE;
        match &mut self.line {
            Some(line) if line.main + self.gap + main <= most => {
                line.main += self.gap + main;
                line.main_peak = line.main_peak.max(line.main);
                line.cross = line.cross.max(cross);
            }
            line => {
                let fresh = LinePack {
                    main,
                    main_peak: main,
                    cross: cross.max(0.0),
                };
                if let Some(full) = line.replace(fresh) {
                    complete_line(full);
                }
            }
        }
    }
}

/// The line buffer of the wrapping stack: the children of the line being filled.
pub(crate) type WrapScratch = DepthScratch<NodeId>;

#[derive(Clone, Copy, Debug)]
pub(super) struct WrapStack {
    node: NodeId,
    axis: Axis,
}

impl WrapStack {
    pub(super) const fn new(node: NodeId, axis: Axis) -> Self {
        Self { node, axis }
    }

    /// What lines break against in a box of `main_avail` along the main axis: the longest child's
    /// extent where that is more, as the box grows to it, as far as the node's own size lets it. So
    /// measure, which has the offer, and arrange, which has the box that came of it, see one length.
    fn budget(self, pass: &LayoutPass<'_>, main_avail: f32) -> f32 {
        let Self { node, axis } = self;
        let tree = pass.tree();
        let layout = tree.records.layout()[node.idx()];
        if axis.main_sizing(layout.size).fixed_value().is_some() {
            return main_avail;
        }
        let most = axis.main(tree.bounds(node).max_size) - axis.spacing(layout.padding);
        let longest = tree
            .active_children(node)
            .map(|c| axis.main(pass.desired(c)))
            .fold(0.0, f32::max);
        main_avail.max(longest.min(most))
    }
}

impl LayoutDriver for WrapStack {
    /// Arranges from its slot and its own subtree alone.
    fn outside_input(self, _tree: &Tree, _layout: &PlaneLayout) -> Option<Size> {
        None
    }

    /// Pack children into lines; return (longest line, sum line-cross plus line-gaps). Arrange
    /// repeats the packing on the same `desired` values against [`Self::budget`] of its box, so both
    /// passes agree unless the parent hands the box more than it offered.
    fn measure(self, pass: &mut LayoutPass<'_>, inner_avail: Size) -> ContentMeasure {
        let Self { node, axis } = self;
        let tree = pass.tree();
        let panel = tree.panel(node);
        let line_gap = panel.gaps.line_gap();

        // Each non-collapsed child is measured once at the whole inner offer, as WPF's `WrapPanel`
        // offers its own constraint: a child takes at most a line of its own, so text wider than
        // the row wraps or cuts there.
        let mut max_line_main = 0.0f32;
        let mut total_cross = 0.0f32;
        let mut line_count = 0usize;

        let mut complete_line = |line: LinePack| {
            max_line_main = max_line_main.max(line.main_peak);
            total_cross += line.cross;
            line_count += 1;
        };
        let mut children_stable = Size::ZERO;
        for c in tree.active_children(node) {
            let d = pass.measure(c, inner_avail);
            children_stable = children_stable.max(d.stable_from);
        }
        let budget = self.budget(pass, axis.main(inner_avail));
        let mut packer = LinePacker::new(panel.gaps.gap(), budget);
        for c in tree.active_children(node) {
            packer.push(ChildPack::on(axis, pass.desired(c)), &mut complete_line);
        }
        if let Some(line) = packer.line {
            complete_line(line);
        }
        total_cross += line_gap.gaps_between(line_count);
        // One line stays one line under every budget past its length; a break was taken at this
        // budget and moves with it.
        let stable_main = if line_count <= 1 {
            offer::held_at(max_line_main, axis.main(inner_avail)).max(axis.main(children_stable))
        } else {
            offer::AT_OFFER_ONLY
        };

        // Arrange packs again against the extent it is handed, so a wrap stack placed smaller
        // than it measured would break elsewhere: it gives way to nothing on either axis.
        let size = axis.compose_size(max_line_main, total_cross);
        ContentMeasure {
            size,
            floor: size,
            stable_from: axis.compose_size(stable_main, axis.cross(children_stable)),
        }
    }

    fn arrange(self, pass: &mut LayoutPass<'_>, inner: Size) {
        let Self { node, axis } = self;
        let tree = pass.tree();
        let panel = tree.panel(node);
        let gap = panel.gaps.gap();
        let line_gap = panel.gaps.line_gap();
        let justify = panel.justify;
        let parent_child_align = panel.child_align;
        // Lines break against the budget so measure, arrange and the cache agree; justify hands
        // out the continuous leftover of the arranged rect.
        let main_avail = axis.main(inner);
        let mut packer = LinePacker::new(gap, self.budget(pass, main_avail));

        // Same packing as `measure`, with lookahead: a child cannot be placed until the row's
        // `line_main` (justify) and `line_cross` are known, so the row's node ids buffer in the
        // wrap scratch at this depth and flush on overflow or end of children.
        let line_start = pass.wrap_scratch_mut().mark();
        let mut cross_cursor = 0.0;
        let mut first_line = true;

        let place_line = |pass: &mut LayoutPass<'_>,
                          line: LinePack,
                          cross_cursor: &mut f32,
                          first_line: &mut bool| {
            let line_end = pass.wrap_scratch_mut().mark();
            if line_end == line_start {
                return;
            }
            if !*first_line {
                *cross_cursor += line_gap;
            }
            *first_line = false;

            let count = line_end - line_start;
            let leftover = (main_avail - line.main).max(0.0);
            let JustifyOffsets {
                start: start_offset,
                gap: justified_gap,
            } = JustifyOffsets::new(
                justify,
                JustifyRow {
                    leftover,
                    gap,
                    count,
                },
            );
            let mut main_cursor = start_offset;
            // Index loop: copy each `NodeId` out, as `pass.arrange` needs `&mut`.
            for i in line_start..line_end {
                let c = pass.wrap_scratch_mut().at(i);
                if i > line_start {
                    main_cursor += justified_gap;
                }
                let main_size = axis.main(pass.desired(c));
                // Cross axis within the line's extent, as Stack.
                let cross_p = pass.placed(c).cross(axis, parent_child_align, line.cross);
                let child_rect = axis.compose_rect(
                    AxisExtent::new(main_cursor, main_size),
                    AxisExtent::new(*cross_cursor + cross_p.offset, cross_p.size),
                );
                pass.arrange(c, child_rect);
                main_cursor += main_size;
            }
            *cross_cursor += line.cross;
            // Drop our line from the pool; recursive arranges may have extended and re-truncated
            // it past `line_end`.
            pass.wrap_scratch_mut().truncate(line_start);
        };

        // Collapsed children are zeroed at the cursor; active ones pack and flush on overflow.
        for child in tree.children(node) {
            let c = child.id;
            if child.visibility.is_collapsed() {
                // Zero size at the cursor: no visual or input contribution.
                pass.zero_subtree(c, axis.compose_point(0.0, cross_cursor));
                continue;
            }

            let pack = ChildPack::on(axis, pass.desired(c));
            // On wrap, `push` places the finished line; the triggering child then starts the next.
            packer.push(pack, |line| {
                place_line(pass, line, &mut cross_cursor, &mut first_line);
            });
            pass.wrap_scratch_mut().push(c);
        }
        if let Some(line) = packer.line {
            place_line(pass, line, &mut cross_cursor, &mut first_line);
        }
    }

    /// Intrinsic size on the query's axis. Main-axis answers are exact; cross-axis answers
    /// approximate a single line (the max-content shape), since the full packing is not run.
    fn intrinsic(self, pass: &mut IntrinsicPass<'_>, query: IntrinsicQuery) -> IntrinsicRange {
        if self.axis != query.axis() {
            // The wrapped cross depends on the resolved main width, not computed here.
            return pass.children_max_at_origin(self.node, query);
        }
        let tree = pass.tree();
        let gap = tree.panel(self.node).gaps.gap();
        let mut range = IntrinsicRange::ZERO;
        // Everything on one line, within-line gaps with it.
        let mut packer = LinePacker::new(gap, f32::INFINITY);
        for c in tree.active_children(self.node) {
            let child = pass.query(c, query);
            // The widest single child is the floor.
            range.min = range.min.max(child.min);
            packer.push(
                ChildPack {
                    main: child.max,
                    cross: 0.0,
                },
                |_| {},
            );
            range.max = range.max.max(child.max);
        }
        if query.includes(LenReq::MaxContent) {
            range.max = packer
                .line
                .map_or(range.max, |line| range.max.max(line.main_peak));
        }
        range
    }
}

#[cfg(test)]
mod tests;
