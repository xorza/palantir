//! [`AddedShape`]: a shape [`Recorder::add_shape`] just recorded, which an animation can still reach.

use crate::shape::paint_animation::PaintAnimation;
use crate::ui::recorder::Recorder;

/// A shape [`Recorder::add_shape`] just recorded. [`Self::animate`] animates it at paint time;
/// dropped, it leaves the shape still.
#[derive(Debug)]
pub struct AddedShape<'u> {
    ui: &'u mut Recorder,
    /// Whether the node holds it: one that paints nothing is not recorded.
    is_recorded: bool,
    /// Whether the paint reads an animation's time, as an effect's does.
    reads_time: bool,
}

impl<'u> AddedShape<'u> {
    pub(crate) const fn new(ui: &'u mut Recorder, is_recorded: bool, reads_time: bool) -> Self {
        Self {
            ui,
            is_recorded,
            reads_time,
        }
    }

    /// Animate the shape at paint time; the recorded shape is identical every frame, so the widget
    /// never records it again. A shape that paints nothing has nothing to move. With motion reduced ([`Window::reductions`](crate::Window::reductions)), a decorative animation
    /// lands at once ([`MotionRole::Decorative`](crate::MotionRole::Decorative)).
    ///
    /// # Panics
    ///
    /// When `animation` drives no channel and the paint reads no time, so nothing would move,
    /// whether or not the shape paints.
    #[track_caller]
    pub fn animate(self, animation: PaintAnimation) {
        let Self {
            ui,
            is_recorded,
            reads_time,
        } = self;
        assert!(
            reads_time || animation.drives_channel(),
            "a paint animation that drives no channel moves only an effect's time, and this \
             shape's paint reads none"
        );
        if !is_recorded {
            return;
        }
        let animation = if ui.reductions().motion.is_reduced() {
            animation.reduced()
        } else {
            Some(animation)
        };
        if let Some(animation) = animation {
            ui.parts.forest.animate_last(animation);
        }
    }
}

#[cfg(feature = "suite-internals")]
pub mod suite_internals {
    use crate::ui::added_shape::AddedShape;

    impl AddedShape<'_> {
        /// Whether the node holds the shape, as one that paints nothing is dropped.
        pub const fn is_recorded(&self) -> bool {
            self.is_recorded
        }
    }
}
