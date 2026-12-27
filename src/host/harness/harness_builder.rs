//! [`HarnessBuilder`]: the settings a [`Harness`] seals at build, and the [`HarnessDepth`] its frames
//! run to.

use crate::display::system_scale::SystemScale;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::frame::gpu_timings::FrameTiming;
use crate::gpu::surface::owned_target::OwnedTarget;
use crate::gpu::texel::TargetFormat;
use crate::host::harness::{Harness, HarnessPaint};
use crate::host::headless_window::{HeadlessSettings, HeadlessWindow};
use crate::host::host_core::HostCore;
use crate::host::host_cpu::HostCpu;
use crate::primitives::reduction::Reductions;
use crate::renderer::row_table::RowTable;
use crate::text::font_scope::FontScope;
use crate::text::shaper::TextShaper;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::window_frames::frame_spec::TargetKey;
use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;
use crate::window::window_token::WindowToken;
use glam::UVec2;
use std::convert::Infallible;
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::time::Duration;

/// The label of the texture a [`HarnessDepth::Gpu`] harness paints into.
pub(super) const TARGET_LABEL: &str = "palantir.harness";

/// How far a [`Harness`]'s frames run.
#[derive(Debug)]
pub enum HarnessDepth {
    /// Record through damage, and build no draw list: input, layout and hit tests, as a unit
    /// test reads them, at the least cost.
    Record,
    /// Build the draw list too, on the CPU, and paint nothing.
    Compose,
    /// Paint on a device into a texture of the window's size, which a shot reads.
    Gpu {
        /// The device the window paints on.
        gpu: Gpu,
        /// The texture format of the window: [`HarnessDepth::gpu`] takes 8-bit sRGB RGBA, and a float
        /// format keeps linear values past 8 bits, for a [`Harness::capture`] that blends frames.
        format: TargetFormat,
    },
}

impl HarnessDepth {
    /// [`Self::Gpu`] on `gpu` in 8-bit sRGB RGBA, the format a shot reads.
    pub const fn gpu(gpu: Gpu) -> Self {
        Self::Gpu {
            gpu,
            format: TargetFormat::RGBA8_SRGB,
        }
    }

    /// [`Self::Gpu`] on `gpu` in 16-bit float RGBA, which keeps linear values past 8 bits, for
    /// a [`Harness::capture`] that blends frames.
    pub const fn gpu_float(gpu: Gpu) -> Self {
        Self::Gpu {
            gpu,
            format: TargetFormat::RGBA16_FLOAT,
        }
    }
}

/// How a session's [settle](crate::AgentWindow::settle) and [play](crate::AgentWindow::play) run
/// the frames.
#[derive(Clone, Copy, Debug)]
pub(super) struct SettlePace {
    pub(super) frame_dt: Duration,
    /// The frames that ask for another before the window reads as unsettled.
    pub(super) settle_frames: NonZeroU32,
    /// The real time a settle waits for a wake while the app is busy.
    pub(super) background_wait: Duration,
}

/// The settings a [`Harness`] opens with. [`Harness::builder`] sets the defaults each setter
/// names.
#[derive(Debug)]
#[must_use]
pub struct HarnessBuilder<A = Infallible> {
    size: UVec2,
    settings: HeadlessSettings,
    depth: HarnessDepth,
    strategy: PresentStrategy,
    pace: SettlePace,
    warm: bool,
    actions: PhantomData<fn() -> A>,
}

impl HarnessBuilder {
    pub(super) const fn new(size: UVec2) -> Self {
        Self {
            size,
            settings: HeadlessSettings::new(FontScope::Bundled),
            depth: HarnessDepth::Record,
            strategy: PresentStrategy::Retained,
            pace: SettlePace {
                frame_dt: Duration::from_nanos(16_666_667),
                settle_frames: NonZeroU32::new(600).unwrap(),
                background_wait: Duration::from_secs(30),
            },
            warm: true,
            actions: PhantomData,
        }
    }
}

