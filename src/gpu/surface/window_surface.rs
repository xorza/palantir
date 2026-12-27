//! One window's swapchain: the surface, its configuration, and the frames it hands out.

use std::num::NonZeroU32;

use glam::UVec2;

use crate::common::tracy;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::surface::present_damage::PresentDamage;
use crate::gpu::surface::render_target::RenderTarget;
use crate::gpu::texel::TargetFormat;
use crate::window::vsync::Vsync;

/// A window's swapchain, from
/// [`SurfaceManager::make_surface`](crate::gpu::surface::surface_manager::SurfaceManager::make_surface).
/// It holds the configuration the host wants beside the one the swapchain was last built with,
/// and [`Self::prepare`] rebuilds only when they differ: `surface.configure` waits for device
/// idle (wgpu #7447: 100 ms+ stalls), and Wayland resends identical configures.
#[derive(Debug)]
pub(crate) struct WindowSurface {
    /// `None` once the platform lost it or the host [released](Self::release) it: a lost surface
    /// does not configure, so the host makes the window a new one
    /// ([`SurfaceManager::renew`](crate::gpu::surface::surface_manager::SurfaceManager::renew)),
    /// and the lost one goes first, as a platform may refuse a second surface on one window.
    surface: Option<wgpu::Surface<'static>>,
    config: wgpu::SurfaceConfiguration,
    /// What the swapchain was built with; `None` before the first build and once it went stale.
    applied: Option<wgpu::SurfaceConfiguration>,
    extent: Extent,
}

/// The size the host wants a swapchain at, and the largest 2D texture side of the device it
/// presents through, which may be less than a window's: kept apart, so a surface made again on a
/// device that backs more gets the window's size back.
#[derive(Clone, Copy, Debug)]
struct Extent {
    wanted: UVec2,
    max: NonZeroU32,
}

impl Extent {
    /// The size the device can back: at least one texel, at most [`Self::max`] a side, as a
    /// swapchain past the device's 2D texture limit fails wgpu's validation.
    const fn configured(self) -> UVec2 {
        let max = self.max.get();
        UVec2::new(
            clamp_side(self.wanted.x, max),
            clamp_side(self.wanted.y, max),
        )
    }
}

/// Whether the swapchain still holds what the last frame presented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub(crate) enum TargetContents {
    Held,
    /// It is new, or there is none, so the window paints whole.
    Gone,
}

impl WindowSurface {
    pub(super) const fn new(
        surface: wgpu::Surface<'static>,
        mut config: wgpu::SurfaceConfiguration,
        max: NonZeroU32,
    ) -> Self {
        let extent = Extent {
            wanted: UVec2::new(config.width, config.height),
            max,
        };
        let size = extent.configured();
        config.width = size.x;
        config.height = size.y;
        Self {
            surface: Some(surface),
            config,
            applied: None,
            extent,
        }
    }

    /// The size the host last asked for, which the device may not back.
    pub(crate) const fn wanted(&self) -> UVec2 {
        self.extent.wanted
    }

    pub(crate) const fn size(&self) -> UVec2 {
        UVec2::new(self.config.width, self.config.height)
    }

    /// Point the swapchain at `size`, held inside what the device backs, and answer whether that
    /// changed it; the next [`Self::prepare`] rebuilds it.
    pub(crate) fn resize(&mut self, size: UVec2) -> bool {
        self.extent.wanted = size;
        let size = self.extent.configured();
        if self.size() == size {
            return false;
        }
        self.config.width = size.x;
        self.config.height = size.y;
        true
    }

    pub(crate) fn format(&self) -> TargetFormat {
        TargetFormat::held(self.config.format)
    }

    pub(crate) const fn gives_copy(&self) -> bool {
        self.config.usage.contains(wgpu::TextureUsages::COPY_SRC)
    }

    pub(crate) const fn vsync(&self) -> Vsync {
        vsync_of(self.config.present_mode)
    }

    /// Point the swapchain at `vsync` and answer whether that changed it; compared by present
    /// mode, so writing the same state back rebuilds nothing.
    pub(crate) fn set_vsync(&mut self, vsync: Vsync) -> bool {
        if self.vsync() == vsync {
            return false;
        }
        self.config.present_mode = swapchain_mode(vsync);
        true
    }

