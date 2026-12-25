//! [`OffscreenHost`]: the headless peer of [`WinitHost`](crate::WinitHost), rendering into a
//! caller-supplied [`RenderTarget`] with no winit and no swapchain.
//!
//! **One window, no window lifecycle.** A frame that records [`Ui::open_window`] or
//! [`Ui::close_window`] leaves the command in [`OffscreenHost::window_commands`] for the caller.
//! Window *settings* ([`Ui::request_cursor`](crate::Ui::request_cursor),
//! [`Ui::set_vsync`](crate::Ui::set_vsync)) are accepted but inert.
//!
//! Every rejection is a caller mistake, so `frame` panics rather than returning a `Result`.

pub(crate) mod offscreen_host_builder;

use crate::display::system_scale::SystemScale;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::gpu_wait::GpuWait;
use crate::gpu::surface::render_target::RenderTarget;
use crate::host::headless_window::{HeadlessCanvas, HeadlessSettings, HeadlessWindow};
use crate::host::host_device::HostDevice;
use crate::host::offscreen::offscreen_host_builder::OffscreenHostBuilder;
use crate::host::realtime_clock::RealtimeClock;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::input_delta::InputDelta;
use crate::primitives::reduction::Reductions;
use crate::text::font_scope::FontScope;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::frame_report::FrameReport;
use crate::ui::window_frames::present::present_strategy::PresentStrategy;
use crate::window::window_commands::WindowCommand;
use crate::window::window_token::WindowToken;
use std::num::NonZeroU32;
use std::time::Duration;

/// The offscreen analog of `WinitHost`, rendering into a texture.
#[derive(Debug)]
pub struct OffscreenHost {
    window: HeadlessWindow,
    device: HostDevice,
    time: HostTime,
}

/// What an [`OffscreenHost`]'s frames and input are stamped with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffscreenTime {
    /// The wall clock since the host was built.
    Realtime,
    /// A time that moves only on [`OffscreenHost::advance`] and [`OffscreenHost::set_time`], from
    /// zero: every frame samples the same phase until then, so screenshots reproduce.
    Manual,
}

#[derive(Debug)]
enum HostTime {
    Realtime(RealtimeClock),
    Manual(Duration),
}

impl HostTime {
    fn now(&self) -> Duration {
        match self {
            Self::Realtime(clock) => clock.now(),
            Self::Manual(now) => *now,
        }
    }

    #[track_caller]
    fn manual(&mut self) -> &mut Duration {
        match self {
            Self::Manual(now) => now,
            Self::Realtime(_) => {
                panic!(
                    "an offscreen host steps its time only when built with OffscreenTime::Manual"
                )
            }
        }
    }
}

impl OffscreenHost {
    /// The token of this host's one window, as handed to [`App::record`].
    pub const WINDOW: WindowToken = WindowToken(0);

    /// Starts building an offscreen host: bundled fonts, no GPU timing, wall-clock time, pixel
    /// snapping on.
    pub const fn builder(gpu: Gpu) -> OffscreenHostBuilder {
        OffscreenHostBuilder {
            gpu,
            settings: HeadlessSettings::new(FontScope::Bundled),
            strategy: PresentStrategy::BackbufferCopy,
            time: OffscreenTime::Realtime,
        }
    }

    /// The window's `Ui`, for what no method here reads.
    pub const fn ui(&self) -> &Ui {
        self.window.frames.ui()
    }

    /// The window's `Ui`, to change what no method here changes.
    pub const fn ui_mut(&mut self) -> &mut Ui {
        self.window.frames.ui_mut()
    }

    /// Delivers one input event to the window's `Ui` and reports whether it asks for a repaint,
    /// stamped with the time the next frame reads.
    pub fn on_input(&mut self, event: InputEvent<'_>) -> InputDelta {
        let now = self.time.now();
        self.window.frames.on_input(event, now)
    }

    /// Move the host's time forward by `dt`; events fed afterward and the next frame carry it.
    ///
    /// # Panics
    ///
    /// Panics unless the host was built with [`OffscreenTime::Manual`].
    #[track_caller]
    pub fn advance(&mut self, dt: Duration) -> &mut Self {
        *self.time.manual() += dt;
        self
    }

    /// Park the host's time at `time`.
    ///
    /// # Panics
    ///
    /// Panics unless the host was built with [`OffscreenTime::Manual`].
    #[track_caller]
    pub fn set_time(&mut self, time: Duration) -> &mut Self {
        *self.time.manual() = time;
        self
    }

    /// Report `scheme` as the system's; `None`, the start, reports nothing. The next frame shows
    /// the resolved scheme.
    pub fn set_system_color_scheme(&mut self, scheme: Option<ColorScheme>) -> &mut Self {
        self.window.set_system_color_scheme(scheme);
        self
    }

