//! [`InnerResponse`]: a widget's response beside what its body returned.

use std::convert::Infallible;

use crate::primitives::input::interaction::response::Response;

/// [`Response`] plus the value returned by the body closure of widgets that
/// take one (`Panel`/`Grid`/`Scroll`).
#[derive(Debug)]
pub struct InnerResponse<R, E = Infallible> {
    /// The container's own [`Response`].
    pub response: Response<E>,
    /// What the body returned.
    pub inner: R,
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::input::interaction::response::Response;
    use crate::scene::layer::Layer;
    use crate::scene::tree::node_id::NodeId;
    use crate::ui::internals::Ui;

    impl<E> Response<E> {
        pub fn node(&self, ui: &Ui) -> NodeId {
            ui.forest().node_for_widget_id(Layer::Main, self.id)
        }
    }
}
