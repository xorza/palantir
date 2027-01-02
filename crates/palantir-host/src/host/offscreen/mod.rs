//! [`OffscreenHost`]: the headless peer of [`WinitHost`](crate::WinitHost), rendering into a
//! caller-supplied [`RenderTarget`] with no winit and no swapchain.
//!
//! **One window, no window lifecycle.** An [`open_window`](palantir_core::Commands::open_window) or
//! a [`close_window`](UiCommands::close_window) of the app leaves the command in
//! [`OffscreenHost::window_commands`] for the caller, and the open hears
//! [`OpenWindowError::NoWindows`].
//! Window *settings*
//! ([`Recorder::set_cursor`](palantir_core::widget::Recorder::set_cursor),
//! [`WindowSettings::vsync`](palantir_core::WindowSettings::vsync)) are accepted but inert.
//!
//! Every rejection is a caller mistake, so `frame` panics rather than returning a `Result`.

pub(crate) mod offscreen_host_builder;

use std::convert::Infallible;
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::time::Duration;

use crate::host::headless_window::{HeadlessCanvas, HeadlessSettings, HeadlessWindow};
use crate::host::host_device::HostDevice;
use crate::host::offscreen::offscreen_host_builder::OffscreenHostBuilder;
use crate::host::realtime_clock::RealtimeClock;
use crate::host::window_frames::presenter::present_strategy::PresentStrategy;
use palantir_core::parts::{FrameCause, WindowOp, assets};
use palantir_core::{
    App, Assets, ClipboardError, ColorScheme, FontScope, FrameReport, Image, InputDelta,
    InputEvent, OpenWindowError, Reductions, SystemScale, UiCommands, Window, WindowCommand,
    WindowToken,
};
use palantir_render::{Gpu, GpuWait, RenderTarget};

/// The offscreen analog of `WinitHost`, rendering into a texture.
#[derive(Debug)]
pub struct OffscreenHost<A = Infallible> {
    window: HeadlessWindow<A>,
    device: HostDevice,
    time: HostTime,
    /// The window commands of the last frame.
    commands: Vec<WindowCommand>,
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
            actions: PhantomData,
        }
    }
}

impl<A: 'static> OffscreenHost<A> {
    /// What the host's windows load through.
    pub fn assets(&self) -> Assets {
        assets::new(self.window.cpu.resources.clone())
    }

    /// The window as its last frame left it.
    pub fn window(&self) -> &Window {
        self.window.frames.shown().window()
    }

    /// Carry out what `ask` asks for at once, as an [`App::update`] does ahead of its frame.
    pub fn command(&mut self, ask: impl FnOnce(&mut UiCommands)) {
        self.window.frames.command(ask);
    }

    /// Have the next frame run the app, also where it would only step an animation, as a
    /// [`Waker`](palantir_core::Waker) does.
    pub const fn request_repaint(&mut self) -> &mut Self {
        self.window.frames.request_frame();
        self
    }

    /// The text on this host's clipboard, `None` when it holds none.
    ///
    /// # Errors
    ///
    /// When the system refuses the read, on a host that uses the desktop's clipboard.
    pub fn clipboard_text(&self) -> Result<Option<String>, ClipboardError> {
        self.window.cpu.resources.clipboard().text()
    }

    /// The image on this host's clipboard, `None` when it holds none, as after a copy of text.
    ///
    /// # Errors
    ///
    /// As [`Self::clipboard_text`].
    pub fn clipboard_image(&self) -> Result<Option<Image>, ClipboardError> {
        self.window.cpu.resources.clipboard().image()
    }

    /// Delivers one input event to the window and reports whether it asks for a repaint,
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
    /// [`Reductions::NONE`] at the start. See
    /// [`Window::reductions`](palantir_core::Window::reductions).
    pub fn set_system_reductions(&mut self, reductions: Reductions) -> &mut Self {
        self.window.set_system_reductions(reductions);
        self
    }

    /// Block until the device has finished every frame submitted so far and the copies of their
    /// screenshots are back, also when other threads poll the same device. A screenshot [asked
    /// for](palantir_core::Commands::screenshot) then lands in the next frame. Returns how the wait
    /// ended.
    pub fn wait_for_gpu(&self) -> GpuWait {
        self.window.wait_for_gpu(&self.device)
    }

    /// Block until a [`Waker`](palantir_core::Waker) of this window wakes it, or `timeout` passes,
    /// in real time; whether a wake waits for the next frame.
    pub fn wait_for_wake(&self, timeout: Duration) -> bool {
        self.window.wait_for_wake(timeout)
    }

    /// Whether a [`Waker`](palantir_core::Waker) of this window woke it since the last frame.
    pub fn has_pending_wake(&self) -> bool {
        self.window.is_wake_pending()
    }

    /// The windows the last frame opened and closed with
    /// [`Commands::open_window`](palantir_core::Commands::open_window) and
    /// [`UiCommands::close_window`], in call order. This host has one window and applies none.
    pub fn window_commands(&self) -> &[WindowCommand] {
        &self.commands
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
    /// app fills each image that is [`Lost`](palantir_core::ImageState::Lost) again with
    /// [`Assets::update_image`](palantir_core::Assets::update_image), and makes its targets again
    /// on `gpu`.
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
    /// the semantics of [`crate::WinitHost`]. On a lost device it paints nothing. With three frames
    /// in flight, this one among them, it blocks until the GPU is done with the oldest.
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
    /// [`Commands::screenshot`](palantir_core::Commands::screenshot) says.
    pub fn frame(
        &mut self,
        target: RenderTarget<'_>,
        app: &mut impl App<Action = A>,
    ) -> FrameReport {
        let now = self.time.now();
        let mut recorded = self.window.paint_frame(
            app,
            HeadlessCanvas {
                device: &mut self.device,
                target,
            },
            now,
        );
        if self.list_window_commands() {
            recorded.asked = Some(FrameCause::Driven);
        }
        recorded.report()
    }

    /// List the window commands of the frame that ran, and answer each open asked; whether any was.
    fn list_window_commands(&mut self) -> bool {
        self.commands.clear();
        let mut answered = false;
        for op in self.window.commands.drain() {
            let (map, outcome) = match op {
                WindowOp::Close(token) => {
                    self.commands.push(WindowCommand::Close(token));
                    continue;
                }
                WindowOp::Withdrawn(ask) => (ask.map, OpenWindowError::Withdrawn),
                WindowOp::Open(ask) => {
                    self.commands.push(WindowCommand::Open {
                        token: ask.token,
                        config: *ask.config,
                    });
                    (ask.map, OpenWindowError::NoWindows)
                }
            };
            self.window.frames.answer(map(Err(outcome)));
            answered = true;
        }
        answered
    }
}

