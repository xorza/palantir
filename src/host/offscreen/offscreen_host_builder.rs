//! [`OffscreenHostBuilder`]: what an [`OffscreenHost`] is built with.

use crate::display::system_scale::SystemScale;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::frame::gpu_timings::FrameTiming;
use crate::host::headless_window::{HeadlessSettings, HeadlessWindow};
use crate::host::host_core::HostCore;
use crate::host::offscreen::{HostTime, OffscreenHost, OffscreenTime};
use crate::host::realtime_clock::RealtimeClock;
use crate::primitives::reduction::Reductions;
use crate::text::font_scope::FontScope;
use crate::text::shaper::TextShaper;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;
use std::convert::Infallible;
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::time::Duration;

/// Seals offscreen policy before allocating the backend and the window's frames.
#[derive(Debug)]
#[must_use]
pub struct OffscreenHostBuilder<A = Infallible> {
    pub(super) gpu: Gpu,
    pub(super) settings: HeadlessSettings,
    pub(super) strategy: PresentStrategy,
    pub(super) time: OffscreenTime,
    pub(super) actions: PhantomData<fn() -> A>,
}

impl<A: 'static> OffscreenHostBuilder<A> {
    /// A host whose records give `B`, the [action](crate::App::Action) of the app it runs; a
    /// builder starts at none.
    pub fn actions<B: 'static>(self) -> OffscreenHostBuilder<B> {
        let Self {
            gpu,
            settings,
            strategy,
            time,
            actions: _,
        } = self;
        OffscreenHostBuilder {
            gpu,
            settings,
            strategy,
            time,
            actions: PhantomData,
        }
    }

    /// Which faces this host shapes against; [`FontScope::Bundled`] by default, so measurement is
    /// machine-independent. A shaper set by [`Self::shaper`] wins.
    pub const fn fonts(mut self, scope: FontScope) -> Self {
        self.settings.options.fonts = scope;
        self
    }

    /// Shape through `shaper` instead of one loaded from [`Self::fonts`], to share one
    /// shaped-buffer cache or preloaded fonts.
    pub fn shaper(mut self, shaper: TextShaper) -> Self {
        self.settings.options.shaper = Some(shaper);
        self
    }

    /// Opts into GPU timestamp and pipeline-statistics collection; the device needs the wgpu
    /// features.
    pub const fn collect_gpu_stats(mut self, collect_gpu_stats: bool) -> Self {
        self.settings.options.timing = FrameTiming::new(collect_gpu_stats);
        self
    }

    /// What frames and input are stamped with; [`OffscreenTime::Realtime`] by default.
    pub const fn time(mut self, time: OffscreenTime) -> Self {
        self.time = time;
        self
    }

    /// Promises every frame renders into the *same* texture, so the target keeps the last frame's
    /// pixels. A texture of another size or format is a new target, painted in full.
    ///
    /// Off by default, where frames go through a retained backbuffer and are copied out. On, a
    /// frame paints straight into the target, a partial one repainting only its damage; a frame
    /// that takes a screenshot, outlines its damage, or captures a backdrop from a target without
    /// `COPY_SRC` still goes through the backbuffer.
    ///
    /// **Only say it if it is true:** with a fresh texture each call, everything outside the
    /// damage is whatever it contained.
    pub const fn retained_target(mut self, retained_target: bool) -> Self {
        self.strategy = if retained_target {
            PresentStrategy::Retained
        } else {
            PresentStrategy::BackbufferCopy
        };
        self
    }

    /// Physical pixels per logical pixel, standing in for the platform's device pixel ratio;
    /// [`SystemScale::ONE`] by default. The app's scale goes on top through
    /// [`WindowSettings::user_scale`](crate::WindowSettings::user_scale).
    pub const fn system_scale(mut self, scale: SystemScale) -> Self {
        self.settings.system_scale = scale;
        self
    }

    /// The display's refresh rate, which repaint wakes coalesce to; none by default. The host's
    /// [`set_refresh_millihertz`](OffscreenHost::set_refresh_millihertz) changes it later.
    pub const fn refresh_millihertz(mut self, millihertz: NonZeroU32) -> Self {
        self.settings.refresh_millihertz = Some(millihertz);
        self
    }

    /// The color scheme the system reports; none by default, so
    /// [`Preference::System`](crate::Preference::System) shows the fallback.
    pub const fn system_color_scheme(mut self, scheme: ColorScheme) -> Self {
        self.settings.preferences.color_scheme = Some(scheme);
        self
    }

    /// The motion, transparency and power the system asks to reduce; [`Reductions::NONE`] by
    /// default.
    pub const fn system_reductions(mut self, reductions: Reductions) -> Self {
        self.settings.preferences.reductions = reductions;
        self
    }

    /// Whether axis-aligned paint edges snap to physical pixels.
    pub const fn pixel_snap(mut self, pixel_snap: bool) -> Self {
        self.settings.options.pixel_snap = pixel_snap;
        self
    }

    /// Backs this host's [`Clipboard`](crate::Clipboard) with the OS clipboard instead of the
    /// in-process buffer, which stays underneath. Off by default: thumbnailers and compositors
    /// never cut text. See [`Recorder::clipboard`](crate::widget::Recorder::clipboard).
    #[cfg(feature = "system-clipboard")]
    pub const fn system_clipboard(mut self, system_clipboard: bool) -> Self {
        self.settings.options.system_clipboard = system_clipboard;
        self
    }

    /// Allocates the shared core and the window's frames from the sealed settings.
    ///
    /// # Panics
    ///
    /// Panics if the device cannot run Palantir's pipelines, see
    /// [`DeviceRequirements`](crate::DeviceRequirements).
    pub fn build(self) -> OffscreenHost<A> {
        let options = &self.settings.options;
        let fonts = options.fonts;
        let shaper = options.shaper_or_else(|| TextShaper::with_fonts(fonts));
        let HostCore { cpu, device } =
            HostCore::new(self.gpu, options, shaper, self.settings.preferences);
        // No size: the host learns its target with the first frame.
        let mut window = HeadlessWindow::open(
            cpu,
            OffscreenHost::WINDOW,
            self.strategy,
            None,
            &self.settings,
        );
        window.frames.attach(&device.backend);
        let time = match self.time {
            OffscreenTime::Realtime => HostTime::Realtime(RealtimeClock::new()),
            OffscreenTime::Manual => HostTime::Manual(Duration::ZERO),
        };
        OffscreenHost {
            window,
            device,
            time,
        }
    }
}

/// The visual suite's and the benches' own setting.
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::host::offscreen::offscreen_host_builder::OffscreenHostBuilder;
    use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;

    impl<A: 'static> OffscreenHostBuilder<A> {
        /// Present as the winit host does, through `PresentStrategy::DirectAdaptive`.
        pub const fn swapchain_present(mut self) -> Self {
            self.strategy = PresentStrategy::DirectAdaptive;
            self
        }
    }
}