    /// Report `reductions` as what the system asks to reduce, all three at once;
    /// [`Reductions::NONE`] at the start. See [`Ui::reductions`].
    pub fn set_system_reductions(&mut self, reductions: Reductions) -> &mut Self {
        self.window.set_system_reductions(reductions);
        self
    }

    /// Block until the device has finished every frame submitted so far and the copies of their
    /// screenshots are back, also when other threads poll the same device. A screenshot asked for
    /// then lands in the next frame, so one wait and one frame read it in
    /// [`Ui::screenshot_taken`](crate::Ui::screenshot_taken). Returns how the wait ended.
    pub fn wait_for_gpu(&self) -> GpuWait {
        self.device.wait_for_gpu(&self.window.frames)
    }

    /// Block until a [`Waker`](crate::Waker) of this window wakes it, or `timeout` passes, in real
    /// time; whether a wake waits for the next frame.
    pub fn wait_for_wake(&self, timeout: Duration) -> bool {
        self.window.wait_for_wake(timeout)
    }

    /// Whether a [`Waker`](crate::Waker) of this window woke it since the last frame.
    pub fn has_pending_wake(&self) -> bool {
        self.window.is_wake_pending()
    }

    /// The windows the last frame opened or closed with [`Ui::open_window`] and
    /// [`Ui::close_window`], in call order. This host has one window and opens or closes none.
    pub fn window_commands(&self) -> &[WindowCommand] {
        self.window.commands().as_slice()
    }

    /// Whether the device this host draws with is lost, to a GPU reset, a driver update or a
    /// removed GPU. [`Self::frame`] then runs the app and paints nothing until the app gives the
    /// host a new device through [`Self::recover`].
    ///
    /// The loss shows once a call to the device finds it; a device the app destroys reads lost
    /// after the next [`Self::wait_for_gpu`].
    pub fn is_device_lost(&self) -> bool {
        self.device.gpu().is_lost()
    }

    /// Draw with `gpu` from now on, in place of a lost device: every GPU object the host holds is
    /// built again on it, and the UI state stays. The next frame records and paints whole. The
    /// app fills each image that is not [resident](crate::ImageHandle::is_resident) again with
    /// [`ImageHandle::update`](crate::ImageHandle::update), and makes its targets again on `gpu`.
    ///
    /// # Panics
    ///
    /// Panics if `gpu` cannot run Palantir's pipelines, as [`OffscreenHostBuilder::build`] does.
    pub fn recover(&mut self, gpu: Gpu) {
        self.window.recover(&mut self.device, gpu);
    }

    /// Report `scale` physical pixels per logical pixel from the next frame on, as a move to a
    /// monitor of another density changes it.
    pub const fn set_system_scale(&mut self, scale: SystemScale) -> &mut Self {
        self.window.system_scale = scale;
        self
    }

    /// Report the display's refresh rate, which repaint wakes coalesce to, from the next frame
    /// on; `None` reports none.
    pub const fn set_refresh_millihertz(&mut self, millihertz: Option<NonZeroU32>) -> &mut Self {
        self.window.refresh_millihertz = millihertz;
        self
    }

    /// Runs one offscreen application frame against `target`, filling it even when the UI is
    /// unchanged. The target may change between calls, unless the builder promised
    /// [`OffscreenHostBuilder::retained_target`]. [`Self::WINDOW`] goes to [`App::record`], with
    /// the semantics of [`crate::WinitHost`]. On a lost device it paints nothing.
    ///
    /// The app's scale multiplies onto the host's [system scale](Self::set_system_scale). The
    /// caller paces the frames by the report: the next when
    /// [`repaint_requested`](FrameReport::repaint_requested) or
    /// [`repaint_at`](FrameReport::repaint_at) says, and no sooner than
    /// [`earliest_repaint_at`](FrameReport::earliest_repaint_at) while power is reduced.
    ///
    /// # Panics
    ///
    /// Panics where a screenshot the frame takes passes the device's largest buffer, as
    /// [`Ui::request_screenshot`](crate::Ui::request_screenshot) says.
    pub fn frame(&mut self, target: RenderTarget<'_>, app: &mut impl App) -> FrameReport {
        let now = self.time.now();
        self.window
            .paint_frame(
                app,
                HeadlessCanvas {
                    device: &mut self.device,
                    target,
                },
                now,
            )
            .report()
    }
}

