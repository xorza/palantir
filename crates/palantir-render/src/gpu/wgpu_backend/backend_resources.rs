//! The app-global handles a backend is built over.

use crate::gpu::resource::texture_binding::TextureBinding;
use crate::gpu::resource::wgpu_image_store::WgpuImageStore;
use palantir_core::TextShaper;
use palantir_core::parts::IconRegistry;
use std::rc::Rc;

/// The subset of the host's resources the backend connects to, as a view: the backend sits below
/// the recorder and must not name its bundle. The image store is here because the host builds it
/// first, for the registry its recorders write through.
///
/// The backend clones the shaper and the icon registry, each a handle on one `Rc` that exists for
/// a reason of its own: an app holds the shaper across frames, and an icon set that drops files its
/// release in the registry with no host at hand. The effect registry has no such holder, so the
/// host owns it and lends it to each submit
/// ([`Submission::effects`](crate::gpu::frame::submission::Submission::effects)).
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct BackendResources<'a> {
    pub text: &'a TextShaper,
    pub image_store: &'a Rc<WgpuImageStore>,
    pub icons: &'a IconRegistry,
    /// The group-0 layout and sampler every pipeline builds over, made with the device and
    /// shared with the image store.
    pub texture_binding: TextureBinding,
}
