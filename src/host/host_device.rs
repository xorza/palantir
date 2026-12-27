//! [`HostDevice`]: the half of a host's composition root that lives on its device.
//!
//! It is built by [`BackendSpec::open`], which startup
//! ([`HostCore::new`](crate::host::host_core::HostCore::new)) and a recovery from a lost device
//! ([`HostDevice::attach`]) both run, so no code tells the two apart.

use crate::gpu::device::device_requirements::DeviceRequirements;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::gpu_wait::GpuWait;
use crate::gpu::frame::gpu_timings::FrameTiming;
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::gpu::resource::wgpu_image_store::WgpuImageStore;
use crate::gpu::surface::present_damage::PresentDamage;
use crate::gpu::surface::render_target::RenderTarget;
use crate::gpu::wgpu_backend::WgpuBackend;
use crate::gpu::wgpu_backend::backend_resources::BackendResources;
use crate::host::host_cpu::HostCpu;
use crate::image_registry::texture_limit::TextureLimit;
use crate::ui::app::App;
use crate::ui::window_frames::WindowFrames;
use crate::ui::window_frames::frame_spec::FrameSpec;
use crate::ui::window_frames::presenter::build_ctx::BuildCtx;
use crate::ui::window_frames::presenter::built_frame::{BuiltFrame, CpuFrame};
use std::rc::Rc;

/// The one [`WgpuBackend`] every window of a host renders through, and what each device's backend
/// is built from.
#[derive(Debug)]
pub(super) struct HostDevice {
    backend: WgpuBackend,
    spec: BackendSpec,
}

/// What the backend is built from on each device the host attaches.
#[derive(Debug)]
pub(super) struct BackendSpec {
    /// Built with no device, so the registry every recorder clones holds it from the start.
    pub(super) image_store: Rc<WgpuImageStore>,
    pub(super) timing: FrameTiming,
}

impl HostDevice {
    /// The backend `spec` builds on `gpu` over `cpu`, as [`Self::attach`] builds it again.
    pub(super) fn new(spec: BackendSpec, gpu: Gpu, cpu: &mut HostCpu) -> Self {
        Self {
            backend: spec.open(gpu, cpu),
            spec,
        }
    }

    /// Draw with `gpu` from now on, in place of a device that was lost: every device-bound object
    /// is built again on it over `cpu`, as at startup, and each of `windows`, every window of the
    /// host, gets its stream on it.
    pub(super) fn attach<'a, A: 'a>(
        &mut self,
        gpu: Gpu,
        cpu: &mut HostCpu,
        windows: impl IntoIterator<Item = &'a mut WindowFrames<A>>,
    ) {
        self.backend = self.spec.open(gpu, cpu);
        for frames in windows {
            self.attach_window(frames);
        }
    }

    /// Give `frames` its render stream on the device attached now.
    pub(super) fn attach_window<A>(&self, frames: &mut WindowFrames<A>) {
        frames.attach(self.backend.open_stream(frames.render_owner()));
    }

    /// Block until the device finished every frame submitted so far and the copies of
    /// `frames`' screenshots are back, also when other threads poll the device.
    pub(super) fn wait_for_gpu<A>(&self, frames: &WindowFrames<A>) -> GpuWait {
        self.gpu().wait_until(&|| frames.screenshots_landed())
    }

