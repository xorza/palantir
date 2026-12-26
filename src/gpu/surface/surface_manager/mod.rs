//! Device startup and the retained authority that creates native-window surfaces and picks
//! their configuration.

use std::num::NonZeroU32;
use std::sync::Arc;

use glam::UVec2;
use wgpu::rwh::HasDisplayHandle;

use crate::gpu::device::device_floor::DeviceFloor;
use crate::gpu::device::device_requirements::DeviceRequirements;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::gpu_instance::GpuInstance;
use crate::gpu::device::power_preference::PowerPreference;
use crate::gpu::device::requested_gpu::{GpuRequest, RequestedGpu};
use crate::gpu::error::{GpuRequestError, SurfaceError, SurfaceStartError};
use crate::gpu::frame::gpu_timings::FrameTiming;
use crate::gpu::surface::window_surface::{WindowSurface, swapchain_mode};
use crate::window::vsync::Vsync;
use std::fmt;

/// The compositor renders into the surface texture.
const REQUIRED_SURFACE_USAGES: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT;

/// Taken when offered. A GLES surface advertises only `RENDER_ATTACHMENT`, so requiring these made
/// it unusable; without `COPY_DST` the backbuffer is drawn onto the surface
/// ([`Backbuffer::present_onto`](crate::gpu::surface::backbuffer::Backbuffer::present_onto)), and
/// without `COPY_SRC` a frame whose backdrops capture paints through the backbuffer.
const OPTIONAL_SURFACE_USAGES: wgpu::TextureUsages =
    wgpu::TextureUsages::COPY_DST.union(wgpu::TextureUsages::COPY_SRC);

/// Device and swapchain choices a host seals at startup.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HostGpuConfig {
    pub(crate) power_preference: PowerPreference,
    pub(crate) vsync: Vsync,
    pub(crate) timing: FrameTiming,
}

/// The display a windowed instance opens on, kept so a recovery opens a new instance there.
trait InstanceDisplay: HasDisplayHandle + fmt::Debug + Send + Sync {}

impl<D: HasDisplayHandle + fmt::Debug + Send + Sync> InstanceDisplay for D {}

#[derive(Debug)]
pub(crate) struct SurfaceManager {
    /// What every instance opens on: a handle to the display alone, as [`FirstWindow::display`].
    display: Arc<dyn InstanceDisplay>,
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    /// Sealed at startup, and asked for again by a recovery. Its pacing is app-global; both
    /// states map to automatic policies every surface accepts.
    config: HostGpuConfig,
    /// The largest 2D texture side of the device the windows draw with now, which each surface
    /// keeps its extent inside.
    max_extent: NonZeroU32,
}

/// What [`SurfaceManager::start`] opens the device for: the first window and the display it lives
/// on. Generic to keep the windowing toolkit out of this module.
#[derive(Debug)]
pub(crate) struct FirstWindow<'a, D, W> {
    /// Kept by the instance for its whole life, as GLES reads its EGL display from it: a handle to
    /// the display alone, so the window's native resources go when the window closes.
    pub(crate) display: D,
    pub(crate) window: &'a Arc<W>,
    pub(crate) size: UVec2,
}

/// What [`SurfaceManager::start`] returns: the device it opened, and the adapter-probe surface
/// reused as the first window's swapchain.
#[derive(Debug)]
pub(crate) struct SurfaceStartup {
    pub(crate) surfaces: SurfaceManager,
    pub(crate) gpu: Gpu,
    pub(crate) first_surface: WindowSurface,
}

