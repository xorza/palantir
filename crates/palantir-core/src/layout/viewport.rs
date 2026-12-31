//! The rule of a node that pans its inside, whatever lays that out: the inside measures unbounded
//! on the panned axes, its extent is kept for the bars, and the node gives way to any size.
//! [`ScrollAxes::passes_on`] states the same for the content sizes.

use crate::layout::node_measure::ContentMeasure;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::scroll_axes::ScrollAxes;

/// The room the inside measures in, of the `inner` the node offers: unbounded on a panned axis, as
/// what it scrolls over isn't limited by what it shows.
#[inline]
pub(super) const fn room(pans: ScrollAxes, inner: Size) -> Size {
    Size::INF.select(pans.pan_mask(), inner)
}

/// The extent to scroll over, of an inside that measured `size`. A child pulled out past its own
/// size leaves one under zero, and there is nothing to scroll over.
#[inline]
pub(super) const fn content(size: Size) -> Size {
    size.max(Size::ZERO)
}

/// What the node takes of an inside that measured `inside`. A panned axis gives way whatever it
/// shows, so it floors at zero, as its least content size is.
#[inline]
pub(super) const fn shown(pans: ScrollAxes, inside: ContentMeasure) -> ContentMeasure {
    ContentMeasure {
        size: content(inside.size).select(pans.contributes_mask(), Size::ZERO),
        floor: Size::ZERO.select(pans.pan_mask(), inside.floor.max(Size::ZERO)),
        stable_from: Size::ZERO.select(pans.pan_mask(), inside.stable_from),
    }
}

/// The box the inside is placed in, of a node that shows `shown` of its `content`: the content
/// where that is more, as it was measured with that room. WPF's `ScrollViewer` arranges its child
/// so, in the larger of the two.
#[inline]
pub(super) const fn inside(pans: ScrollAxes, shown: Size, content: Size) -> Size {
    shown.max(content).select(pans.pan_mask(), shown)
}

#[cfg(test)]
mod tests {
    use crate::layout::node_measure::ContentMeasure;
    use crate::layout::viewport;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::layout::scroll_axes::ScrollAxes;
    use crate::primitives::layout::sizing::SizeSpec;
    use glam::BVec2;

    /// A node that pans down alone, over an inside 80 wide and 300 high that can't go under 30 by
    /// 40: along Y it measures unbounded, takes nothing for itself and gives way; along X it is as
    /// the inside is. One that hugs what it pans takes the 300 too.
    #[test]
    fn a_panned_axis_gives_way_and_the_other_keeps_its_measure() {
        let pans = ScrollAxes::new(BVec2::new(false, true));
        let room = viewport::room(pans, Size::new(100.0, 50.0));
        assert_eq!(room, Size::new(100.0, f32::INFINITY));

        let inside = ContentMeasure {
            size: Size::new(80.0, 300.0),
            floor: Size::new(30.0, 40.0),
            stable_from: Size::new(80.0, 7.0),
        };
        let shown = viewport::shown(pans, inside);
        assert_eq!(shown.size, Size::new(80.0, 0.0));
        assert_eq!(shown.floor, Size::new(30.0, 0.0));
        assert_eq!(shown.stable_from, Size::new(80.0, 0.0));

        let hugging = viewport::shown(pans.fit_content(SizeSpec::default()), inside);
        assert_eq!(hugging.size, Size::new(80.0, 300.0));
        assert_eq!(hugging.floor, Size::new(30.0, 0.0));
    }

    /// The inside is placed in the larger of the content and what shows of it, along the panned axis
    /// alone.
    #[test]
    fn an_inside_is_placed_in_no_less_than_its_content() {
        let pans = ScrollAxes::new(BVec2::new(false, true));
        let shown = Size::new(100.0, 50.0);
        let at = |content| viewport::inside(pans, shown, content);
        assert_eq!(at(Size::new(80.0, 300.0)), Size::new(100.0, 300.0));
        assert_eq!(at(Size::new(120.0, 20.0)), Size::new(100.0, 50.0));
    }

    /// A child pulled out past its own size leaves nothing to scroll over.
    #[test]
    fn an_extent_under_zero_is_none() {
        assert_eq!(
            viewport::content(Size::new(-5.0, 20.0)),
            Size::new(0.0, 20.0)
        );
    }
}
