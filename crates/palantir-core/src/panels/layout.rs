//! [`Layout`]: how a panel sizes itself and puts its children.

use crate::panels::kept_data::KeptData;
use crate::panels::layout_list::LayoutList;
use crate::panels::layout_with::LayoutWith;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::place_ctx::PlaceCtx;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use bytemuck::NoUninit;

/// How a widget sizes itself from its children and puts them: a plain value that holds all it reads
/// but a [`Self::List`], given to [`Widget::record`](crate::widget::Widget::record). It holds
/// numbers, a `bool`, a [`Sizing`](crate::Sizing) and the like, and derives [`NoUninit`] under
/// `#[repr(C)]`. That refuses padding, so a field fills each gap, as `_pad: [u8; 3]` after a `bool` at the end.
///
/// [`Self::measure`] answers the size the children take, and [`Self::place`] puts them once the
/// widget has its size, which its parent may have made another. A widget keeps the answers of both
/// for as long as the layout, the children and what it read of its room hold. Two layouts are the
/// same when their type, their bytes and those of their lists are.
pub trait Layout: NoUninit {
    /// The list the layout reads beside its settings, as the tracks of a table: a slice, given to
    /// [`Self::with_list`], or `()` for none.
    type List: LayoutList + ?Sized;

    /// What [`Self::measure`] leaves for [`Self::place`]: a `Vec`, as of the least and the most of
    /// each column, or `()` for nothing.
    type Kept: KeptData;

    /// What the methods work in, as a list of columns, kept so that a frame allocates nothing; `()`
    /// for nothing. It comes as an earlier run left it, one of another widget too, so a run clears
    /// what it uses, and nothing in it goes from [`Self::measure`] to [`Self::place`], as
    /// [`Self::Kept`] does.
    type Work: Default + 'static;

    /// The size the children take, less the widget's padding: nothing, unless written. A child it
    /// does not measure is measured in all the room there is, and adds nothing.
    ///
    /// It also runs for each [`Self::content_size`] that is not written.
    ///
    /// # Panics
    ///
    /// The frame panics on a size that is not finite, as one read off an unbounded
    /// [`MeasuredChildren::offer`] is, and on a floor above the size.
    ///
    /// [`MeasuredChildren::offer`]: crate::widget::MeasuredChildren::offer
    #[expect(unused_variables, reason = "named for who implements it")]
    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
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
    ///
    /// [`MeasuredChildren::min_content`]: crate::widget::MeasuredChildren::min_content
    /// [`MeasuredChildren::max_content`]: crate::widget::MeasuredChildren::max_content
    #[expect(unused_variables, reason = "named for who implements it")]
    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        None
    }

    /// Puts each child in its rect, by [`PlacedChildren::place`]. One it puts nowhere is gone, with
    /// all in it.
    ///
    /// [`PlacedChildren::place`]: crate::widget::PlacedChildren::place
    fn place(&self, ctx: PlaceCtx<'_, '_, Self>);

    /// This layout over the entries of `list`, for a widget to record by. One that reads a list
    /// records with it alone:
    ///
    /// ```compile_fail,E0271
    /// # use palantir_core::widget::{Layout, Recorder, Widget};
    /// fn show<L: Layout<List = [f32]>>(ui: &mut Recorder, columns: L) {
    ///     Widget::new().record(ui, None, columns, |_| {});
    /// }
    /// ```
    fn with_list<T, I>(self, list: I) -> LayoutWith<Self, I>
    where
        Self: Layout<List = [T]>,
        T: NoUninit,
        I: IntoIterator<Item = T>,
    {
        LayoutWith::new(self, list)
    }

    /// This layout with the content of `viewport` at hand, as [`PlacedChildren::content`]: a widget
    /// that [pans](crate::Configure::pans), recorded earlier in the parent of the one this lays
    /// out, or in a widget there, as a scroll records its body ahead of its bars.
    ///
    /// The record panics on any other `viewport`.
    ///
    /// [`PlacedChildren::content`]: crate::widget::PlacedChildren::content
    fn beside(self, viewport: WidgetId) -> LayoutWith<Self, [(); 0]>
    where
        Self: Layout<List = ()>,
    {
        LayoutWith::new(self, []).beside(viewport)
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::panels::layout::Layout;
    use crate::panels::place_ctx::PlaceCtx;
    use bytemuck::NoUninit;

    /// Gives no child a rect.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, NoUninit)]
    pub(crate) struct Nowhere;

    impl Layout for Nowhere {
        type List = ();
        type Kept = ();
        type Work = ();

        fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
    }
}
