//! The device and queue Palantir draws with.

use crate::common::executor;
use crate::device::backbuffer_out::BackbufferOut;
use crate::device::copy_pitch::CopyPitch;
use crate::device::device_health::DeviceHealth;
use crate::device::device_requirements::IMMEDIATES_BYTES;
use crate::device::gpu_wait::GpuWait;
use crate::device::hidden_fragments::HiddenFragments;
use crate::device::pass_traffic::PassTraffic;
use crate::device::pipeline_builds::PipelineBuilds;
use std::iter;
use std::num::NonZeroU32;
use std::thread;
use std::time::{Duration, Instant};

/// How long [`Gpu::wait_until`] waits for the device before it gives up, as Zed's headless
/// readback does. It bounds only a hang no system resets: Windows (TDR) and amdgpu reset a GPU job
/// that runs past 2 s, which ends a hang as a loss long before. A wait that returns early reports
/// work done when it is not, so the bound sits far above a slow drain, such as a test's on
/// software Vulkan.
const WAIT_TIMEOUT: Duration = Duration::from_secs(30);

/// What [`Gpu::create_filled_buffer`] makes: `size` bytes, a multiple of
/// [`wgpu::COPY_BUFFER_ALIGNMENT`], for `usage`. Mapped at creation by the call.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FilledBuffer<'a> {
    pub(crate) label: &'a str,
    pub(crate) size: u64,
    pub(crate) usage: wgpu::BufferUsages,
}

/// A graphics device and its queue.
///
/// An application that opened its own wraps the pair here for
/// `OffscreenHost::builder`; one that used
/// [`RequestedGpu`](crate::RequestedGpu) finds it in [`gpu`](crate::RequestedGpu::gpu).
/// Cloning clones the handles, not the device, and every clone sees the device's loss.
#[derive(Clone, Debug)]
pub struct Gpu {
    #[doc(hidden)]
    pub device: wgpu::Device,
    #[doc(hidden)]
    pub queue: wgpu::Queue,
    health: DeviceHealth,
    pass_traffic: PassTraffic,
    backbuffer_out: BackbufferOut,
    hidden_fragments: HiddenFragments,
    copy_pitch: CopyPitch,
    pipeline_builds: PipelineBuilds,
}

