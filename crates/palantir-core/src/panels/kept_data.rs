//! [`KeptData`]: what a layout may keep from its measure for its place.

use bytemuck::Pod;

/// What a [`Layout`](crate::widget::Layout) keeps from its measure for its place: `()` for nothing,
/// or a `Vec`. An entry of the `Vec` is made of 32-bit words, as `f32`, [`Size`](crate::Size) and a
/// struct of them are, which is checked as the program compiles. Sealed: core copies the words on a
/// crate-private supertrait.
pub trait KeptData: sealed::KeptWords {}

impl KeptData for () {}
impl<T: Pod> KeptData for Vec<T> {}

pub(crate) mod sealed {
    use bytemuck::Pod;

    #[expect(
        unnameable_types,
        reason = "sealed: code outside the crate may use it, never name or implement it"
    )]
    pub trait KeptWords: Default + 'static {
        fn words(&self) -> &[u32];
        /// Holds `words` alone, those of data of this type.
        fn set_words(&mut self, words: &[u32]);
    }

    impl KeptWords for () {
        fn words(&self) -> &[u32] {
            &[]
        }

        fn set_words(&mut self, _: &[u32]) {}
    }

    /// ```compile_fail,E0080
    /// use palantir_core::widget::{Layout, PlaceCtx, Recorder, Widget};
    ///
    /// #[derive(Clone, Copy, bytemuck::NoUninit)]
    /// #[repr(C)]
    /// struct KeepsBytes;
    ///
    /// impl Layout for KeepsBytes {
    ///     type List = ();
    ///     type Kept = Vec<[u8; 4]>;
    ///     type Work = ();
    ///
    ///     fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
    /// }
    ///
    /// fn record(ui: &mut Recorder) {
    ///     Widget::new().record(ui, None, KeepsBytes, |_| {});
    /// }
    ///
    /// std::hint::black_box(record as fn(&mut Recorder));
    /// ```
    impl<T: Pod> KeptWords for Vec<T> {
        fn words(&self) -> &[u32] {
            const {
                assert!(
                    align_of::<T>() == align_of::<u32>(),
                    "an entry a layout keeps is made of 32-bit words",
                );
                assert!(size_of::<T>() > 0, "an entry a layout keeps holds data");
            }
            bytemuck::cast_slice(self)
        }

        fn set_words(&mut self, words: &[u32]) {
            self.clear();
            self.extend_from_slice(bytemuck::cast_slice(words));
        }
    }
}
