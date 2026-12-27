//! Per-window winit state and swapchain frame orchestration.

mod applied_levels;
mod idle_run;
mod present_schedule;
mod recall;
mod system_facts;
mod visibility;

use std::mem;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Instant;

use glam::UVec2;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{Ime, WindowEvent};
use winit::window::{Window as WinitWindow, WindowId};

use crate::common::platform::PLATFORM;
use crate::common::tracy::{self, FrameSet};
use crate::display::frame_pacing;
use crate::display::system_scale::SystemScale;
use crate::gpu::device::device_floor::DeviceFloor;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::error::SurfaceStartError;
use crate::gpu::surface::surface_manager::SurfaceManager;
use crate::gpu::surface::window_surface::{Acquired, SurfaceFrame, TargetContents, WindowSurface};
use crate::gpu::wgpu_backend::WgpuBackend;
use crate::host::host_core::HostCore;
use crate::host::host_device::HostDevice;
use crate::host::realtime_clock::RealtimeClock;
use crate::host::winit::frame_clock::FrameClock;
use crate::host::winit::frame_pace::FramePace;
use crate::host::winit::frame_present::FramePresent;
use crate::host::winit::frame_summary::FrameSummary;
use crate::host::winit::input::translator::Translator;
use crate::host::winit::native_window::applied_levels::{AppliedLevels, ImeChange};
use crate::host::winit::native_window::idle_run::IdleRun;
use crate::host::winit::native_window::present_schedule::{
    AcquireOutcome, NextFrame, PresentSchedule,
};
use crate::host::winit::native_window::recall::Recall;
use crate::host::winit::native_window::system_facts::SystemFacts;
use crate::host::winit::native_window::visibility::Visibility;
use crate::host::winit::remote::remote_end::RemoteEnd;
use crate::host::winit::user_event::{Asked, QueryTask, ShotAsk};
use crate::host::winit::window_set::Paced;
use crate::host::winit::{native, platform};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::input::input_event::InputEvent;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::frame_cause::FrameCause;
use crate::ui::frame_report::{FrameActivity, RecordedFrame};
use crate::ui::host_facts::HostFacts;
use crate::ui::window_frames::WindowFrames;
use crate::ui::window_frames::frame_spec::{FrameSpec, TargetKey};
use crate::ui::window_frames::presenter::built_frame::{BuiltFrame, CpuFrame};
use crate::window::ime_area::ImeArea;
use crate::window::vsync::Vsync;
use crate::window::window_commands::WindowCommands;
use crate::window::window_place::WindowPlace;
use crate::window::window_placement::WindowPlacement;
use crate::window::window_token::WindowToken;

/// Why a window's frame runs now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrameTurn {
    /// The platform's redraw: skipped while the window is hidden, and while its
    /// [`FramePace`] holds it.
    Redraw,
    /// The platform or the app asks the window to close: always runs, as only the app can veto, and
    /// presents nothing, as a hidden window's redraw may never come and its acquire may block.
    /// Refused: a redraw asked for the request, which a Wayland compositor withholds from a covered
    /// window with a frame callback pending; a timer that runs a late redraw's frame, as eframe's,
    /// a delay and a second route
    /// (<https://github.com/emilk/egui/blob/main/crates/eframe/src/native/run.rs>).
    Close,
}

impl FrameTurn {
    /// Whether a frame runs for this in a window that is `hidden`, or `held` by its
    /// [`FramePace`].
    const fn runs(self, hidden: bool, held: bool) -> bool {
        match self {
            Self::Redraw => !hidden && !held,
            Self::Close => true,
        }
    }
}

/// The key of the texture `surface` hands a frame.
pub(super) fn target_key(surface: &WindowSurface) -> TargetKey {
    TargetKey {
        physical: surface.size(),
        format: surface.format(),
        gives_copy: surface.gives_copy(),
    }
}

