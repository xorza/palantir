//! [`WinitRuntime`]: the running windowed host.

use std::fmt;
use std::mem;
use std::time::{Duration, Instant};

use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window as WinitWindow, WindowId};

use crate::host::host_core::HostCore;
use crate::host::window_frames::WindowFrames;
use crate::host::window_frames::frame_spec::FrameSpec;
use crate::host::window_frames::presenter::present_strategy::PresentStrategy;
use crate::host::winit::error::WinitHostError;
use crate::host::winit::handle::HostHandle;
use crate::host::winit::loop_next::LoopNext;
use crate::host::winit::native::CreatedWindow;
use crate::host::winit::native_window::{self, FrameTurn, NativeWindow, OpenedWindow};
use crate::host::winit::quit_answer::QuitAnswer;
use crate::host::winit::recovery_backoff::RecoveryBackoff;
use crate::host::winit::system_follow::SystemFollow;
use crate::host::winit::system_report::{SystemReport, WatchEvent};
use crate::host::winit::user_event::{CountedEvent, UserEvent};
use crate::host::winit::window_set::{WindowSet, WindowSlot};
use crate::host::winit::{Bootstrap, native};
use palantir_core::parts::{
    FontScan, LoadEpochs, WindowCommands, WindowOp, WindowPlace, Worker, assets, system_scale,
    tracy,
};
use palantir_core::{App, ColorScheme, OpenWindowError, WindowConfig, WindowToken};
use palantir_render::parts::{
    AheadBuilds, DeviceFloor, FirstWindow, SurfaceManager, SurfaceStartError, SurfaceStartup,
    WindowSurface,
};

/// The most frames one event runs to settle the focus: one reads what the person did before it, one
/// has the app answer it, and one records the field that took the focus.
const FOCUS_FRAMES_MAX: u32 = 3;

pub(super) struct WinitRuntime<T: App + 'static> {
    app: T,
    surfaces: SurfaceManager,
    core: HostCore,
    windows: WindowSet<NativeWindow<T::Action>>,
    pending_commands: WindowCommands<T::Action>,
    recovery: RecoveryBackoff,
    /// The font and effect loads every window has followed.
    loads: LoadEpochs,
    /// The handle each window's [`Waker`](palantir_core::Waker) asks for its frames through, with the
    /// log each window writes its frames to.
    handle: HostHandle<T>,
    /// Follows the system while the host runs. It drops after the app: the end of a session that
    /// the app agreed to waits for this drop, and so for what the app's `Drop` saves.
    system: SystemFollow,
    /// What the host does ahead of its need. Last, so the end of a session does not wait for the
    /// job that runs.
    worker: Worker,
}

impl<T: App + 'static> fmt::Debug for WinitRuntime<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WinitRuntime")
            .field("surfaces", &self.surfaces)
            .field("core", &self.core)
            .field("windows", &self.windows.len())
            .finish_non_exhaustive()
    }
}

