//! The one place Palantir asks a driver for a device.

use crate::common::executor;
use crate::gpu::device::device_requirements::DeviceRequirements;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::gpu_instance::GpuInstance;
use crate::gpu::device::power_preference::PowerPreference;
use crate::gpu::error::GpuRequestError;

/// An adapter and the device opened on it, meeting [`DeviceRequirements`].
///
/// [`Self::headless`] is the short way to a device for screenshots, thumbnails, server-side
/// compositing and tests. An application that owns a device uses
/// [`DeviceRequirements::negotiate`] instead, so Palantir's needs fold into its own request.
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
        let request = GpuRequest {
            label: "palantir.headless.device",
            power_preference,
            optional,
            compatible_surface: None,
        };
        GpuInstance::headless(|instance| request.open(&instance))
    }
}

/// What to ask a driver for, and the steps that ask it: adapter, requirements negotiation, device.
/// Shared by both hosts so they cannot drift; only the surface differs.
#[derive(Debug)]
pub(crate) struct GpuRequest<'a> {
    pub(crate) label: &'static str,
    pub(crate) power_preference: PowerPreference,
    pub(crate) optional: wgpu::Features,
    pub(crate) compatible_surface: Option<&'a wgpu::Surface<'static>>,
}

impl GpuRequest<'_> {
    /// The adapters [`Self::open`] tries, best first, each with what it negotiates: those that
    /// present to the surface and meet [`DeviceRequirements`], in `power_preference`'s order
    /// ([`PowerPreference::rank`]). With none that meets them, the best one's refusal says why;
    /// with no adapter at all, wgpu's own answer does. Empty where the instance's search leaves
    /// every adapter there is to a later one.
    fn candidates(
        &self,
        instance: &GpuInstance,
    ) -> Result<Vec<(wgpu::Adapter, DeviceRequirements)>, GpuRequestError> {
        let raw = instance.raw();
        let mut adapters = executor::block_on(raw.enumerate_adapters(wgpu::Backends::all()));
        if let Some(surface) = self.compatible_surface {
            adapters.retain(|adapter| adapter.is_surface_supported(surface));
        }
        // Stable, so adapters of one type keep the backends' order, as wgpu's own sort does.
        adapters.sort_by_key(|adapter| self.power_preference.rank(adapter.get_info().device_type));
        if adapters.is_empty() {
            // wgpu's error names what it searched; an adapter it finds after all is a candidate.
            adapters.push(executor::block_on(raw.request_adapter(
                &wgpu::RequestAdapterOptions {
                    power_preference: self.power_preference.into(),
                    compatible_surface: self.compatible_surface,
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                },
            ))?);
        }
        adapters.retain(|adapter| instance.takes(adapter.get_info().device_type));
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
            _ => Ok(candidates),
        }
    }

    /// Open a device on the first adapter of [`Self::candidates`] that opens one; with none, the
    /// first adapter's failure, and `None` where [`Self::candidates`] is empty. Refused: wgpu's
    /// `request_adapter` and its one adapter, as a driver can report what its device then refuses:
    /// NVIDIA's OpenGL 3.3 adapter claims compute shaders, ranks over a Vulkan CPU one as an
    /// `Other` device, and fails every device it opens.
    pub(crate) fn open(
        &self,
        instance: &GpuInstance,
    ) -> Result<Option<RequestedGpu>, GpuRequestError> {
        let mut failure = None;
        for (adapter, requirements) in self.candidates(instance)? {
            match self.open_with(adapter, requirements) {
                Ok(gpu) => return Ok(Some(gpu)),
                Err(why) => {
                    failure.get_or_insert(why);
                }
            }
        }
        failure.map_or(Ok(None), Err)
    }

    /// Open a device on `adapter` with `requirements`, as [`DeviceRequirements::negotiate`]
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
                // Long-lived atlases, buffers and a staging belt reused every frame: the shape
                // `Performance` is for.
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
                default_queue: wgpu::QueueDescriptor {
                    label: Some(self.label),
                },
            }))?;

        // Which GPU won the `power_preference` sort decides a session's frame times (a hybrid
        // laptop's wrong pick means cross-adapter copies), and nothing else reports it.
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
    use crate::gpu::device::gpu_instance::GpuInstance;
    use crate::gpu::device::requested_gpu::GpuRequest;
    use crate::gpu::error::GpuRequestError;

    impl GpuRequest<'_> {
        pub(crate) fn adapter(
            &self,
            instance: &GpuInstance,
        ) -> Result<Option<wgpu::Adapter>, GpuRequestError> {
            let first = self.candidates(instance)?.into_iter().next();
            Ok(first.map(|(adapter, _)| adapter))
        }
    }
}
