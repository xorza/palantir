//! [`HeadlessWindow`]: the one window a headless host runs, which [`OffscreenHost`] and
//! [`Harness`] both compose.
//!
//! [`OffscreenHost`]: crate::OffscreenHost
//! [`Harness`]: crate::Harness

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use crate::host::host_cpu::HostCpu;
use crate::host::host_device::HostDevice;
use crate::host::host_options::HostOptions;
use crate::host::system_preferences::SystemPreferences;
use crate::host::wake_signal::WakeSignal;
use crate::host::window_frames::WindowFrames;
use crate::host::window_frames::frame_spec::{FrameSpec, TargetKey};
use crate::host::window_frames::presenter::built_frame::CpuFrame;
use crate::host::window_frames::presenter::present_strategy::PresentStrategy;
use palantir_core::parts::{FrameCause, LoadEpochs, RecordedFrame, WindowCommands};
use palantir_core::{App, ColorScheme, FontScope, Reductions, SystemScale, WindowToken};
use palantir_render::parts::{RowTable, gpu};
use palantir_render::{Gpu, GpuWait, RenderTarget};

/// A headless host's one window: the CPU half, the window's frames, the wakes its waker sends, the
/// display facts the host reports, and the window commands its last frame recorded. Each frame
/// runs through [`Self::record_frame`], [`Self::compose_frame`] or [`Self::paint_frame`], so the
/// two headless hosts keep only their clock and their target. Refused: a field and a method of
/// each copied into both hosts, which drifted (the window commands, the system's preferences).
#[derive(Debug)]
pub(super) struct HeadlessWindow<A> {
    pub(super) cpu: HostCpu,
    pub(super) frames: WindowFrames<A>,
    wake: Arc<WakeSignal>,
    pub(super) system_scale: SystemScale,
    pub(super) refresh_millihertz: Option<NonZeroU32>,
    /// What the last frame asked its host to do with windows, which the host drains after each.
    pub(super) commands: WindowCommands<A>,
}

/// What a headless host's builder seals besides its device and its own settings, which both
/// headless builders hold alike.
#[derive(Debug)]
pub(super) struct HeadlessSettings {
    pub(super) options: HostOptions,
    pub(super) system_scale: SystemScale,
    pub(super) refresh_millihertz: Option<NonZeroU32>,
    pub(super) preferences: SystemPreferences,
}

impl HeadlessSettings {
    pub(super) const fn new(fonts: FontScope) -> Self {
        Self {
            options: HostOptions::new(fonts),
            system_scale: SystemScale::ONE,
            refresh_millihertz: None,
            preferences: SystemPreferences::NONE,
        }
    }

    /// The first frame of a window that opens on `target`.
    pub(super) const fn opening(&self, target: TargetKey) -> FrameSpec {
        FrameSpec {
            target,
            system_scale: self.system_scale,
            refresh_millihertz: self.refresh_millihertz,
            now: Duration::ZERO,
            shown_again: false,
        }
    }
}

/// What a [`HeadlessWindow`]'s composed frame builds for and with: the target it is laid out for,
/// and the row table its gradients take rows in, a host's with no device.
#[derive(Debug)]
pub(super) struct ComposeCanvas<'a> {
    pub(super) target: TargetKey,
    pub(super) rows: &'a mut RowTable,
}

/// What a [`HeadlessWindow`]'s painted frame paints with and on: its frame is laid out for this
/// texture's key, so no frame lays out for a texture other than the one it paints.
#[derive(Debug)]
pub(super) struct HeadlessCanvas<'a> {
    pub(super) device: &'a mut HostDevice,
    pub(super) target: RenderTarget<'a>,
}