    pub(crate) const fn is_lost(&self) -> bool {
        self.surface.is_none()
    }

    /// Let go of the surface, which unconfigures on the device it was built for, ahead of a new
    /// one; it reads lost until then.
    pub(crate) fn release(&mut self) {
        self.surface = None;
        self.applied = None;
    }

    /// Rebuild the swapchain when the configuration it was built with is not the one wanted. A
    /// lost surface has nothing to rebuild: its acquire reports the loss.
    ///
    /// A configure on a lost device builds nothing, and wgpu panics on an acquire from a surface
    /// no configure built (`NotConfigured`), so the build counts only on a device still healthy
    /// after it; [`Self::acquire`] refuses until one does. One the platform refuses, as a surface
    /// lost since the last acquire is refused, lets go of the surface, so the acquire reports the
    /// loss and the host makes a new one behind its backoff. Each of the three answers
    /// [`TargetContents::Gone`], so the frame paints and its acquire runs: one that painted nothing
    /// would leave the window with no swapchain until some later frame.
    pub(crate) fn prepare(&mut self, gpu: &Gpu) -> TargetContents {
        let Some(surface) = &self.surface else {
            return TargetContents::Gone;
        };
        if self.applied.as_ref() == Some(&self.config) {
            return TargetContents::Held;
        }
        let refusal = gpu.refusal_of(|| surface.configure(&gpu.device, &self.config));
        if let Some(error) = refusal {
            log::warn!("the platform refused a window's swapchain: {error}");
            self.release();
            return TargetContents::Gone;
        }
        self.applied = (!gpu.is_lost()).then(|| self.config.clone());
        TargetContents::Gone
    }

    /// Have the next [`Self::prepare`] rebuild the swapchain, as one the platform lost or
    /// reported stale.
    pub(crate) fn mark_stale(&mut self) {
        self.applied = None;
    }

    /// Take the next frame to render into; the tracy zone closes on the acquire, where a
    /// vsync-paced frame blocks. A surface the platform lost is dropped here, and every acquire
    /// until the host replaces it reports [`Acquired::Lost`].
    pub(crate) fn acquire(&mut self) -> Acquired {
        let Some(surface) = &self.surface else {
            return Acquired::Lost;
        };
        if self.applied.is_none() {
            return Acquired::Unconfigured;
        }
        let acquired = {
            tracy::zone!("Surface::acquire");
            surface.get_current_texture()
        };
        match acquired {
            wgpu::CurrentSurfaceTexture::Success(frame) => Acquired::Ready(SurfaceFrame(frame)),
            // Dropping the frame lets the caller reconfigure: `configure` panics with
            // `PreviousOutputExists` while an acquired texture lives.
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                Acquired::Suboptimal(SurfaceFrame(frame))
            }
            wgpu::CurrentSurfaceTexture::Outdated => Acquired::Outdated,
            wgpu::CurrentSurfaceTexture::Lost => {
                self.release();
                Acquired::Lost
            }
            wgpu::CurrentSurfaceTexture::Timeout => Acquired::Timeout,
            wgpu::CurrentSurfaceTexture::Validation => Acquired::Validation,
            wgpu::CurrentSurfaceTexture::Occluded => Acquired::Occluded,
        }
    }
}

const fn clamp_side(side: u32, max: u32) -> u32 {
    if side < 1 {
        1
    } else if side > max {
        max
    } else {
        side
    }
}

/// The swapchain policy `vsync` asks for. Both are automatic policies every
/// surface accepts, so either applies to a live swapchain directly.
pub(super) const fn swapchain_mode(vsync: Vsync) -> wgpu::PresentMode {
    match vsync {
        Vsync::On => wgpu::PresentMode::AutoVsync,
        Vsync::Off => wgpu::PresentMode::AutoNoVsync,
    }
}