impl SurfaceManager {
    pub(crate) fn start<D, W>(
        first: FirstWindow<'_, D, W>,
        config: HostGpuConfig,
    ) -> Result<SurfaceStartup, SurfaceStartError>
    where
        D: HasDisplayHandle + fmt::Debug + Send + Sync + 'static,
        W: wgpu::DisplayAndWindowHandle + fmt::Debug + 'static,
    {
        let FirstWindow {
            display,
            window,
            size,
        } = first;
        let display: Arc<dyn InstanceDisplay> = Arc::new(display);
        let Opened {
            instance,
            surface,
            gpu: RequestedGpu { adapter, gpu },
        } = Opened::on(&display, window, config, DeviceFloor::Any)?
            .expect("a search for any device opens one or says why not");
        let surfaces = Self {
            display,
            instance,
            adapter,
            config,
            max_extent: gpu.max_texture_dimension(),
        };
        let first_surface = surfaces.build_window_surface(surface, size)?;
        Ok(SurfaceStartup {
            surfaces,
            gpu,
            first_surface,
        })
    }

    /// Open a new device in place of a lost one, as [`Self::start`] opened the first: on a new
    /// instance and a re-picked adapter, presenting to `window`, whose `surface` is made again on
    /// it. The old surface goes first, as it unconfigures on the device it was built for and a
    /// platform may refuse a second surface on one window; configured on the new device, it would
    /// release its old swapchain through that device (wgpu-hal `vulkan::Surface::configure`).
    ///
    /// A new instance, so nothing the lost device's instance read of its adapters outlives a
    /// driver update or a removed GPU. Every other window's surface is made again on it
    /// ([`Self::renew`]).
    ///
    /// It takes no device under `floor`, and answers `None` where the machine offers only such;
    /// a host whose device already draws on the CPU takes any.
    pub(crate) fn reopen<W>(
        &mut self,
        window: &Arc<W>,
        surface: &mut WindowSurface,
        floor: DeviceFloor,
    ) -> Result<Option<Gpu>, SurfaceStartError>
    where
        W: wgpu::DisplayAndWindowHandle + fmt::Debug + 'static,
    {
        surface.release();
        let floor = if DeviceFloor::Gpu.takes(self.adapter.get_info().device_type) {
            floor
        } else {
            DeviceFloor::Any
        };
        let Some(Opened {
            instance,
            surface: raw,
            gpu: RequestedGpu { adapter, gpu },
        }) = Opened::on(&self.display, window, self.config, floor)?
        else {
            return Ok(None);
        };
        self.instance = instance;
        self.adapter = adapter;
        self.max_extent = gpu.max_texture_dimension();
        *surface = self.rebuilt(raw, surface)?;
        Ok(Some(gpu))
    }
}

/// A device and the instance and surface it was found with.
struct Opened {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    gpu: RequestedGpu,
}

impl Opened {
    /// Open a device that presents to `window`; `None` where only ones under `floor` do. A search
    /// that fails drops its surface before the next makes one, as a platform may refuse a second
    /// surface on one window.
    fn on<W>(
        display: &Arc<dyn InstanceDisplay>,
        window: &Arc<W>,
        config: HostGpuConfig,
        floor: DeviceFloor,
    ) -> Result<Option<Self>, SurfaceStartError>
    where
        W: wgpu::DisplayAndWindowHandle + fmt::Debug + 'static,
    {
        GpuInstance::windowed(display, floor, |instance| {
            let surface = create_surface(instance.raw(), window)?;
            let gpu = open_device(&instance, config, &surface)?;
            Ok(gpu.map(|gpu| Self {
                instance: instance.into_raw(),
                surface,
                gpu,
            }))
        })
    }
}

/// Open a device on an adapter that presents to `surface`. Timing features are optional:
/// `DeviceRequirements` drops those the adapter lacks rather than failing.
fn open_device(
    instance: &GpuInstance,
    config: HostGpuConfig,
    surface: &wgpu::Surface<'static>,
) -> Result<Option<RequestedGpu>, GpuRequestError> {
    GpuRequest {
        label: "palantir.device",
        power_preference: config.power_preference,
        optional: match config.timing {
            FrameTiming::Off => wgpu::Features::empty(),
            FrameTiming::On => DeviceRequirements::GPU_STATS_FEATURES,
        },
        compatible_surface: Some(surface),
    }
    .open(instance)
}

