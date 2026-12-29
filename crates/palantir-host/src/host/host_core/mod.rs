//! [`HostCore`]: the composition root of a host that paints: the [`HostCpu`] and the
//! [`HostDevice`], built together to share registries and one texture-dimension cap. It does not
//! own the [`WindowFrames`](crate::host::window_frames::WindowFrames)s; each host pairs its own.

use std::rc::Rc;

use crate::host::host_cpu::HostCpu;
use crate::host::host_device::{BackendSpec, HostDevice};
use crate::host::host_options::HostOptions;
use crate::host::system_preferences::SystemPreferences;
use palantir_core::TextShaper;
use palantir_core::parts::{EffectRegistry, ImageRegistry, UiResources};
use palantir_render::Gpu;
use palantir_render::parts::{AheadBuilds, WgpuImageStore};

/// A host's two halves, each its own type, so a host that always paints holds a device by
/// construction and a harness that paints nothing holds the [`HostCpu`] alone.
#[derive(Debug)]
pub(super) struct HostCore {
    pub(super) cpu: HostCpu,
    pub(super) device: HostDevice,
}

impl HostCore {
    /// The CPU half over `shaper`, then the device half on `gpu`, as
    /// [`HostDevice::reopen`] builds it again. A host that lends a worker after each frame
    /// ([`WgpuBackend::build_ahead`](palantir_render::parts::WgpuBackend::build_ahead)) passes
    /// [`AheadBuilds::OnWorker`].
    pub(super) fn new(
        gpu: Gpu,
        options: &HostOptions,
        shaper: TextShaper,
        preferences: SystemPreferences,
        ahead: AheadBuilds,
    ) -> Self {
        let image_store = Rc::new(WgpuImageStore::default());
        let mut cpu = HostCpu::over(
            UiResources::new(
                shaper,
                options.clipboard(),
                ImageRegistry::new(Rc::clone(&image_store)),
                EffectRegistry::default(),
            ),
            options,
            preferences,
        );
        let spec = BackendSpec {
            image_store,
            timing: options.timing,
            ahead,
        };
        let device = HostDevice::new(spec, gpu, &mut cpu);
        Self { cpu, device }
    }
}

#[cfg(test)]
mod tests;