    /// Give back what the backend's atlases can, as the system warns of low memory, between two
    /// frames.
    #[cfg_attr(
        not(feature = "winit"),
        expect(
            dead_code,
            reason = "not `cfg`: the winit host is only the current caller, and an embedding host needs this entry point too"
        )
    )]
    pub(super) fn purge_atlases(&mut self) {
        self.backend.purge_atlases();
    }

    /// The device and queue every window of the host presents through.
    pub(super) const fn gpu(&self) -> &Gpu {
        self.backend.gpu()
    }

    /// The CPU half of a frame that paints, the one sequence every painting host runs: build the
    /// pipelines of its target's format, hand over a screenshot the device finished, drop what
    /// evicted backdrops held, then record `app` and build the draw list through `cpu`'s frontend,
    /// on the display frame its submit will belong to.
    pub(super) fn frame<'c, T: App>(
        &mut self,
        cpu: &'c mut HostCpu,
        frames: &mut WindowFrames<T::Action>,
        spec: FrameSpec,
        app: &mut T,
    ) -> CpuFrame<'c> {
        self.backend
            .prepare_format(spec.target.format, cpu.resources.effects());
        frames.deliver_screenshot(self.backend.gpu());
        frames.forget_evicted_backdrops(&mut self.backend);
        let recorded = frames.record(spec, app);
        let frame = self.backend.next_frame(frames.render_owner());
        frames.build_paint(
            BuildCtx {
                frontend: &mut cpu.frontend,
                placing: self.backend.cutout_placing(),
                frame,
            },
            recorded,
        )
    }

    /// `built` where it has a target to reach: a frame that draws something, on a device that
    /// lives. A lost device paints nothing, and its recovery wakes the window again.
    pub(super) fn to_submit<'f>(&self, built: Option<BuiltFrame<'f>>) -> Option<BuiltFrame<'f>> {
        built.filter(|_| !self.gpu().is_lost())
    }

    /// The GPU half: draw `built` into `target`, and answer what it changed there.
    pub(super) fn submit<A>(
        &mut self,
        frames: &mut WindowFrames<A>,
        target: RenderTarget<'_>,
        built: BuiltFrame<'_>,
    ) -> PresentDamage {
        frames.submit(&mut self.backend, target, built)
    }

    /// Close a window: the backend drops what it keeps for its render owner, `GpuView` targets
    /// that owner-scoped eviction would otherwise hold until shutdown and the pins on the cutout
    /// tables its plan holds, its render stream drops with it, and its [`WindowFrames`]'s `Drop`
    /// retires its directory entry.
    #[cfg_attr(
        all(not(feature = "winit"), not(test)),
        expect(
            dead_code,
            reason = "only the windowed host closes a window while it runs, and the tests"
        )
    )]
    pub(super) fn close<A>(&mut self, mut frames: WindowFrames<A>) {
        frames.retire(&mut self.backend);
        drop(frames);
    }
}

impl BackendSpec {
    /// The backend on `gpu`, at startup and after a loss alike: the group-0 texture binding is
    /// made with the device, the image store holds textures on it, the CPU core takes its limit,
    /// and the backend is built over it. Refused: the binding made by the image store, which
    /// pipelines took from it only because the store attached first.
    ///
    /// # Panics
    ///
    /// If `gpu` cannot run Palantir's pipelines, see [`DeviceRequirements`]: a caller's mistake
    /// every painting host meets here, at startup and at a recovery alike.
    fn open(&self, gpu: Gpu, cpu: &mut HostCpu) -> WgpuBackend {
        if let Err(unmet) = DeviceRequirements::met_by(&gpu.device) {
            panic!("a host's device cannot run Palantir: {unmet}");
        }
        let texture_binding = TextureBinding::new(&gpu);
        self.image_store.attach(&gpu, texture_binding.clone());
        cpu.attach_device(TextureLimit::from_device(gpu.max_texture_dimension()));
        WgpuBackend::new(
            gpu,
            BackendResources {
                text: cpu.resources.text(),
                image_store: &self.image_store,
                icons: cpu.resources.icons(),
                texture_binding,
            },
            self.timing,
        )
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::wgpu_backend::WgpuBackend;
    use crate::host::host_device::HostDevice;
    use crate::renderer::row_table::RowTable;

    impl HostDevice {
        /// The backend every window of the host draws through, for a test or a bench that reads it.
        pub(crate) const fn backend(&self) -> &WgpuBackend {
            &self.backend
        }

        pub(crate) const fn backend_mut(&mut self) -> &mut WgpuBackend {
            &mut self.backend
        }

        /// The device pool's gradient row table, for a build outside a painted frame, which the
        /// next submit flushes.
        pub(crate) const fn rows_mut(&mut self) -> &mut RowTable {
            self.backend.rows_mut()
        }
    }
}