/// Create a native surface for `window`; free because the adapter is picked
/// against it before a [`SurfaceManager`] exists.
fn create_surface<W>(
    instance: &wgpu::Instance,
    window: &Arc<W>,
) -> Result<wgpu::Surface<'static>, SurfaceError>
where
    W: wgpu::DisplayAndWindowHandle + fmt::Debug + 'static,
{
    instance
        .create_surface(Arc::clone(window))
        .map_err(|source| SurfaceError::Create { source })
}

impl SurfaceManager {
    /// Create a surface for an additional window, of `size` inside what the device backs.
    pub(crate) fn make_surface<W>(
        &self,
        window: &Arc<W>,
        size: UVec2,
    ) -> Result<WindowSurface, SurfaceError>
    where
        W: wgpu::DisplayAndWindowHandle + fmt::Debug + 'static,
    {
        let surface = create_surface(&self.instance, window)?;
        self.build_window_surface(surface, size)
    }

    /// Make `window`'s `surface` again, at its size inside what the device backs and its pacing,
    /// configured on its first [`WindowSurface::prepare`]: after the platform lost it, or on the
    /// device a recovery attached. The old one goes first, as in [`Self::reopen`]; on a failure the
    /// surface reads lost, and the host tries again.
    pub(crate) fn renew<W>(
        &self,
        window: &Arc<W>,
        surface: &mut WindowSurface,
    ) -> Result<(), SurfaceError>
    where
        W: wgpu::DisplayAndWindowHandle + fmt::Debug + 'static,
    {
        surface.release();
        let raw = create_surface(&self.instance, window)?;
        *surface = self.rebuilt(raw, surface)?;
        Ok(())
    }

    /// `raw` configured as `old` was: the size the host wants, inside what this device backs, and
    /// its pacing.
    fn rebuilt(
        &self,
        raw: wgpu::Surface<'static>,
        old: &WindowSurface,
    ) -> Result<WindowSurface, SurfaceError> {
        let mut surface = self.build_window_surface(raw, old.wanted())?;
        let _ = surface.set_vsync(old.vsync());
        Ok(surface)
    }

    /// Pick an sRGB format and bundle `surface` with a fresh configuration of `size`, held inside
    /// what the device backs, without calling `surface.configure`; the first
    /// [`WindowSurface::prepare`] applies it.
    fn build_window_surface(
        &self,
        surface: wgpu::Surface<'static>,
        size: UVec2,
    ) -> Result<WindowSurface, SurfaceError> {
        let caps = surface.get_capabilities(&self.adapter);
        let config = build_surface_config(&caps, size, self.config.vsync)?;
        Ok(WindowSurface::new(surface, config, self.max_extent))
    }
}

fn build_surface_config(
    caps: &wgpu::SurfaceCapabilities,
    size: UVec2,
    vsync: Vsync,
) -> Result<wgpu::SurfaceConfiguration, SurfaceError> {
    if caps.formats.is_empty() || caps.present_modes.is_empty() || caps.alpha_modes.is_empty() {
        return Err(SurfaceError::Incompatible);
    }
    let missing = REQUIRED_SURFACE_USAGES.difference(caps.usages);
    if !missing.is_empty() {
        return Err(SurfaceError::MissingUsages { missing });
    }
    // The pipeline writes linear values and relies on an sRGB swapchain.
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|format| {
            format.has_srgb_suffix()
                && caps
                    .color_spaces(*format)
                    .contains(wgpu::SurfaceColorSpaces::SRGB)
        })
        .ok_or(SurfaceError::MissingSrgb)?;
    Ok(wgpu::SurfaceConfiguration {
        usage: REQUIRED_SURFACE_USAGES | (caps.usages & OPTIONAL_SURFACE_USAGES),
        format,
        color_space: wgpu::SurfaceColorSpace::Srgb,
        width: size.x,
        height: size.y,
        present_mode: swapchain_mode(vsync),
        alpha_mode: if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes[0]
        },
        view_formats: vec![],
        desired_maximum_frame_latency: 1,
    })
}

#[cfg(test)]
mod tests;
