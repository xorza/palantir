//! [`Layout`]: how a panel sizes itself and puts its children.

use crate::panels::measured_children::MeasuredChildren;
use crate::panels::placed_children::PlacedChildren;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use bytemuck::Pod;

/// How a [`Widget::placed`](crate::widget::Widget::placed) sizes itself and puts its children: a
/// type of plain bytes that holds all it reads, given to
/// [`Widget::place_by`](crate::widget::Widget::place_by).
///
/// [`Self::measure`] answers the size the children take, and [`Self::place`] puts them once the
/// widget has its size, which its parent may have made another. A widget keeps the answers of both
/// for as long as the layout, the children and what it read of its room hold. Two layouts are the
/// same when their type and their bytes are.
pub trait Layout: Pod {
    /// What the methods work in, as a list of columns, kept so that a frame allocates nothing; `()`
    /// for nothing. It comes as an earlier run left it, one of another widget too, so a run clears
    /// what it uses, and nothing in it goes from [`Self::measure`] to [`Self::place`].
    type Work: Default + 'static;

    /// The size the children take, less the widget's padding: nothing, unless written. A child it
    /// measures none is measured in all the room there is, and adds nothing.
    ///
    /// It also runs for each [`Self::content_size`] that is not written.
    ///
    /// # Panics
    ///
    /// The frame panics on a size that is not finite, as one read off an unbounded
    /// [`MeasuredChildren::offer`] is, and on a floor above the size.
    #[expect(unused_variables, reason = "named for who implements it")]
    fn measure(&self, work: &mut Self::Work, children: &mut MeasuredChildren<'_>) -> Measured {
        Measured::ZERO
    }

    /// The least the widget takes along `axis`, or what it would like, as `req` asks, less its
    /// padding: what a parent that shares its room asks for ahead of the measure, as a `Hug` column
    /// of a grid does. `None`, unless written, for what [`Self::measure`] finds.
    ///
    /// That run is offered no room along `axis` for the least, of which it answers the
    /// [`Measured::floor`], and no bound for the other. Each child in it measures to its own
    /// content size, on both axes the one `req` asks for, whatever room it is given. Write an
    /// answer where it follows from [`MeasuredChildren::min_content`] and
    /// [`MeasuredChildren::max_content`] alone, which costs less, and give what the run would.
    ///
    /// # Panics
    ///
    /// The frame panics on a size that is not finite.
    #[expect(unused_variables, reason = "named for who implements it")]
    fn content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        None
    }

    /// Puts each child in its rect, by [`PlacedChildren::place`].
    fn place(&self, work: &mut Self::Work, children: &mut PlacedChildren<'_>);
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::panels::layout::Layout;
    use crate::panels::placed_children::PlacedChildren;
    use bytemuck::{Pod, Zeroable};

    /// Gives no child a rect.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Pod, Zeroable)]
    pub(crate) struct Nowhere;

    impl Layout for Nowhere {
        type Work = ();

        fn place(&self, (): &mut (), _: &mut PlacedChildren<'_>) {}
    }
}
