//! The one place Palantir asks a driver for a device.

use crate::common::executor;
use crate::gpu::device::device_requirements::DeviceRequirements;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::power_preference::PowerPreference;
use crate::gpu::error::GpuRequestError;

/// An adapter and the device opened on it, meeting [`DeviceRequirements`].
///
/// [`Self::headless`] is the short way to a device for screenshots,
/// thumbnails, server-side compositing and tests. An application that owns a
/// device should use [`DeviceRequirements::negotiate`] instead, so Palantir's
/// needs fold into its own request.
#[derive(Debug)]
pub struct RequestedGpu {
    /// The adapter that answered the request.
    pub adapter: wgpu::Adapter,
    /// The device it opened, and that device's queue.
    pub gpu: Gpu,
}

impl RequestedGpu {
    /// Open one with no surface attached. Blocks the calling thread until the driver answers.
    pub fn headless(power_preference: PowerPreference) -> Result<Self, GpuRequestError> {
        Self::headless_with(power_preference, wgpu::Features::empty())
    }

    /// [`Self::headless`], taking the `optional` features that are available, as the crate's
    /// benches ask for the timing ones.
    pub(crate) fn headless_with(
        power_preference: PowerPreference,
        optional: wgpu::Features,
    ) -> Result<Self, GpuRequestError> {
        let instance = GpuRequest::instance()?;
        GpuRequest {
            label: "palantir.headless.device",
            power_preference,
            optional,
            compatible_surface: None,
        }
        .open(&instance)
    }
}

/// What to ask a driver for, and the steps that ask it: backend check,
/// instance, adapter, requirements negotiation, device. Shared by both hosts
/// so they cannot drift; only the surface differs.
#[derive(Debug)]
pub(crate) struct GpuRequest<'a> {
    /// Names the device in a debugger and in wgpu's messages.
    pub(crate) label: &'static str,
    pub(crate) power_preference: PowerPreference,
    /// Taken when the adapter has them; see [`DeviceRequirements::negotiate`].
    pub(crate) optional: wgpu::Features,
    /// The surface the adapter must present to; `None` when headless.
    pub(crate) compatible_surface: Option<&'a wgpu::Surface<'static>>,
}

