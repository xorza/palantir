//! [`LayoutList`]: what a layout reads beside its settings.

use bytemuck::NoUninit;

/// The list a [`Layout`](crate::widget::Layout) reads beside its settings: a slice of plain
/// entries, as the layout is one, or `()` for none. Sealed: core stores the entries by a
/// crate-private supertrait.
pub trait LayoutList: sealed::StoredList {}

impl LayoutList for () {}
impl<T: NoUninit> LayoutList for [T] {}

pub(crate) mod sealed {
    use bytemuck::NoUninit;

    #[expect(
        unnameable_types,
        reason = "sealed: code outside the crate may use it, never name or implement it"
    )]
    pub trait StoredList: 'static {
        type Entry: NoUninit;

        /// The list with these entries.
        fn of(entries: &[Self::Entry]) -> &Self;
    }

    impl StoredList for () {
        type Entry = ();

        fn of(_: &[()]) -> &Self {
            &()
        }
    }

    impl<T: NoUninit> StoredList for [T] {
        type Entry = T;

        fn of(entries: &[T]) -> &Self {
            entries
        }
    }
}