impl<T: App + 'static> WinitRuntime<T> {
    pub(super) fn new(
        event_loop: &ActiveEventLoop,
        bootstrap: &mut Bootstrap<T>,
        handle: HostHandle<T>,
    ) -> Result<Self, WinitHostError> {
        let token = bootstrap.token;
        let config = &bootstrap.config;
        let options = &config.options;
        let worker = Worker::new("palantir-worker");
        let scan = options
            .shaper
            .is_none()
            .then(|| FontScan::start(&worker, options.fonts));
        // Read while the font scan runs, so the first window opens in the system's scheme.
        let events = handle.clone();
        let (system, facts) = SystemFollow::start(options.facts, move |event| {
            events.send(UserEvent::Watch(event)).ok();
        });
        let decorations = facts.color_scheme.unwrap_or(ColorScheme::FALLBACK);
        let CreatedWindow { window, placement } =
            native::create_window(event_loop, token, &config.window, decorations)?;
        let SurfaceStartup {
            surfaces,
            gpu,
            first_surface,
        } = SurfaceManager::start(
            FirstWindow {
                display: event_loop.owned_display_handle(),
                window: &window,
                size: native::physical_size(&window),
            },
            config.gpu_config(),
        )
        .map_err(|error| match error {
            SurfaceStartError::Gpu { source } => WinitHostError::Gpu { source },
            SurfaceStartError::Surface { source } => WinitHostError::Surface { token, source },
        })?;
        let shaper =
            options.shaper_or_else(|| scan.expect("a scan runs when no shaper is set").join());
        let mut core = HostCore::new(gpu, options, shaper, AheadBuilds::OnWorker);
        // Ahead of the first window, which opens with them.
        let _ = core.cpu.set_facts(facts);
        let inner_size = config.window.inner_size;
        let place = WindowPlace {
            placement,
            restored_size: inner_size,
        };
        // Ahead of the app's factory, which can hand a handle to a thread that reads the window.
        let remote = handle.open_remote_end(token);
        let frames = Self::open_frames(
            &mut core,
            &handle,
            token,
            opening_spec(&window, &first_surface),
            place,
        );
        let own_handle = handle.clone();
        let app = bootstrap.create_app(assets::new(core.cpu.resources.clone()), handle)?;

        let loads = core.cpu.resources.load_epochs();
        let mut windows = WindowSet::default();
        windows.push(NativeWindow::new(OpenedWindow {
            window,
            surface: first_surface,
            frames,
            decorations,
            placement,
            inner_size,
            remote,
        }));
        let runtime = Self {
            app,
            surfaces,
            core,
            windows,
            pending_commands: WindowCommands::default(),
            recovery: RecoveryBackoff::default(),
            loads,
            handle: own_handle,
            system,
            worker,
        };
        Ok(runtime)
    }

    /// The frames of the window `token`, which opens now at `opens_at` in `place`.
    fn open_frames(
        core: &mut HostCore,
        handle: &HostHandle<T>,
        token: WindowToken,
        opens_at: FrameSpec,
        place: WindowPlace,
    ) -> WindowFrames<T::Action> {
        let waker = handle.waker(token);
        let strategy = PresentStrategy::DirectAdaptive;
        let mut frames = core.cpu.open(token, strategy, Some(opens_at), waker);
        frames.attach(&core.device.backend);
        frames.note_place(place);
        frames
    }

    /// Take what a handle or the watch of the system sent. What names a window that is gone is
    /// dropped, as [`UserEvent`] says of each.
    ///
    /// # Errors
    ///
    /// [`Self::draw`]'s, as the system asks the app to quit.
    pub(super) fn on_user_event(&mut self, event: UserEvent<T>) -> Result<(), WinitHostError> {
        match event {
            UserEvent::Repaint(token, latch) => {
                latch.lower();
                if let Some(win) = self.windows.by_token(token) {
                    win.on_wake();
                }
            }
            UserEvent::Counted(token, number, event) => {
                if let Some(win) = self.windows.by_token(token) {
                    match event {
                        CountedEvent::Input(event) => win.on_sent_input(event.as_event()),
                        CountedEvent::Query(task) => win.on_query(&mut self.app, task),
                        CountedEvent::LoseDevice(asked) => {
                            win.on_lose_device(self.core.device.gpu(), asked);
                        }
                    }
                    win.note_sent(number);
                }
            }
            UserEvent::Read(token, task) => {
                if let Some(win) = self.windows.by_token(token) {
                    task(&self.app, win.shown());
                }
            }
            UserEvent::Shot(token, ask) => {
                if let Some(win) = self.windows.by_token(token) {
                    win.ask_shot(ask);
                }
            }
            UserEvent::RunOnMain(task) => {
                task(&mut self.app);
                self.windows.follow_all();
            }
            UserEvent::Watch(WatchEvent::Settings(report)) => self.apply_system_report(report),
            UserEvent::Watch(WatchEvent::LowMemory) => self.purge(),
            UserEvent::Watch(WatchEvent::QuitAsked(reply)) => {
                reply.give(self.request_close_all()?);
            }
            UserEvent::Quit => self.close_all_windows(),
        }
        self.wake_due(Instant::now());
        Ok(())
    }

    /// Hand `event` to its window, run the frame it asks for, and log whether the window shows.
    ///
    /// # Errors
    ///
    /// [`Self::draw`]'s.
    pub(super) fn on_window_event(
        &mut self,
        id: WindowId,
        event: &WindowEvent,
    ) -> Result<(), WinitHostError> {
        let Some(slot) = self.windows.slot_of_id(id) else {
            return Ok(());
        };
        let wheel_lines = self.system.wheel_lines();
        let win = self.windows.at(slot);
        let was_hidden = win.is_hidden();
        match win.on_event(event, wheel_lines) {
            Some(FrameTurn::Input) => self.settle_focus(slot)?,
            Some(turn) => self.draw(slot, turn)?,
            None => {}
        }
        let win = self.windows.at(slot);
        if win.is_hidden() != was_hidden {
            win.log_visibility();
        }
        self.wake_due(Instant::now());
        Ok(())
    }

    /// Run the frames that settle where the focus of the window at `slot` goes, so the input method
    /// stands by the right field before the system takes its next key.
    ///
    /// # Errors
    ///
    /// [`Self::draw`]'s.
    fn settle_focus(&mut self, slot: WindowSlot) -> Result<(), WinitHostError> {
        for _ in 0..FOCUS_FRAMES_MAX {
            self.draw(slot, FrameTurn::Input)?;
            if !self.windows.at(slot).focus_is_moving() {
                break;
            }
        }
        Ok(())
    }

    /// Adopt the system's settings as one of their sources reports a change, and tell every window
    /// where one moved.
    fn apply_system_report(&mut self, report: SystemReport) {
        let facts = self.system.take(report, self.core.cpu.facts());
        if let Some(facts) = self.core.cpu.set_facts(facts) {
            for win in &mut self.windows {
                win.note_facts(facts);
            }
        }
    }

    /// Give back what the device's caches and each window's stream can, as the system warns of low
    /// memory.
    fn purge(&mut self) {
        self.core.device.backend.purge_atlases();
        for win in &mut self.windows {
            win.purge();
        }
    }

    /// Run one window's frame for `turn`, draining its commands into the pending queue. A lost
    /// device is replaced first ([`Self::recover`]). While none holds, a frame that runs paints
    /// nothing, so a close request and its veto still run.
    ///
    /// # Errors
    ///
    /// [`Self::recover`]'s.
    fn draw(&mut self, slot: WindowSlot, turn: FrameTurn) -> Result<(), WinitHostError> {
        if self.core.device.gpu().is_lost() {
            self.recover()?;
        }
        let single_window = self.windows.len() == 1;
        let ran = self.windows.run(slot, |win| {
            let commands = &mut self.pending_commands;
            win.frame(turn, &mut self.core, &mut self.app, commands)
        });
        // Ahead of the log, so a remote does not read a window as settled that a load of its own
        // frame runs again.
        self.repaint_on_shared_change();
        let win = self.windows.at(slot);
        if ran {
            win.log_frame(&self.pending_commands);
        }
        if self.core.device.gpu().is_lost() {
            // Lost before the frame or found by its submit or present: every window shows its last
            // frame, which no wake of its own replaces.
            self.wake_for_recovery();
        } else {
            if win.is_surface_lost() {
                win.renew_surface(&self.surfaces);
            }
            let effects = self.core.cpu.resources.effects();
            self.core.device.backend.build_ahead(effects, &self.worker);
        }
        if single_window {
            tracy::mark_main_frame();
        }
        Ok(())
    }

    /// Attach a new device, unless a failed attempt still backs off; on success every window
    /// paints whole. A device lost again as it was attached counts as a failed attempt, and so does
    /// a CPU one before the last attempt ([`RecoveryBackoff::floor`]).
    ///
    /// # Errors
    ///
    /// As many devices as [`RecoveryBackoff`] allows a span were attached inside it, or attempts
    /// failed for its whole window.
    fn recover(&mut self) -> Result<(), WinitHostError> {
        let now = Instant::now();
        if self.recovery.wait_left(now).is_some() {
            return Ok(());
        }
        if self.recovery.keeps_losing(now) {
            return Err(WinitHostError::DeviceKeptLost);
        }
        let failure = match self.attach_new_device(self.recovery.floor(now)) {
            Ok(true) => {
                self.recovery.note_attached(now);
                if !self.core.device.gpu().is_lost() {
                    log::info!("graphics device lost: a new one is attached");
                    self.recovery.succeeded();
                    self.windows.follow_all();
                    return Ok(());
                }
                WinitHostError::DeviceKeptLost
            }
            Ok(false) => {
                log::warn!("no graphics device but the CPU's yet");
                self.recovery.failed(now);
                return Ok(());
            }
            Err(error) => error,
        };
        if self.recovery.exhausted(now) {
            return Err(failure);
        }
        log::warn!("no new graphics device holds yet: {failure}");
        self.recovery.failed(now);
        Ok(())
    }

    /// Hold every window until the next recovery attempt may run.
    fn wake_for_recovery(&mut self) {
        let now = Instant::now();
        self.windows
            .hold_until(now + self.recovery.wait_left(now).unwrap_or_default());
    }

    /// Attach a new device in place of the lost one, through the steps startup took: the first
    /// window's new surface picks the adapter ([`SurfaceManager::reopen`]), the host core builds
    /// its device half on it, and every other window gets a new surface. `false` where the machine
    /// offers only devices under `floor`.
    fn attach_new_device(&mut self, floor: DeviceFloor) -> Result<bool, WinitHostError> {
        let first = self.windows.iter_mut().next().expect("a window draws");
        let token = first.token();
        let gpu = first
            .reopen_surface(&mut self.surfaces, floor)
            .map_err(|error| match error {
                SurfaceStartError::Gpu { source } => WinitHostError::DeviceLost { source },
                SurfaceStartError::Surface { source } => WinitHostError::Surface { token, source },
            })?;
        let Some(gpu) = gpu else {
            return Ok(false);
        };
        self.core.device.reopen(gpu, &mut self.core.cpu);
        for win in &mut self.windows {
            win.attach(&self.core.device.backend);
        }
        for win in self.windows.iter_mut().skip(1) {
            win.renew_surface(&self.surfaces);
        }
        Ok(true)
    }

    /// Apply every window's queued commands in order, and tell the window that asked for each open
    /// what came of it, where it still stands.
    fn drain_window_requests(&mut self, event_loop: &ActiveEventLoop) {
        // Taken out so the creates below can borrow `self`; put back to keep the buffer.
        let mut commands = mem::take(&mut self.pending_commands);
        for op in commands.drain() {
            let (ask, outcome) = match op {
                WindowOp::Close(token) => {
                    self.close_window(token);
                    continue;
                }
                WindowOp::Withdrawn(ask) => (ask, Err(OpenWindowError::Withdrawn)),
                WindowOp::Open(ask) => {
                    let outcome = self.spawn_window(event_loop, ask.token, &ask.config);
                    (ask, outcome)
                }
            };
            if let Some(win) = self.windows.by_token(ask.from) {
                win.answer((ask.map)(outcome));
            }
        }
        self.pending_commands = commands;
    }

    /// Where the device is lost, run the frame of each window due at `now`, which recovers it;
    /// whether one ran. The host draws these itself: a frame that found the loss as it was submitted
    /// or presented commits nothing to a Wayland surface, and winit gives no redraw until the frame
    /// callback of that commit comes.
    ///
    /// # Errors
    ///
    /// [`Self::draw`]'s.
    fn draw_due_on_lost_device(&mut self, now: Instant) -> Result<bool, WinitHostError> {
        if !self.core.device.gpu().is_lost() {
            return Ok(false);
        }
        let mut ran = false;
        for slot in self.windows.slots() {
            if self.windows.is_due(slot, now) {
                self.draw(slot, FrameTurn::Redraw)?;
                ran = true;
            }
        }
        Ok(ran)
    }

    /// Ask every window to close, each through its own frame, where the app may veto it. A window
    /// that does not closes as its commands drain. The app quits where those commands leave no
    /// window.
    ///
    /// # Errors
    ///
    /// [`Self::draw`]'s.
    fn request_close_all(&mut self) -> Result<QuitAnswer, WinitHostError> {
        for slot in self.windows.slots() {
            self.draw(slot, FrameTurn::Close)?;
        }
        let open = self.windows.iter().map(NativeWindow::token);
        Ok(if self.pending_commands.leave_none(open) {
            QuitAnswer::Quits
        } else {
            QuitAnswer::KeepsOpen
        })
    }

    /// Close every window, unasked.
    pub(super) fn close_all_windows(&mut self) {
        while let Some(win) = self.windows.pop() {
            win.close(&mut self.core.device.backend);
        }
    }

    /// What the loop does at `now`, once the windows' requests are applied and a shared change has
    /// asked its frames.
    ///
    /// # Errors
    ///
    /// [`Self::draw`]'s, of a window that recovers a lost device.
    pub(super) fn next(
        &mut self,
        event_loop: &ActiveEventLoop,
        now: Instant,
    ) -> Result<LoopNext, WinitHostError> {
        if self.windows.is_empty() {
            return Ok(LoopNext::Exit);
        }
        self.drain_window_requests(event_loop);
        // One more turn, so winit processes the dropped Wayland windows before the loop exits: the
        // final `run_on_demand` round trip then clears them before app teardown.
        if self.windows.is_empty() {
            return Ok(LoopNext::Again);
        }
        if self.draw_due_on_lost_device(now)? {
            return Ok(LoopNext::Again);
        }
        self.repaint_on_shared_change();
        Ok(self
            .windows
            .wake(now)
            .map_or(LoopNext::Wait, LoopNext::Until))
    }

    /// Ask a redraw of every window due at `now`, at the end of each event: Windows runs a loop of
    /// its own while a title bar is held or a window is dragged, and `about_to_wait` does not run
    /// inside it. A deadline with no event before it still waits there. Refused: a timer of the
    /// host's own, for that case alone.
    fn wake_due(&mut self, now: Instant) {
        self.windows.wake_unasked(now);
    }

    /// Have every window follow a font or an effect loaded since the last call: in a window's frame,
    /// whose end calls this, as `about_to_wait` does not run while Windows drags a window, or outside
    /// every frame.
    fn repaint_on_shared_change(&mut self) {
        let loads = self.core.cpu.resources.load_epochs();
        if mem::replace(&mut self.loads, loads) != loads {
            self.windows.follow_all();
        }
    }

    fn spawn_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        token: WindowToken,
        config: &WindowConfig,
    ) -> Result<(), OpenWindowError> {
        if self.windows.slot_of_token(token).is_some() {
            return Err(OpenWindowError::AlreadyOpen);
        }
        // The scheme of a window that shows: a new one says its own in its first record.
        let decorations = self
            .windows
            .iter()
            .next()
            .map_or(ColorScheme::FALLBACK, NativeWindow::scheme);
        let CreatedWindow { window, placement } =
            native::create_window(event_loop, token, config, decorations).map_err(refused)?;
        let surface = self
            .surfaces
            .make_surface(&window, native::physical_size(&window))
            .map_err(|source| refused(WinitHostError::Surface { token, source }))?;
        let place = WindowPlace {
            placement,
            restored_size: config.inner_size,
        };
        let remote = self.handle.open_remote_end(token);
        let frames = Self::open_frames(
            &mut self.core,
            &self.handle,
            token,
            opening_spec(&window, &surface),
            place,
        );
        self.windows.push(NativeWindow::new(OpenedWindow {
            window,
            surface,
            frames,
            decorations,
            placement,
            inner_size: config.inner_size,
            remote,
        }));
        Ok(())
    }

    fn close_window(&mut self, token: WindowToken) {
        if let Some(win) = self.windows.take(token) {
            win.close(&mut self.core.device.backend);
        }
    }
}

fn refused(error: WinitHostError) -> OpenWindowError {
    OpenWindowError::Refused {
        source: error.into(),
    }
}

/// The first frame of a window that opens as `window` on `surface`. No refresh rate: Wayland names
/// a window's monitor only once it shows.
fn opening_spec(window: &WinitWindow, surface: &WindowSurface) -> FrameSpec {
    FrameSpec {
        target: native_window::target_key(surface),
        system_scale: system_scale::from_platform(window.scale_factor()),
        refresh_millihertz: None,
        now: Duration::ZERO,
        shown_again: false,
    }
}