#[derive(Debug)]
pub(super) struct NativeWindow<A> {
    window: Arc<WinitWindow>,
    surface: WindowSurface,
    frames: WindowFrames<A>,
    system_scale: SystemScale,
    pace: FramePace,
    /// The app asked the window to close: set as the commands drain, taken by the close frame it
    /// causes, which waits as any frame the app drives.
    close_asked: bool,
    levels: AppliedLevels,
    visibility: Visibility,
    schedule: PresentSchedule,
    frame_clock: FrameClock,
    idle_run: IdleRun,
    translator: Translator,
    clock: RealtimeClock,
    /// Origin of the input clock. Not the frame clock, which skips a hidden span: two presses
    /// either side would read as a double-click.
    input_epoch: Instant,
    frame_set: FrameSet,
    facts: SystemFacts,
    remote: RemoteEnd,
}

/// What a [`NativeWindow`] opens with: its native half, its surface and frames, its decorations'
/// scheme, and the placement and the logical content size its config asked for.
#[derive(Debug)]
pub(super) struct OpenedWindow<A> {
    pub(super) window: Arc<WinitWindow>,
    pub(super) surface: WindowSurface,
    pub(super) frames: WindowFrames<A>,
    pub(super) decorations: ColorScheme,
    pub(super) placement: WindowPlacement,
    pub(super) inner_size: Option<Size>,
}