/// Which [`Vsync`] state `mode` paces like. A configuration holds only the two modes
/// [`swapchain_mode`] writes; the match names every mode, so none reads as either through a
/// catch-all arm. Free to keep graphics-API types out of `crate::window`.
const fn vsync_of(mode: wgpu::PresentMode) -> Vsync {
    match mode {
        wgpu::PresentMode::AutoVsync | wgpu::PresentMode::Fifo | wgpu::PresentMode::FifoRelaxed => {
            Vsync::On
        }
        wgpu::PresentMode::AutoNoVsync
        | wgpu::PresentMode::Immediate
        | wgpu::PresentMode::Mailbox => Vsync::Off,
    }
}

#[derive(Debug)]
pub(crate) enum Acquired {
    Ready(SurfaceFrame),
    /// A frame that still presents from a stale swapchain: present or drop it, then rebuild.
    Suboptimal(SurfaceFrame),
    /// The swapchain no longer matches the surface. Rebuild it and paint again.
    Outdated,
    /// The platform lost the surface, which no configure revives: the window needs a new one.
    Lost,
    /// The acquire timed out. Paint again.
    Timeout,
    /// The call was rejected; back off rather than build a draw list nothing accepts.
    Validation,
    /// No configure built the swapchain, as one on a lost device does not: back off until the
    /// device's recovery builds it.
    Unconfigured,
    /// The window is not visible. Nothing to paint.
    Occluded,
}

#[derive(Debug)]
pub(crate) struct SurfaceFrame(wgpu::SurfaceTexture);

impl SurfaceFrame {
    pub(crate) fn target(&self) -> RenderTarget<'_> {
        RenderTarget::new(&self.0.texture)
    }

    pub(crate) fn present(self, gpu: &Gpu, damage: &PresentDamage) {
        match damage {
            PresentDamage::Whole => gpu.queue.present(self.0),
            PresentDamage::Within(rects) => gpu.queue.present_with_damage(self.0, rects),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::surface::window_surface::{Extent, swapchain_mode, vsync_of};
    use crate::window::vsync::Vsync;
    use glam::UVec2;
    use std::num::NonZeroU32;

    /// A side holds between one texel and the device's edge, and a window of 5000 a device of 4096
    /// cut gets its 5000 back on one of 8192.
    #[test]
    fn an_extent_holds_inside_the_device() {
        for (wanted, max, configured) in [
            (UVec2::new(0, u32::MAX), 4096, UVec2::new(1, 4096)),
            (UVec2::new(4097, 0), 4096, UVec2::new(4096, 1)),
            (UVec2::new(1, 4096), 4096, UVec2::new(1, 4096)),
            (UVec2::new(800, 600), 4096, UVec2::new(800, 600)),
            (UVec2::new(5000, 100), 4096, UVec2::new(4096, 100)),
            (UVec2::new(5000, 100), 8192, UVec2::new(5000, 100)),
        ] {
            let max = NonZeroU32::new(max).unwrap();
            let extent = Extent { wanted, max };
            assert_eq!(extent.configured(), configured, "{wanted} at {max}");
        }
    }

    /// Every resolvable mode classifies and [`swapchain_mode`] inverts it, so a per-frame
    /// `WindowSettings::vsync` write-back reconfigures nothing.
    #[test]
    fn every_present_mode_classifies_and_the_classification_round_trips() {
        for (mode, expected) in [
            (wgpu::PresentMode::AutoVsync, Vsync::On),
            (wgpu::PresentMode::Fifo, Vsync::On),
            (wgpu::PresentMode::FifoRelaxed, Vsync::On),
            (wgpu::PresentMode::AutoNoVsync, Vsync::Off),
            (wgpu::PresentMode::Immediate, Vsync::Off),
            (wgpu::PresentMode::Mailbox, Vsync::Off),
        ] {
            assert_eq!(vsync_of(mode), expected, "{mode:?}");
        }
        for vsync in [Vsync::On, Vsync::Off] {
            assert_eq!(vsync_of(swapchain_mode(vsync)), vsync, "{vsync:?}");
        }
    }

    #[test]
    fn both_vsync_states_map_to_automatic_policies() {
        assert_eq!(swapchain_mode(Vsync::On), wgpu::PresentMode::AutoVsync);
        assert_eq!(swapchain_mode(Vsync::Off), wgpu::PresentMode::AutoNoVsync);
        assert_eq!(Vsync::default(), Vsync::On, "vsync is on unless asked off");
    }
}