/// Peepholes for the visual suite and the benches.
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::damage::Damage;
    use crate::gpu::atlas_memory::AtlasMemory;
    use crate::gpu::texel::TargetFormat;
    use crate::host::offscreen::OffscreenHost;
    use crate::primitives::geometry::rect::Rect;
    use crate::renderer::render_buffer::RenderBuffer;

    #[cfg(test)]
    use crate::gpu::pipeline::effect_pipeline::wgpu_effect_store::WgpuEffectStore;
    #[cfg(test)]
    use crate::gpu::surface::render_target::RenderTarget;
    #[cfg(test)]
    use crate::renderer::frontend::composer::paint_order::internals::GroupCloses;
    #[cfg(test)]
    use crate::ui::app::App;
    #[cfg(test)]
    use crate::ui::window_frames::WindowFrames;
    #[cfg(test)]
    use crate::ui::window_frames::present::built_frame::{BuiltFrame, CpuFrame};
    #[cfg(test)]
    use crate::ui::window_frames::present::frame_spec::{FrameSpec, TargetKey};
    #[cfg(test)]
    use crate::ui::window_frames::present::present_facts::PaintPath;

    impl OffscreenHost {
        /// Have the next frame paint `damage` over a change of `changed`, whatever damage it finds.
        pub(crate) fn force_next_frame(&mut self, damage: Damage, changed: &[Rect]) {
            self.window.frames.force_next_frame(damage, changed);
        }

        /// The frame `target` describes at the host's time, as [`Self::frame`] runs it.
        #[cfg(test)]
        pub(super) fn spec(&self, target: RenderTarget<'_>) -> FrameSpec {
            self.window.spec(TargetKey::of(target), self.time.now())
        }

        /// The CPU half of a frame that paints, for a test of a frame that is never presented.
        #[cfg(test)]
        pub(super) fn record(&mut self, spec: FrameSpec, app: &mut impl App) -> CpuFrame<'_> {
            self.device
                .frame(&mut self.window.cpu, &mut self.window.frames, spec, app)
        }

        /// Both halves of a frame onto `target`, with `between` run after the first.
        #[cfg(test)]
        pub(super) fn halves<R>(
            &mut self,
            target: RenderTarget<'_>,
            app: &mut impl App,
            between: impl FnOnce(Option<&BuiltFrame<'_>>, &WindowFrames) -> R,
        ) -> R {
            let spec = self.spec(target);
            let CpuFrame { built, .. } =
                self.device
                    .frame(&mut self.window.cpu, &mut self.window.frames, spec, app);
            let read = between(built.as_ref(), &self.window.frames);
            if let Some(built) = built {
                let _ = self.device.submit(&mut self.window.frames, target, built);
            }
            read
        }

        /// The store the host's effects build in.
        #[cfg(test)]
        pub(crate) const fn effect_store(&self) -> &WgpuEffectStore {
            self.device.backend().effect_store()
        }

        /// A frame's path onto `target`, `None` where it draws nothing.
        #[cfg(test)]
        pub(super) fn frame_path(
            &mut self,
            target: RenderTarget<'_>,
            app: &mut impl App,
        ) -> Option<PaintPath> {
            self.halves(target, app, |built, _| built.and_then(BuiltFrame::path))
        }

        /// Why the groups of the most recent [`OffscreenHost::frame`]'s draw list closed.
        #[cfg(test)]
        pub(crate) fn group_closes(&self) -> GroupCloses {
            self.window.cpu.frontend.group_closes()
        }

        /// Draw list the most recent [`OffscreenHost::frame`] composed; the benchmark replays it.
        pub(crate) const fn last_render_buffer(&self) -> &RenderBuffer {
            self.window.cpu.frontend.buffer()
        }

        /// Shades every shadow corner's cutout instead of baking tables; the visual suite's reference.
        pub fn disable_cutout_tables(&mut self) {
            self.window.frames.disable_cutout_tables();
        }

        /// Draws every shadow as one quad instead of its template; the visual suite's reference.
        pub fn disable_shadow_template(&mut self) {
            self.device.backend_mut().disable_shadow_template();
        }

        /// Draws every box, circle and triangle as one quad instead of its template; the visual
        /// suite's reference.
        pub fn disable_shape_template(&mut self) {
            self.device.backend_mut().disable_shape_template();
        }

        /// Whether the shared backend has built a pipeline set for `format`.
        pub fn has_format_pipelines(&self, format: TargetFormat) -> bool {
            self.device.backend().has_format_pipelines(format)
        }

        /// Every atlas's memory on the host's device.
        pub(crate) fn atlas_memory(&self) -> AtlasMemory {
            self.device.backend().atlas_memory()
        }

        /// Images resident in the GPU texture cache.
        pub fn gpu_image_cache_len(&self) -> usize {
            self.device.backend().gpu_image_cache_len()
        }

        /// The blurs the last frame ran, one per backdrop whose cached result went stale.
        pub(crate) const fn backdrop_blurs(&self) -> usize {
            self.device.backend().backdrop_blurs()
        }

        /// Paints the next frame in full, as after a swapchain reconfigure.
        pub const fn invalidate_target_contents(&mut self) {
            self.window.frames.invalidate_target_contents();
        }
    }
}

#[cfg(test)]
mod tests;
