//! [`ShownFrame`]: a window's last frame, as its host reads it.

use std::ops::Deref;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::ui::inspected_widget::InspectedWidget;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;

/// The frame a window shows, as a [`Harness`](crate::Harness), an agent's
/// [`read`](crate::AgentWindow::read) or a [`Locate`](crate::Locate) reads it between two: the
/// [`Window`] it derefs to, and what only a whole frame answers, the widgets it holds.
#[derive(Clone, Copy, Debug)]
pub struct ShownFrame<'a>(&'a Recorder);

impl<'a> ShownFrame<'a> {
    pub(crate) const fn new(recorder: &'a Recorder) -> Self {
        Self(recorder)
    }

    /// The window, for a borrow that outlives this.
    pub fn window(self) -> &'a Window {
        self.0
    }

    /// The frame's interactive widgets, in paint order, into `out`.
    pub fn inspect(self, out: &mut Vec<InspectedWidget>) {
        let recorder = self.0;
        InspectedWidget::collect(
            &recorder.forest,
            &recorder.window.input.arranged.cascade,
            out,
        );
    }

    /// How the widget `id` stands, as the record of the frame to come reads it.
    pub fn response_for(self, id: WidgetId) -> Response {
        self.0.response_for(id)
    }
}

impl Deref for ShownFrame<'_> {
    type Target = Window;

    fn deref(&self) -> &Window {
        self.0
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::ui::shown_frame::ShownFrame;

    impl ShownFrame<'_> {
        /// How many explicit-id collisions the frame outlined in magenta, for a scene's own test.
        pub const fn explicit_id_collision_count(self) -> usize {
            self.0.forest.collisions.len()
        }
    }
}