impl<A: 'static> HarnessBuilder<A> {
    /// A window whose records give `B`, the [action](crate::App::Action) of the app it runs; a
    /// builder starts at none, as `HashMap::new` settles the hasher.
    pub fn actions<B: 'static>(self) -> HarnessBuilder<B> {
        let Self {
            size,
            settings,
            depth,
            strategy,
            pace,
            warm,
            actions: _,
        } = self;
        HarnessBuilder {
            size,
            settings,
            depth,
            strategy,
            pace,
            warm,
            actions: PhantomData,
        }
    }

    /// Physical pixels per logical pixel, as the platform would report it; [`SystemScale::ONE`] by
    /// default. The window stays `size` physical pixels, so at 2 a 600 × 200 window is 300 × 100
    /// logical. The app's own scale goes on top through
    /// [`WindowSettings::user_scale`](crate::WindowSettings::user_scale).
    pub const fn system_scale(mut self, scale: SystemScale) -> Self {
        self.settings.system_scale = scale;
        self
    }

    /// The monitor's refresh rate, which repaint wakes coalesce to; none by default.
    pub const fn refresh_millihertz(mut self, millihertz: NonZeroU32) -> Self {
        self.settings.refresh_millihertz = Some(millihertz);
        self
    }

    /// The color scheme the system reports, as the winit host reports the desktop's; none by
    /// default, so [`Preference::System`](crate::Preference::System) shows the fallback.
    pub const fn system_color_scheme(mut self, scheme: ColorScheme) -> Self {
        self.settings.preferences.color_scheme = Some(scheme);
        self
    }

    /// The motion, transparency and power the system asks to reduce, as the winit host reports the
    /// desktop's; [`Reductions::NONE`] by default.
    pub const fn system_reductions(mut self, reductions: Reductions) -> Self {
        self.settings.preferences.reductions = reductions;
        self
    }

    /// Opts into GPU timestamp and pipeline-statistics collection, as the other hosts' builders
    /// do; the device needs the wgpu features. Off by default.
    pub const fn collect_gpu_stats(mut self, collect_gpu_stats: bool) -> Self {
        self.settings.options.timing = FrameTiming::new(collect_gpu_stats);
        self
    }

    /// Whether axis-aligned paint edges snap to physical pixels; on by default.
    pub const fn pixel_snap(mut self, pixel_snap: bool) -> Self {
        self.settings.options.pixel_snap = pixel_snap;
        self
    }

    /// Which faces the window shapes against; [`FontScope::Bundled`] by default, so metrics do
    /// not depend on the machine. A shaper set by [`Self::shaper`] wins over it.
    pub const fn fonts(mut self, scope: FontScope) -> Self {
        self.settings.options.fonts = scope;
        self
    }

    /// Shape through `shaper` instead of one loaded from [`Self::fonts`].
    pub fn shaper(mut self, shaper: TextShaper) -> Self {
        self.settings.options.shaper = Some(shaper);
        self
    }

    /// How far each frame runs; [`HarnessDepth::Record`] by default.
    pub fn depth(mut self, depth: HarnessDepth) -> Self {
        self.depth = depth;
        self
    }

    /// The time one frame of a session's [settle](crate::AgentWindow::settle) and
    /// [play](crate::AgentWindow::play) takes; 1/60 s by default.
    ///
    /// # Panics
    ///
    /// At [`Self::build`], when `dt` is zero or past the longest step an animation integrates,
    /// 0.1 s.
    pub const fn frame_dt(mut self, dt: Duration) -> Self {
        self.pace.frame_dt = dt;
        self
    }

    /// The frames that ask for another a session's [settle](crate::AgentWindow::settle) runs
    /// before the window reads as unsettled; 600 by default, ten seconds at 60 frames a second.
    /// Frames of a busy app, those its wakes bring and those it asks for, do not count.
    pub const fn settle_frames(mut self, frames: NonZeroU32) -> Self {
        self.pace.settle_frames = frames;
        self
    }

    /// How long, in real time, a session's [settle](crate::AgentWindow::settle) waits for a
    /// [wake](crate::Waker) while the app [is busy](crate::App::is_busy) and asks no frame; 30 s by
    /// default. Twenty of it bound the settle of an app that stays busy.
    pub const fn background_wait(mut self, wait: Duration) -> Self {
        self.pace.background_wait = wait;
        self
    }

    /// Opens the window cold, as every other host does, so its first frame runs
    /// [`RecordPass::Warmup`](crate::RecordPass::Warmup) ahead of its first pass: for an app that
    /// sets itself up there. Warm by default, as a test counts its passes from the first frame.
    pub const fn cold(mut self) -> Self {
        self.warm = false;
        self
    }

    /// Open the window.
    ///
    /// # Panics
    ///
    /// As each setter says; at [`HarnessDepth::Gpu`], when either side of the size is zero or past
    /// the device's largest 2D texture, or the device cannot run Palantir's pipelines
    /// ([`DeviceRequirements`](crate::DeviceRequirements)).
    #[track_caller]
    pub fn build(self) -> Harness<A> {
        let options = &self.settings.options;
        let shaper = options.shaper_or_else(|| TextShaper::with_fonts(options.fonts));
        let token = Harness::WINDOW;
        let preferences = self.settings.preferences;
        match &self.depth {
            HarnessDepth::Record => {
                let cpu = HostCpu::new(options, shaper, preferences);
                self.open_cpu(cpu, token, None)
            }
            HarnessDepth::Compose => {
                let cpu = HostCpu::new(options, shaper, preferences);
                self.open_cpu(cpu, token, Some(RowTable::default()))
            }
            HarnessDepth::Gpu { gpu, format } => {
                let target = OwnedTarget::window(gpu, TARGET_LABEL, self.size, *format);
                let HostCore { cpu, device } =
                    HostCore::new(gpu.clone(), options, shaper, preferences);
                let opens_at = TargetKey::of(target.as_target());
                let mut window = self.window(cpu, token, opens_at);
                window.frames.attach(&device.backend);
                self.open(window, HarnessPaint::Gpu { target, device })
            }
        }
    }

    /// Open the window with no device, whose draw list, where it builds one, takes its gradients in
    /// `rows`.
    fn open_cpu(self, cpu: HostCpu, token: WindowToken, rows: Option<RowTable>) -> Harness<A> {
        let size = self.size;
        let window = self.window(cpu, token, HarnessPaint::unpainted(size));
        self.open(window, HarnessPaint::Cpu { size, rows })
    }

    fn window(&self, cpu: HostCpu, token: WindowToken, target: TargetKey) -> HeadlessWindow<A> {
        let opens_at = self.settings.opening(target);
        HeadlessWindow::open(cpu, token, self.strategy, Some(opens_at), &self.settings)
    }

    fn open(self, window: HeadlessWindow<A>, paint: HarnessPaint) -> Harness<A> {
        Harness::<A>::assert_frame_dt(self.pace.frame_dt);
        assert!(
            self.pace.frame_dt > Duration::ZERO,
            "a frame takes some time"
        );
        let mut harness = Harness::open(window, paint, self.pace);
        if self.warm {
            harness.mark_warm();
        }
        harness
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::host::harness::harness_builder::HarnessBuilder;
    use crate::text::shaper::TextShaper;
    use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;

    impl<A: 'static> HarnessBuilder<A> {
        /// Shape with the mono fallback: deterministic metrics that tests compute by hand, wrong
        /// for a width that follows a label.
        pub fn mono(self) -> Self {
            self.shaper(TextShaper::test_mono())
        }

        /// Present as the winit host does, through [`PresentStrategy::DirectAdaptive`], so a bench
        /// measures what the desktop pays.
        pub(crate) const fn swapchain_present(mut self) -> Self {
            self.strategy = PresentStrategy::DirectAdaptive;
            self
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::host::harness::Harness;
    use crate::host::harness::harness_builder::{HarnessBuilder, HarnessDepth};
    use crate::host::host_cpu::HostCpu;
    use crate::renderer::row_table::RowTable;
    use crate::ui::resources::UiResources;
    use crate::window::window_token::WindowToken;

    impl<A: 'static> HarnessBuilder<A> {
        pub(crate) fn build_over(self, resources: UiResources, token: WindowToken) -> Harness<A> {
            let cpu = HostCpu::over(resources, &self.settings.options, self.settings.preferences);
            let rows = match self.depth {
                HarnessDepth::Record => None,
                HarnessDepth::Compose => Some(RowTable::default()),
                HarnessDepth::Gpu { .. } => {
                    unreachable!("a window over shared resources has no device")
                }
            };
            self.open_cpu(cpu, token, rows)
        }
    }
}