impl<A: 'static> NativeWindow<A> {
    pub(super) fn new(opened: OpenedWindow<A>) -> Self {
        let OpenedWindow {
            window,
            surface,
            frames,
            decorations,
            placement,
            inner_size,
        } = opened;
        let system_scale = SystemScale::from_platform(window.scale_factor());
        let mut window = Self {
            window,
            surface,
            frames,
            system_scale,
            pace: FramePace::IDLE,
            close_asked: false,
            levels: AppliedLevels::new(decorations),
            visibility: Visibility::default(),
            schedule: PresentSchedule::default(),
            frame_clock: FrameClock::default(),
            idle_run: IdleRun::default(),
            translator: Translator::new(PLATFORM),
            clock: RealtimeClock::new(),
            input_epoch: Instant::now(),
            frame_set: FrameSet::claim(),
            facts: SystemFacts::new(placement, inner_size),
            remote: RemoteEnd::default(),
        };
        window.ask_frame();
        window
    }

    /// Ask for a frame of the window's own that runs the app, for a reason the frame's plan cannot
    /// read, which the other windows then follow.
    const fn ask_frame(&mut self) {
        self.frames.request_frame();
        self.pace.ask_now();
    }

    /// The app woke the window, from a thread of its own or a frame: [`Self::ask_frame`], as soon as
    /// the app may have one.
    pub(super) fn on_wake(&mut self) {
        self.frames.request_frame();
        self.pace.ask_for_app();
    }

    /// Take the host's facts, which moved, and ask for the frame that shows them, as soon as the app
    /// may have one.
    pub(super) fn note_facts(&mut self, facts: HostFacts) {
        self.frames.note_facts(facts);
        self.pace.ask_for_app();
    }

    pub(super) fn ask_shot(&mut self, ask: ShotAsk) {
        self.remote.ask_shot(&mut self.frames, ask);
        self.pace.ask_now();
    }

    /// Take `event` whole: its input goes to the frames, a wheel notch by `wheel_lines`, the lines
    /// the desktop's settings scroll it. Returns the turn it asks for, where it is a redraw or a
    /// close, which needs the host's device and the app.
    pub(super) fn on_event(
        &mut self,
        event: &WindowEvent,
        wheel_lines: Option<u16>,
    ) -> Option<FrameTurn> {
        if self.translate(event, wheel_lines) {
            self.pace.ask_now();
        }
        match event {
            WindowEvent::RedrawRequested => return Some(FrameTurn::Redraw),
            WindowEvent::CloseRequested => return Some(FrameTurn::Close),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.system_scale = SystemScale::from_platform(*scale_factor);
                self.facts.invalidate();
                self.ask_frame();
            }
            WindowEvent::Moved(_)
            | WindowEvent::CursorEntered { .. }
            | WindowEvent::Focused(true) => self.facts.invalidate(),
            WindowEvent::Resized(new) => self.resize(UVec2::new(new.width, new.height)),
            WindowEvent::Occluded(occluded) => {
                if let Some(hidden) = self.visibility.set_occluded(*occluded, Instant::now()) {
                    self.clock.skip(hidden);
                }
                if !occluded {
                    // A window moved while hidden gets no `Moved`.
                    self.facts.invalidate();
                    self.ask_frame();
                }
            }
            WindowEvent::Ime(Ime::Enabled) => self.on_ime_enabled(),
            _ => {}
        }
        None
    }

    /// Give the frames the input in `event`; whether it asks for a repaint.
    fn translate(&mut self, event: &WindowEvent, wheel_lines: Option<u16>) -> bool {
        let scale = self.translation_scale();
        // Stamped where the event arrived: the frame clock stands still between frames.
        let now = self.input_epoch.elapsed();
        let frames = &mut self.frames;
        let mut repaint_requested = false;
        let steps = || platform::wheel_steps(wheel_lines);
        self.translator.translate(event, scale, steps, |input| {
            repaint_requested |= frames.on_input(input, now).repaint_requested;
        });
        repaint_requested
    }

    /// Deliver `event`, in logical px, as [`Self::on_event`] does, then ask for a frame, so
    /// the sender sees one that ran after it.
    pub(super) fn on_sent_input(&mut self, event: InputEvent<'_>) {
        let now = self.input_epoch.elapsed();
        self.frames.on_input(event, now);
        self.remote.note_sent();
        self.pace.ask_now();
    }

    /// Run `task` with `&mut` `app` and this window's `Ui`, then ask for a frame that records, which
    /// counts the query as a sent event, so a settle after it waits for it.
    pub(super) fn on_query<T>(&mut self, app: &mut T, task: QueryTask<T>) {
        self.remote.run_query(app, &mut self.frames, task);
        self.pace.ask_now();
    }

    /// Lose `gpu`, the host's device, then ask for a frame, whose draw opens a new one. The frame
    /// counts the loss as a sent event.
    pub(super) fn on_lose_device(&mut self, gpu: &Gpu, asked: Asked<()>) {
        self.remote.run_lose_device(gpu, asked);
        self.pace.ask_now();
    }

    /// The scale an event's position is divided by: the one the current cascade was laid out at.
    /// The live scale would misplace a click queued before a user-scale write lands.
    fn translation_scale(&self) -> f32 {
        self.frames
            .window()
            .arranged_scale()
            .unwrap_or_else(|| self.effective_scale())
    }

    /// Physical pixels per logical pixel as the app sees them (platform times app), the
    /// app's as its last record said it.
    const fn effective_scale(&self) -> f32 {
        self.frames
            .window()
            .settings()
            .user_scale
            .applied_to(self.system_scale)
    }

    /// The scheme the window shows.
    pub(super) fn scheme(&self) -> ColorScheme {
        self.frames.ui().color_scheme()
    }

    pub(super) fn id(&self) -> WindowId {
        self.window.id()
    }

    pub(super) const fn token(&self) -> WindowToken {
        self.frames.window().token()
    }

    /// What the window recorded last.
    pub(super) const fn ui(&self) -> &Ui<A> {
        self.frames.ui()
    }

    /// Have the window run a close frame, as its app asked, once it may run a frame the app drives.
    pub(super) const fn ask_close(&mut self) {
        self.close_asked = true;
    }

    /// Whether a close frame the app asked for may run at `now`, spending the ask where it may.
    pub(super) fn take_asked_close(&mut self, now: Instant) -> bool {
        self.pace.app_waits_until(now).is_none() && mem::take(&mut self.close_asked)
    }

    /// When a close frame the app asked for may run, where it waits past `now`.
    pub(super) fn asked_close_at(&self, now: Instant) -> Option<Instant> {
        self.close_asked
            .then(|| self.pace.app_waits_until(now))
            .flatten()
    }

    /// The content is now `inner` physical px, and whether the window is maximized may have changed
    /// too. Zero is a minimize, which Windows reports so and with no `Occluded`. [`Self::frame`]
    /// rebuilds the swapchain: a paint here would block in a FIFO acquire and lag a live resize on
    /// Wayland.
    fn resize(&mut self, inner: UVec2) {
        let minimized = inner.x == 0 || inner.y == 0;
        let restored = self.visibility.is_minimized() && !minimized;
        if let Some(hidden) = self.visibility.set_minimized(minimized, Instant::now()) {
            self.clock.skip(hidden);
        }
        if minimized {
            return;
        }
        self.facts.note_resized();
        if self.surface.resize(inner) || restored {
            self.ask_frame();
        }
    }

    pub(super) const fn is_hidden(&self) -> bool {
        self.visibility.is_hidden()
    }

    /// Give back what the window's render stream can.
    pub(super) fn purge(&mut self) {
        self.frames.purge();
    }

    pub(super) const fn is_surface_lost(&self) -> bool {
        self.surface.is_lost()
    }

    /// Make the window a new surface. On a failure it keeps a lost one and retries after a pause.
    pub(super) fn renew_surface(&mut self, surfaces: &SurfaceManager) {
        if let Err(error) = surfaces.renew(&self.window, &mut self.surface) {
            log::error!(
                "window {:?}'s surface not made again: {error}",
                self.token(),
            );
        }
    }

    /// Make the window a new surface and open the device that presents to it, in place of a lost one
    /// ([`SurfaceManager::reopen`]).
    pub(super) fn reopen_surface(
        &mut self,
        surfaces: &mut SurfaceManager,
        floor: DeviceFloor,
    ) -> Result<Option<Gpu>, SurfaceStartError> {
        surfaces.reopen(&self.window, &mut self.surface, floor)
    }

    /// Paint on `backend`'s device from now on.
    pub(super) fn attach(&mut self, backend: &WgpuBackend) {
        self.frames.attach(backend);
    }

    /// Tear the window down: its render stream retires before its frames drop, and its surface goes
    /// before the native window, whose last share this must hold. A share held elsewhere keeps the
    /// window on screen past its close; on Wayland its toplevel goes only with the last one.
    pub(super) fn close(self, backend: &mut WgpuBackend) {
        let Self {
            window,
            surface,
            frames,
            ..
        } = self;
        frames.close(backend);
        drop(surface);
        debug_assert_eq!(
            Arc::strong_count(&window),
            1,
            "a closed window's native window is shared past its close"
        );
    }

    /// Run one application/UI frame for `turn`, present it unless the turn is a close request's,
    /// then drain window-host output into `commands`. Stores the schedule on [`Self::pace`]. Returns
    /// the frame's [`RanFrame`], or `None` for a turn [skipped](FrameTurn::runs).
    pub(super) fn frame<T: App<Action = A>>(
        &mut self,
        turn: FrameTurn,
        core: &mut HostCore,
        app: &mut T,
        commands: &mut WindowCommands,
    ) -> Option<RanFrame> {
        tracy::zone!("NativeWindow::frame");

        if turn == FrameTurn::Redraw {
            self.pace.redraw_asked = false;
        }
        let held = self.pace.is_held(Instant::now());
        let runs = turn.runs(self.visibility.is_hidden(), held);
        // A redraw the platform asks for inside the hold, as an expose or a live resize does: the
        // frame it owes runs at its end.
        if held && !runs {
            self.pace.ask_now();
            return None;
        }

        let facts = self.facts.read(
            &*self.window,
            self.surface.wanted(),
            self.system_scale,
            self.visibility.is_minimized(),
        );
        self.frames.note_place(WindowPlace {
            placement: facts.placement,
            restored_size: facts.restored_size,
        });
        // `finish` is outside the occlusion branch, so every frame reaches the drain.
        if turn == FrameTurn::Close {
            self.frames.request_close();
        }

        let ran = if runs {
            // Before the record, which reads whether the target still holds the last frame.
            if self.surface.prepare(core.device.gpu()) == TargetContents::Gone {
                self.frames.invalidate_target_contents();
            }
            // One reading, after the rebuild above, which can wait on the device. The close-request
            // frame runs while hidden, and showing again skips the hidden span assuming no frame ran
            // in it: the span starts again at this frame's own stamp, or a vetoed close lets the
            // skip move the origin past the stamp and the frame clock goes backwards.
            let now = Instant::now();
            self.visibility.restart(now);
            let spec = FrameSpec {
                target: target_key(&self.surface),
                system_scale: self.system_scale,
                refresh_millihertz: facts.refresh_millihertz,
                now: self.clock.at(now),
                shown_again: self.visibility.take_shown_again(),
            };
            let loops = core.cpu.facts.loop_policy;
            let HostCore { cpu, device } = core;
            let frame = self.frames.paint(cpu.paint_ctx(device), spec, app);
            let RecordedFrame {
                leads, activity, ..
            } = frame.recorded;
            let summary = self.remote.after_frame(&self.frames, &frame.recorded);
            self.idle_run.note(activity, spec.now, loops);
            let slack = frame_pacing::reduced_frame_slack(facts.refresh_millihertz);
            self.pace.earliest_redraw_at = frame
                .recorded
                .earliest_repaint_at
                .and_then(|slot| self.clock.deadline(slot.saturating_sub(slack)));
            let started = FrameStart {
                at: now,
                refresh_millihertz: facts.refresh_millihertz,
            };
            self.present(turn, device, frame, started);
            Some(RanFrame {
                summary,
                effect: FrameEffect {
                    leads,
                    changed: activity == FrameActivity::Changed,
                },
            })
        } else {
            self.pace.rest();
            None
        };

        self.finish(commands);
        // This window's own frame set, not the main one (`WinitRuntime::draw` owns it), which
        // Tracy would report slices of as whole frames. Marked past every exit.
        self.frame_set.mark();
        ran
    }

    /// Present `frame` unless `turn` is a close request's, and settle [`Self::pace`] on what came of
    /// it.
    fn present(
        &mut self,
        turn: FrameTurn,
        device: &mut HostDevice,
        frame: CpuFrame<'_>,
        started: FrameStart,
    ) {
        let CpuFrame { recorded, built } = frame;
        let outcome = match (device.to_submit(built), turn) {
            (None, _) => AcquireOutcome::Skipped,
            (Some(built), FrameTurn::Redraw) => self.acquire_and_present(device, built),
            (Some(_), FrameTurn::Close) => AcquireOutcome::Withheld,
        };
        let decision = self.schedule.after(outcome);
        if decision.rebuild {
            self.surface.mark_stale();
        }
        if let Some(delay) = decision.retry_after {
            self.pace.hold_until(Instant::now() + delay);
        }
        let refresh_at = self.frame_clock.tick(
            started.at,
            outcome.frame(),
            self.surface.vsync(),
            started.refresh_millihertz,
        );
        let asked = match decision.next {
            NextFrame::Asked if recorded.repaint_requested() => FramePresent::Immediate,
            NextFrame::Asked => recorded
                .repaint_at
                .and_then(|due| self.clock.deadline(due))
                .map_or(FramePresent::Idle, FramePresent::At),
            NextFrame::Retry | NextFrame::Idle => FramePresent::Idle,
        };
        self.pace.settle(asked, refresh_at);
        if decision.next == NextFrame::Retry {
            self.pace.ask_now();
        }
    }

    /// Acquire the swapchain image and, if it came, draw `built` into it and present.
    fn acquire_and_present(
        &mut self,
        device: &mut HostDevice,
        built: BuiltFrame<'_>,
    ) -> AcquireOutcome {
        match self.surface.acquire() {
            Acquired::Ready(frame) => {
                self.submit_and_present(device, frame, built);
                AcquireOutcome::Presented
            }
            Acquired::Suboptimal(frame) => {
                self.submit_and_present(device, frame, built);
                AcquireOutcome::Suboptimal(self.surface.size())
            }
            Acquired::Outdated => AcquireOutcome::Outdated(self.surface.size()),
            Acquired::Lost => {
                log::warn!("surface acquire: lost");
                AcquireOutcome::Lost
            }
            Acquired::Timeout => {
                log::warn!("surface acquire: timeout");
                AcquireOutcome::Timeout
            }
            Acquired::Validation => {
                log::warn!("surface acquire: validation");
                AcquireOutcome::Validation
            }
            Acquired::Unconfigured => {
                log::warn!("surface acquire: no swapchain built");
                AcquireOutcome::Validation
            }
            Acquired::Occluded => AcquireOutcome::Occluded,
        }
    }

    fn submit_and_present(
        &mut self,
        device: &mut HostDevice,
        frame: SurfaceFrame,
        built: BuiltFrame<'_>,
    ) {
        let damage = self
            .frames
            .submit(&mut device.backend, frame.target(), built);
        self.window.pre_present_notify();
        frame.present(device.gpu(), &damage);
    }

    /// Settle what the frame produced: drain the recorder's window commands (an un-vetoed close
    /// request becomes this window's close command), push the cursor, IME area and decorations'
    /// scheme, and apply a vsync change. A window the app keeps open against a close request comes
    /// before the person ([`Recall`]).
    fn finish(&mut self, commands: &mut WindowCommands) {
        let kept_open = self.frames.drain_window_output(commands);
        let cursor = self.frames.ui().cursor();
        if self.levels.set_cursor(cursor) {
            self.window.set_cursor(native::cursor(cursor));
        }
        self.set_vsync(self.frames.window().settings().vsync);
        self.set_ime_area(self.frames.ui().placed_ime_area());
        let color_scheme = self.frames.ui().color_scheme();
        if self.levels.set_color_scheme(color_scheme) {
            self.window
                .set_theme(Some(native::color_scheme(color_scheme)));
        }
        if kept_open {
            Recall::run(&self.window);
        }
    }

    /// Turn the platform's input method on beside `area`'s caret (logical px), or off for `None`;
    /// only on a change. A composition ends with its owner: what a widget left behind must not
    /// land in the next one.
    fn set_ime_area(&mut self, area: Option<ImeArea>) {
        let scale = self.translation_scale();
        let Some(change) = self.levels.set_ime_area(area, scale) else {
            return;
        };
        if matches!(change, ImeChange::Restart(_) | ImeChange::Disable) {
            platform::discard_composition(&self.window);
            self.window.set_ime_allowed(false);
        }
        let area = match change {
            ImeChange::Disable => return,
            ImeChange::Enable(rect) | ImeChange::Restart(rect) => {
                self.window.set_ime_allowed(true);
                rect
            }
            ImeChange::Move(rect) => rect,
        };
        self.place_ime(area);
    }

    /// The input method is on in this window, which may have forgotten the area: send it again, as
    /// winit's doc of [`Ime::Enabled`] asks. On Wayland each entry of
    /// the keyboard enables it anew.
    fn on_ime_enabled(&self) {
        if let Some(area) = self.levels.ime_area() {
            self.place_ime(area);
        }
    }

    fn place_ime(&self, area: Rect) {
        self.window.set_ime_cursor_area(
            PhysicalPosition::new(f64::from(area.min.x), f64::from(area.min.y)),
            PhysicalSize::new(f64::from(area.size.w), f64::from(area.size.h)),
        );
    }

    /// Point the swapchain at `vsync` if not already paced that way; the next frame's
    /// [`WindowSurface::prepare`] rebuilds it. The repaint is forced as an idle window schedules
    /// no next frame.
    fn set_vsync(&mut self, vsync: Vsync) {
        if self.surface.set_vsync(vsync) {
            self.pace.ask_for_app();
        }
    }
}

impl<A: 'static> Paced for NativeWindow<A> {
    fn pace(&self) -> FramePace {
        self.pace
    }

    fn pace_mut(&mut self) -> &mut FramePace {
        &mut self.pace
    }

    fn follow(&mut self, cause: FrameCause) {
        self.frames.request_follow(cause);
        self.pace.ask_for_app();
    }

    fn note_change_elsewhere(&mut self) {
        self.idle_run.end();
    }

    fn request_redraw(&self) {
        self.window.request_redraw();
    }
}

/// When a frame started, and the rate of the display it is for.
#[derive(Clone, Copy, Debug)]
struct FrameStart {
    at: Instant,
    refresh_millihertz: Option<NonZeroU32>,
}

/// A frame a window ran: its summary, and what the other windows learn of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct RanFrame {
    pub(super) summary: FrameSummary,
    pub(super) effect: FrameEffect,
}

/// What a window's frame is to the other windows; the default is a skipped one's.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct FrameEffect {
    /// [`RecordedFrame::leads`].
    pub(super) leads: Option<FrameCause>,
    /// The app did something with it, so a window that asks for frames alone is no idle loop: they
    /// may be what this one follows.
    pub(super) changed: bool,
}

#[cfg(test)]
mod tests;