impl<A: 'static> HeadlessWindow<A> {
    /// Open the window `token` over `cpu`, presenting by `strategy` at `opens_at`
    /// ([`WindowSpec::opens_at`](crate::host::window_frames::window_spec::WindowSpec::opens_at)). A host
    /// that paints [attaches](WindowFrames::attach) its device after.
    pub(super) fn open(
        mut cpu: HostCpu,
        token: WindowToken,
        strategy: PresentStrategy,
        opens_at: Option<FrameSpec>,
        settings: &HeadlessSettings,
    ) -> Self {
        let wake = Arc::<WakeSignal>::default();
        let frames = cpu.open(token, strategy, opens_at, wake.waker());
        Self {
            cpu,
            frames,
            wake,
            system_scale: settings.system_scale,
            refresh_millihertz: settings.refresh_millihertz,
            commands: WindowCommands::default(),
        }
    }

    /// One frame of `app` at `now` that records through damage and builds no draw list, laid out
    /// for `target`.
    pub(super) fn record_frame(
        &mut self,
        app: &mut impl App<Action = A>,
        target: TargetKey,
        now: Duration,
    ) -> RecordedFrame {
        self.take_wake();
        let before = self.cpu.resources.load_epochs();
        let mut recorded = self.frames.record(self.spec(target, now), app);
        self.frames.finish_unpainted();
        self.follow_loads(before, &mut recorded);
        self.frames.drain_window_output(&mut self.commands);
        recorded
    }

    /// [`Self::record_frame`] that also builds the draw list, on the CPU, and paints nothing.
    pub(super) fn compose_frame(
        &mut self,
        app: &mut impl App<Action = A>,
        canvas: ComposeCanvas<'_>,
        now: Duration,
    ) -> RecordedFrame {
        let ComposeCanvas { target, rows } = canvas;
        let recorded = self.record_frame(app, target, now);
        if let Some(plan) = recorded.plan {
            // With no backend to count display frames, each compose is one.
            rows.advance_to(rows.frame() + 1);
            self.frames.compose(&mut self.cpu.frontend, rows, plan);
        }
        recorded
    }

    pub(super) fn paint_frame(
        &mut self,
        app: &mut impl App<Action = A>,
        canvas: HeadlessCanvas<'_>,
        now: Duration,
    ) -> RecordedFrame {
        let HeadlessCanvas { device, target } = canvas;
        self.take_wake();
        let spec = self.spec(TargetKey::of(target), now);
        let before = self.cpu.resources.load_epochs();
        let CpuFrame {
            mut recorded,
            built,
        } = self.frames.paint(self.cpu.paint_ctx(device), spec, app);
        if let Some(built) = device.to_submit(built) {
            device.backend.make_room();
            let _ = self.frames.submit(&mut device.backend, target, built);
        }
        self.follow_loads(before, &mut recorded);
        self.frames.drain_window_output(&mut self.commands);
        recorded
    }

    /// Ask for a frame where the one that ran loaded a font or an effect since `before`, as the
    /// windowed host has every window follow a load.
    fn follow_loads(&mut self, before: LoadEpochs, recorded: &mut RecordedFrame) {
        if self.cpu.resources.load_epochs() != before {
            self.frames.request_frame();
            recorded.asked = Some(FrameCause::Driven);
        }
    }

    fn take_wake(&mut self) {
        if self.wake.take() {
            self.frames.request_frame();
        }
    }

    pub(super) const fn spec(&self, target: TargetKey, now: Duration) -> FrameSpec {
        FrameSpec {
            target,
            system_scale: self.system_scale,
            refresh_millihertz: self.refresh_millihertz,
            now,
            // No window manager hides it.
            shown_again: false,
        }
    }

    /// Whether a [`Waker`](palantir_core::Waker) of the window woke it since the last frame, which
    /// the next frame takes.
    pub(super) fn is_wake_pending(&self) -> bool {
        self.wake.is_pending()
    }

    /// Block until a [`Waker`](palantir_core::Waker) of the window wakes it, for `timeout` at most,
    /// in real time; whether a wake came.
    pub(super) fn wait_for_wake(&self, timeout: Duration) -> bool {
        self.wake.wait(timeout)
    }

    /// Report `scheme` as the system's; `None` reports none.
    pub(super) fn set_system_color_scheme(&mut self, scheme: Option<ColorScheme>) {
        self.report(SystemPreferences {
            color_scheme: scheme,
            ..self.reported()
        });
    }

    pub(super) fn set_system_reductions(&mut self, reductions: Reductions) {
        self.report(SystemPreferences {
            reductions,
            ..self.reported()
        });
    }

    /// The report that moves nothing.
    const fn reported(&self) -> SystemPreferences {
        SystemPreferences {
            color_scheme: self.cpu.facts.color_scheme,
            double_click: None,
            reductions: self.cpu.facts.reductions,
        }
    }

    fn report(&mut self, preferences: SystemPreferences) {
        if let Some(facts) = self.cpu.report(preferences) {
            self.frames.note_facts(facts);
        }
    }

    /// Paint with `gpu` from now on, in place of `device`'s lost one: every GPU object is built
    /// again on it, and the UI state stays.
    pub(super) fn recover(&mut self, device: &mut HostDevice, gpu: Gpu) {
        device.reopen(gpu, &mut self.cpu);
        self.frames.attach(&device.backend);
    }

    /// Block until `device`, the one the window paints with, finished every frame submitted so far
    /// and the copies of the window's screenshots are back, also when other threads poll it.
    pub(super) fn wait_for_gpu(&self, device: &HostDevice) -> GpuWait {
        gpu::wait_until(device.gpu(), &|| self.frames.screenshots_landed())
    }
}

#[cfg(feature = "internals")]
mod internals {
    use crate::host::headless_window::HeadlessWindow;
    use palantir_core::parts::HostFacts;

    impl<A: 'static> HeadlessWindow<A> {
        /// Move the host's facts as `edit` says and tell the window, as a report does.
        pub fn edit_facts(&mut self, edit: impl FnOnce(&mut HostFacts)) {
            edit(&mut self.cpu.facts);
            self.frames.note_facts(self.cpu.facts);
        }
    }
}

#[cfg(test)]
pub(super) mod test_internals {
    use palantir_core::parts::UiParts;
    use palantir_core::{App, Commands, Frame, Window, WindowConfig, WindowToken};
    use std::vec::Drain;

    #[derive(Clone, Copy, Debug)]
    pub(crate) enum WindowAsk {
        Open(u64),
        Close(u64),
    }

    /// An app that opens and closes windows as told, and keeps what it hears of each open.
    #[derive(Debug, Default)]
    pub(crate) struct Windows {
        pub(crate) asks: Vec<WindowAsk>,
        pub(crate) heard: Vec<(u64, String)>,
    }

    impl Windows {
        pub(crate) fn config() -> WindowConfig {
            WindowConfig::new("Inspector")
        }
    }

    impl App for Windows {
        type Action = (u64, String);

        fn update(
            &mut self,
            _: &Window,
            actions: Drain<'_, Self::Action>,
            commands: &mut Commands<Self::Action>,
        ) {
            self.heard.extend(actions);
            for ask in self.asks.drain(..) {
                match ask {
                    WindowAsk::Open(token) => {
                        commands.open_window(WindowToken(token), Self::config(), move |outcome| {
                            (token, format!("{outcome:?}"))
                        });
                    }
                    WindowAsk::Close(token) => commands.close_window(WindowToken(token)),
                }
            }
        }

        fn record(&self, frame: Frame<'_, Self::Action>) {
            UiParts::of_frame(frame);
        }
    }
}