impl Gpu {
    /// Draw through a device the caller owns. It must have been requested with
    /// [`DeviceRequirements`](crate::DeviceRequirements); the host builders check that.
    ///
    /// Takes over the device's lost callback and its uncaptured-error handler, replacing any set
    /// before. The handler still panics on an error while the device is healthy, as wgpu's default
    /// does. Wrap a device once and clone the `Gpu`: a second `new` on the same device takes the
    /// callback from the first.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let info = device.adapter_info();
        Self {
            health: DeviceHealth::watch(&device),
            pass_traffic: PassTraffic::of(&info),
            backbuffer_out: BackbufferOut::of(&info),
            hidden_fragments: HiddenFragments::of(&info),
            copy_pitch: CopyPitch::of(device.features()),
            pipeline_builds: PipelineBuilds::of(&info),
            device,
            queue,
        }
    }

    /// The device, to make the textures a host renders into.
    pub const fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The device's queue.
    pub const fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Lose the device, as a GPU hang does, to see an app recover: every clone reads it lost, and
    /// every host and window that paints with it paints nothing until given a new one.
    ///
    /// `Device::destroy` makes every later call a no-op, as wgpu's own device-loss tests use it,
    /// and the wait runs the lost callback, as a real loss runs it inside the call that finds the
    /// loss. Unlike a driver's loss, it does not end the process in a blocking wait.
    pub fn lose(&self) {
        self.device.destroy();
        let _ = self.drain(None, WAIT_TIMEOUT);
        debug_assert!(self.is_lost(), "the lost callback ran");
    }

    /// The layout a pipeline recipe's `PipelineRecipe::layout` takes, over `bind_group_layouts`,
    /// with the immediate-region size every pipeline declares, [`IMMEDIATES_BYTES`].
    ///
    pub(crate) fn pipeline_layout(
        &self,
        label: &'static str,
        bind_group_layouts: &[Option<&wgpu::BindGroupLayout>],
    ) -> wgpu::PipelineLayout {
        self.device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts,
                immediate_size: IMMEDIATES_BYTES,
            })
    }

    /// The device's `max_texture_dimension_2d`: the ceiling on surfaces, registered images,
    /// `GpuView` targets, the atlases and the backdrop blur's textures. A zero limit panics: no
    /// adapter reports one.
    pub fn max_texture_dimension(&self) -> NonZeroU32 {
        NonZeroU32::new(self.device.limits().max_texture_dimension_2d)
            .expect("device texture dimension limit is zero")
    }

    /// A buffer as `spec` describes, created holding `parts` one after another at its start. On a
    /// device lost before or inside the call, wgpu hands back an invalid buffer whose range does
    /// not map: it comes back unfilled. Refused: `create_buffer_init` and an `expect` on the
    /// mapped range, which end the process on a loss no call has reported yet.
    pub(crate) fn create_filled_buffer(
        &self,
        spec: FilledBuffer<'_>,
        parts: &[&[u8]],
    ) -> wgpu::Buffer {
        let FilledBuffer { label, size, usage } = spec;
        let len: usize = parts.iter().map(|part| part.len()).sum();
        // A mapped range spans whole `COPY_BUFFER_ALIGNMENT` units.
        let mapped = (len as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        debug_assert!(mapped <= size, "a filled buffer holds its bytes");
        debug_assert!(
            size.is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
            "a mapped buffer is whole copy units"
        );
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: true,
        });
        if mapped != 0 {
            match buffer.slice(..mapped).get_mapped_range_mut() {
                Ok(mut view) => {
                    let mut at = 0;
                    for part in parts {
                        view.slice(at..at + part.len()).copy_from_slice(part);
                        at += part.len();
                    }
                }
                Err(error) => debug_assert!(self.is_lost(), "a healthy device maps: {error}"),
            }
        }
        buffer.unmap();
        buffer
    }

    #[doc(hidden)]
    pub const fn pass_traffic(&self) -> PassTraffic {
        self.pass_traffic
    }

    pub(crate) const fn pipeline_builds(&self) -> PipelineBuilds {
        self.pipeline_builds
    }

    pub(crate) const fn backbuffer_out(&self) -> BackbufferOut {
        self.backbuffer_out
    }

    pub(crate) const fn hidden_fragments(&self) -> HiddenFragments {
        self.hidden_fragments
    }

    #[doc(hidden)]
    pub const fn copy_pitch(&self) -> CopyPitch {
        self.copy_pitch
    }

    /// Whether the device is lost: it draws nothing more, and a host attaches a new one.
    pub fn is_lost(&self) -> bool {
        self.health.is_lost()
    }

    /// Run `call` and give back the validation error it raised, which else is a caller's bug and
    /// panics: for a call the platform itself may refuse. `None` on a lost device, whose errors
    /// say nothing.
    pub(crate) fn refusal_of(&self, call: impl FnOnce()) -> Option<wgpu::Error> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        call();
        // A native device answers at once.
        let error = executor::block_on(scope.pop());
        error.filter(|_| !self.is_lost())
    }

    /// Run the map and work-done callbacks of the submissions the device has finished, without
    /// blocking.
    ///
    /// An empty submit, not `Device::poll`, which wgpu makes fatal on a lost device: a submit
    /// runs the callbacks too (wgpu `Buffer::map_async`), and wgpu drops its error once the device
    /// is lost. Nothing happens on a device already lost.
    #[doc(hidden)]
    pub fn poll(&self) {
        if !self.is_lost() {
            self.queue.submit(iter::empty());
        }
    }

    /// Block until the device has finished every submission made before the call, then until
    /// `landed` holds: the wait for a map callback. The two waits share one bound,
    /// [`WAIT_TIMEOUT`] from the call, so a `landed` that never holds, a map no one started, times
    /// out rather than spinning a core for ever. Returns how the wait ended.
    ///
    /// Once the device's wait returns, every map of a finished submission is collected, by the
    /// wait's own poll or an earlier one on another thread, which runs the callback outside
    /// wgpu's lock as soon as it can, so the spin for it is short. A wait that took the device's
    /// finished work for the callbacks run missed one map in 20,000 with four threads polling (a
    /// high-end NVIDIA laptop GPU, Vulkan), and two in three when a callback slept 1 ms.
    #[doc(hidden)]
    pub fn wait_until(&self, landed: &dyn Fn() -> bool) -> GpuWait {
        self.wait_until_within(landed, WAIT_TIMEOUT)
    }

    /// [`Self::wait_until`] under the bound `timeout`, which the callback's spin takes what the
    /// device's wait left of.
    pub(crate) fn wait_until_within(
        &self,
        landed: &dyn Fn() -> bool,
        timeout: Duration,
    ) -> GpuWait {
        let deadline = Instant::now() + timeout;
        let drained = self.drain(None, timeout);
        if drained != GpuWait::Done {
            return drained;
        }
        while !landed() {
            if self.is_lost() {
                return GpuWait::DeviceLost;
            }
            if Instant::now() >= deadline {
                log::warn!("a map callback did not land in {timeout:?}");
                return GpuWait::TimedOut;
            }
            thread::yield_now();
        }
        GpuWait::Done
    }

    /// Block until the device has finished `submit` and run its callbacks, for at most
    /// [`WAIT_TIMEOUT`]: a frame's wait, which leaves the submits after it in flight. Refused:
    /// [`Self::poll`] in a loop, whose empty submits queue behind the work it waits for.
    pub(crate) fn wait_for(&self, submit: wgpu::SubmissionIndex) -> GpuWait {
        self.drain(Some(submit), WAIT_TIMEOUT)
    }

    /// The blocking wait behind the others, until `submit` is done, or with `None` every submission
    /// made: wgpu's `PollType::Wait`, as wgpu's examples and Zed's readback wait.
    ///
    /// On a device it finds lost, the wgpu palantir is built with completes the work and returns
    /// (`AGENTS.md`, "wgpu comes patched"); a release of wgpu ends the process there.
    #[expect(
        clippy::disallowed_methods,
        reason = "the one blocking wait, behind the health check"
    )]
    fn drain(&self, submit: Option<wgpu::SubmissionIndex>, timeout: Duration) -> GpuWait {
        if self.is_lost() {
            return GpuWait::DeviceLost;
        }
        let waited = self.device.poll(wgpu::PollType::Wait {
            submission_index: submit,
            timeout: Some(timeout),
        });
        if self.is_lost() {
            return GpuWait::DeviceLost;
        }
        if let Err(error) = waited {
            log::warn!("the device did not finish its work in {timeout:?}: {error}");
            return GpuWait::TimedOut;
        }
        GpuWait::Done
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::device::copy_pitch::CopyPitch;
    use crate::device::gpu::{Gpu, WAIT_TIMEOUT};
    use crate::device::hidden_fragments::HiddenFragments;

    impl Gpu {
        /// Block until the device has finished every submission made before the call, for at most
        /// `WAIT_TIMEOUT`; at once on a lost device. A map callback can still be on its way when it
        /// returns; see [`Self::wait_until`].
        pub fn wait(&self) {
            let _ = self.drain(None, WAIT_TIMEOUT);
        }

        /// This handle reads as a device that treats hidden fragments as `hidden` says; other
        /// clones keep their own.
        pub const fn hide_fragments_as(&mut self, hidden: HiddenFragments) {
            self.hidden_fragments = hidden;
        }

        /// This handle copies rows at `pitch`; other clones keep their own. Only
        /// `CopyPitch::Aligned` runs on every device.
        pub const fn copy_at(&mut self, pitch: CopyPitch) {
            self.copy_pitch = pitch;
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::device::backbuffer_out::BackbufferOut;
    use crate::device::gpu::Gpu;
    use crate::device::pass_traffic::PassTraffic;

    impl Gpu {
        /// This handle reads as a device whose passes move `traffic`; other clones keep their own.
        pub const fn paint_as(&mut self, traffic: PassTraffic) {
            self.pass_traffic = traffic;
        }

        /// This handle puts the backbuffer out by `out`; other clones keep their own.
        pub const fn put_backbuffer_by(&mut self, out: BackbufferOut) {
            self.backbuffer_out = out;
        }
    }
}

#[cfg(test)]
mod tests;