/// Peepholes for the visual suite and the benches.
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::host::offscreen::OffscreenHost;
    use crate::host::window_frames::WindowFrames;
    use palantir_core::parts::Damage;
    use palantir_core::{ColorScheme, Rect, RgbaF32, ThemeError, ThemeSet, WindowSettings};
    use palantir_render::TargetFormat;
    use palantir_render::internals::{AtlasMemory, HiddenFragments, WgpuEffectStore};
    use palantir_render::parts::RenderBuffer;

    impl<A: 'static> OffscreenHost<A> {
        /// Edit the settings the window holds, which a [`recorded_app`](crate::internals::recorded_app)
        /// runs under, and ask for a frame where what it shows moved.
        pub fn edit_settings(&mut self, edit: impl FnOnce(&mut WindowSettings)) -> &mut Self {
            self.window.frames.edit_settings(edit);
            self
        }

        /// Load `theme` and show it for `scheme`, as an app does at a record.
        ///
        /// # Errors
        ///
        /// [`ThemeError`] where the theme names an effect it cannot paint.
        pub fn set_scheme_theme(
            &mut self,
            scheme: ColorScheme,
            theme: impl Into<ThemeSet>,
        ) -> Result<(), ThemeError> {
            self.window.frames.set_scheme_theme(scheme, theme)
        }

        /// Clear each frame to `color`, whatever the theme says.
        pub fn set_window_bg(&mut self, color: RgbaF32) {
            self.window.frames.ui_mut().theme_mut().window_bg = color;
        }

        /// Have the next frame paint `damage` over a change of `changed`, whatever damage it finds.
        pub fn force_next_frame(&mut self, damage: Damage, changed: &[Rect]) {
            self.window.frames.force_next_frame(damage, changed);
        }

        pub const fn frames_mut(&mut self) -> &mut WindowFrames<A> {
            &mut self.window.frames
        }

        /// Draw list the most recent [`OffscreenHost::frame`] composed; the benchmark replays it.
        pub const fn last_render_buffer(&self) -> &RenderBuffer {
            self.window.cpu.frontend.buffer()
        }

        /// Shades every shadow corner's cutout instead of baking tables; the visual suite's reference.
        pub fn disable_cutout_tables(&mut self) {
            self.window.frames.disable_cutout_tables();
        }

        /// Draws every shadow as one quad instead of its template; the visual suite's reference.
        pub fn disable_shadow_template(&mut self) {
            self.device.backend.disable_shadow_template();
        }

        /// Draws every box, circle and triangle as one quad instead of its template; the visual
        /// suite's reference.
        pub fn disable_shape_template(&mut self) {
            self.device.backend.disable_shape_template();
        }

        /// Draws as a device that treats hidden fragments as `hidden` says.
        pub const fn hide_fragments_as(&mut self, hidden: HiddenFragments) {
            self.device.backend.hide_fragments_as(hidden);
        }

        /// Whether the shared backend has built a pipeline set for `format`.
        pub fn has_format_pipelines(&self, format: TargetFormat) -> bool {
            self.device.backend.has_format_pipelines(format)
        }

        /// Every atlas's memory on the host's device.
        pub fn atlas_memory(&self) -> AtlasMemory {
            self.device.backend.atlas_memory()
        }

        /// Images resident in the GPU texture cache.
        pub fn gpu_image_cache_len(&self) -> usize {
            self.device.backend.gpu_image_cache_len()
        }

        /// Texel writes into image textures so far, a band of a streamed image each one.
        pub fn gpu_image_uploads(&self) -> u32 {
            self.device.backend.gpu_image_uploads()
        }

        /// The blurs the last frame ran, one per backdrop whose cached result went stale.
        pub const fn backdrop_blurs(&self) -> usize {
            self.device.backend.backdrop_blurs()
        }

        /// Paints the next frame in full, as after a swapchain reconfigure.
        pub const fn invalidate_target_contents(&mut self) {
            self.window.frames.invalidate_target_contents();
        }

        /// The store the host's effects build in.
        pub const fn effect_store(&self) -> &WgpuEffectStore {
            self.device.backend.effect_store()
        }
    }
}

#[cfg(test)]
mod tests;