impl GpuRequest<'_> {
    /// The instance every host requests through, built from the environment
    /// so `WGPU_BACKEND` selects a backend. Without a display handle, GLES
    /// falls back to `EGL_MESA_platform_surfaceless`, which suits the
    /// offscreen and bench hosts.
    ///
    /// Separate from [`Self::open`] because a windowed host needs the instance
    /// to create its surface first.
    pub(crate) fn instance() -> Result<wgpu::Instance, GpuRequestError> {
        Self::check_backend()?;
        Ok(wgpu::Instance::new(
            wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
        ))
    }

    /// The instance a windowed host requests through, carrying the display its
    /// windows live on.
    ///
    /// GLES picks its EGL display from the handle; without it the adapter
    /// comes from a surfaceless display and is rejected as incompatible with
    /// the window's surface. Other backends ignore it.
    #[cfg(feature = "winit")]
    #[expect(
        clippy::absolute_paths,
        reason = "gated on `winit`, so it names the path inline instead of a cfg'd import"
    )]
    pub(crate) fn windowed_instance<D>(display: D) -> Result<wgpu::Instance, GpuRequestError>
    where
        D: wgpu::rwh::HasDisplayHandle + std::fmt::Debug + Send + Sync + 'static,
    {
        Self::check_backend()?;
        Ok(wgpu::Instance::new(
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(display)),
        ))
    }

    const fn check_backend() -> Result<(), GpuRequestError> {
        if wgpu::Instance::enabled_backend_features().is_empty() {
            return Err(GpuRequestError::NoBackend);
        }
        Ok(())
    }

    /// The adapters [`Self::open`] tries, best first, each with what it negotiates: those that
    /// present to the surface and meet [`DeviceRequirements`], in `power_preference`'s order
    /// ([`PowerPreference::rank`]). With none that meets them, the best one's refusal says why;
    /// with no adapter at all, wgpu's own answer does.
    fn candidates(
        &self,
        instance: &wgpu::Instance,
    ) -> Result<Vec<(wgpu::Adapter, DeviceRequirements)>, GpuRequestError> {
        let mut adapters = executor::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        if let Some(surface) = self.compatible_surface {
            adapters.retain(|adapter| adapter.is_surface_supported(surface));
        }
        // Stable, so adapters of one type keep the backends' order, as wgpu's own sort does.
        adapters.sort_by_key(|adapter| self.power_preference.rank(adapter.get_info().device_type));
        if adapters.is_empty() {
            // wgpu's error names what it searched; an adapter it finds after all is a candidate.
            adapters.push(executor::block_on(instance.request_adapter(
                &wgpu::RequestAdapterOptions {
                    power_preference: self.power_preference.into(),
                    compatible_surface: self.compatible_surface,
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                },
            ))?);
        }
        let mut refusal = None;
        let candidates: Vec<_> = adapters
            .into_iter()
            .filter_map(
                |adapter| match DeviceRequirements::negotiate(&adapter, self.optional) {
                    Ok(requirements) => Some((adapter, requirements)),
                    Err(why) => {
                        refusal.get_or_insert(why);
                        None
                    }
                },
            )
            .collect();
        match refusal {
            Some(why) if candidates.is_empty() => Err(why.into()),
            _ => {
                debug_assert!(
                    !candidates.is_empty(),
                    "an adapter is a candidate or refused"
                );
                Ok(candidates)
            }
        }
    }

    /// Open a device on the first adapter of [`Self::candidates`] that opens one; with none, the
    /// first adapter's failure. Refused: wgpu's `request_adapter` and its one adapter, as a
    /// driver can report what its device then refuses: NVIDIA's OpenGL 3.3 adapter claims compute
    /// shaders, ranks over a Vulkan CPU one as an `Other` device, and fails every device it opens.
    pub(crate) fn open(&self, instance: &wgpu::Instance) -> Result<RequestedGpu, GpuRequestError> {
        let mut failure = None;
        for (adapter, requirements) in self.candidates(instance)? {
            match self.open_with(adapter, requirements) {
                Ok(gpu) => return Ok(gpu),
                Err(why) => {
                    failure.get_or_insert(why);
                }
            }
        }
        Err(failure.expect("the candidates hold an adapter or answer why not"))
    }

    /// Open a device on `adapter` with `requirements`, which [`DeviceRequirements::negotiate`]
    /// answered for it.
    pub(crate) fn open_with(
        &self,
        adapter: wgpu::Adapter,
        requirements: DeviceRequirements,
    ) -> Result<RequestedGpu, GpuRequestError> {
        let (device, queue) =
            executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some(self.label),
                required_features: requirements.features,
                required_limits: requirements.limits,
                experimental_features: wgpu::ExperimentalFeatures::default(),
                // Long-lived atlases, buffers and a staging belt reused every
                // frame: the shape `Performance` is for.
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
                default_queue: wgpu::QueueDescriptor {
                    label: Some(self.label),
                },
            }))?;

        // Which GPU won the `power_preference` sort decides a session's frame
        // times (a hybrid laptop's wrong pick means cross-adapter copies), and
        // nothing else reports it.
        let info = adapter.get_info();
        log::info!(
            "selected gpu adapter {} ({:?}, {:?}, driver {} {}) for {:?}",
            info.name,
            info.backend,
            info.device_type,
            info.driver,
            info.driver_info,
            self.power_preference,
        );
        Ok(RequestedGpu {
            adapter,
            gpu: Gpu::new(device, queue),
        })
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::device::requested_gpu::GpuRequest;
    use crate::gpu::error::GpuRequestError;

    impl GpuRequest<'_> {
        /// The adapter [`Self::open`] tries first, picked without opening a device.
        pub(crate) fn adapter(
            &self,
            instance: &wgpu::Instance,
        ) -> Result<wgpu::Adapter, GpuRequestError> {
            let (adapter, _) = self
                .candidates(instance)?
                .into_iter()
                .next()
                .expect("the candidates hold an adapter or answer why not");
            Ok(adapter)
        }
    }
}
