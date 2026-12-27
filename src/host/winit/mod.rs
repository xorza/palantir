//! `WinitHost`: the winit [`ApplicationHandler`] glue around a [`WinitRuntime`], with its
//! lifecycle encoded by [`HostPhase`].
//!
//! This file owns only what winit's lifecycle dictates: deferred construction (winit hands out
//! `&ActiveEventLoop` only inside callbacks) and event dispatch. Shared host work lives in
//! [`runtime`]; winit types are converted in [`native`] and [`input`].
//!
//! The app implements [`App`]: [`App::record`] may replay for warmup or relayout, and
//! [`Recorder::record_pass`](crate::widget::Recorder::record_pass) tells the passes apart. The closure given to
//! [`WinitHostBuilder::build`] makes the app once the first window is open, with the
//! [`Assets`] it loads through and a [`HostHandle`].
//!
//! Usage:
//!
//! ```no_run
//! # use std::convert::Infallible;
//! # use palantir::{Assets, Frame, LoadedTheme, Metrics, Palette, Theme};
//! # use palantir::{WindowSettings, WindowToken, WinitHost, WinitHostError};
//! # fn demo() -> Result<(), WinitHostError> {
//! struct MyApp {
//!     // Loads fonts, images and effects for as long as the app runs.
//!     assets: Assets,
//!     theme: LoadedTheme,
//! }
//! impl palantir::App for MyApp {
//!     type Action = Infallible;
//!
//!     fn record(&mut self, frame: Frame<'_, Infallible>) {
//!         let ui = frame.begin(WindowSettings {
//!             dark: self.theme.clone(),
//!             ..WindowSettings::default()
//!         });
//!         // build ui
//!     }
//! }
//! WinitHost::builder(WindowToken(0))
//!     .title("title")
//!     .build(|mut assets, _handle| {
//!         let theme = Theme::from_parts(&Palette::DARK, &Metrics::DEFAULT);
//!         let theme = assets.load_theme(theme).expect("it names no effect of the app's");
//!         MyApp { assets, theme }
//!     })?
//!     .run()
//! # }
//! ```

mod config;
pub(crate) mod error;
mod frame_clock;
mod frame_log;
mod frame_pace;
mod frame_present;
mod frame_summary;
pub(crate) mod handle;
mod input;
mod loop_next;
mod native;
mod native_window;
mod owned_input_event;
#[cfg_attr(target_os = "macos", path = "platform/macos.rs")]
#[cfg_attr(target_os = "windows", path = "platform/windows.rs")]
#[cfg_attr(
    any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
    ),
    path = "platform/linux.rs"
)]
#[cfg_attr(
    not(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
    )),
    path = "platform/other.rs"
)]
mod platform;
mod quit_answer;
mod recovery_backoff;
pub(crate) mod remote;
mod runtime;
mod system_follow;
mod system_report;
mod user_event;
mod wake_latch;
mod window_set;
pub(crate) mod winit_host_builder;

use crate::display::system_scale::SystemScale;
use std::marker::PhantomData;
use std::mem;
use std::time::Instant;

use glam::UVec2;
use winit::application::ApplicationHandler;
use winit::event::{Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

use crate::host::winit::config::WinitHostConfig;
use crate::host::winit::error::WinitHostError;
use crate::host::winit::frame_log::FrameLog;
use crate::host::winit::handle::HostHandle;
use crate::host::winit::loop_next::LoopNext;
use crate::host::winit::native_window::FrameTurn;
use crate::host::winit::runtime::WinitRuntime;
use crate::host::winit::system_report::WatchEvent;
use crate::host::winit::user_event::{MainTask, UserEvent};
use crate::host::winit::winit_host_builder::WinitHostBuilder;
use crate::ui::app::App;
use crate::ui::assets::Assets;
use crate::window::window_token::WindowToken;
use std::fmt;
use winit::error::EventLoopError;

type AppFactory<T> = Box<dyn FnOnce(Assets, HostHandle<T>) -> T>;

/// What [`WinitHostBuilder::build`] stashes for the first `resumed`: the bootstrap window's token
/// and config, and the app factory. Window, GPU and app construction wait for winit's event loop.
struct Bootstrap<T: 'static> {
    token: WindowToken,
    config: WinitHostConfig,
    create_app: Option<AppFactory<T>>,
    pending_tasks: Vec<MainTask<T>>,
}

impl<T: 'static> fmt::Debug for Bootstrap<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bootstrap")
            .field("token", &self.token)
            .field("config", &self.config)
            .field("create_app", &self.create_app.is_some())
            .field("pending_tasks", &self.pending_tasks.len())
            .finish()
    }
}

enum HostPhase<T: App + 'static> {
    Bootstrap(Bootstrap<T>),
    Running(Box<WinitRuntime<T>>),
    /// The loop ends with `result`: a failure, or a quit before the first window.
    Ended {
        result: Result<(), WinitHostError>,
        /// Drops once the loop has returned, its windows closed already.
        runtime: Option<Box<WinitRuntime<T>>>,
        /// The loop turned once since, in which winit takes a closed Wayland window off the screen.
        turned: bool,
    },
}

impl<T: App + 'static> HostPhase<T> {
    const fn ended(result: Result<(), WinitHostError>) -> Self {
        Self::Ended {
            result,
            runtime: None,
            turned: false,
        }
    }
}

impl<T: App + 'static> fmt::Debug for HostPhase<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bootstrap(bootstrap) => f.debug_tuple("Bootstrap").field(bootstrap).finish(),
            Self::Running(runtime) => f.debug_tuple("Running").field(runtime).finish(),
            Self::Ended {
                result,
                runtime,
                turned,
            } => f
                .debug_struct("Ended")
                .field("result", result)
                .field("runtime", runtime)
                .field("turned", turned)
                .finish(),
        }
    }
}

/// Top-level winit-driven runtime. Owns the app `T: App` and calls its update/record lifecycle
/// once per redraw, per window.
pub struct WinitHost<T: App + 'static> {
    event_loop: EventLoop<UserEvent<T>>,
    driver: HostDriver<T>,
}

impl<T: App + 'static> fmt::Debug for WinitHost<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WinitHost")
            .field("event_loop", &self.event_loop)
            .field("driver", &self.driver)
            .finish()
    }
}

/// The [`ApplicationHandler`]: what the event loop calls into while [`WinitHost::run`] owns the
/// loop itself. `HostPhase` makes bootstrap and running ownership mutually exclusive.
struct HostDriver<T: App + 'static> {
    phase: HostPhase<T>,
    handle: HostHandle<T>,
}

impl<T: App + 'static> fmt::Debug for HostDriver<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostDriver")
            .field("phase", &self.phase)
            .field("handle", &self.handle)
            .finish()
    }
}

impl<T> WinitHost<T>
where
    T: App + 'static,
{
    /// Start configuring a host whose bootstrap window is `first_token`.
    pub fn builder(first_token: WindowToken) -> WinitHostBuilder<T> {
        WinitHostBuilder {
            first_token,
            config: WinitHostConfig::default(),
            marker: PhantomData,
        }
    }

    /// A cheap-to-clone, `Send` handle for cross-thread repaint requests and run-on-main
    /// scheduling.
    pub fn handle(&self) -> HostHandle<T> {
        self.driver.handle.clone()
    }

    /// Drive the event loop to completion. The windows close first, then
    /// [`HostHandle::is_open`] answers `false` for each, and then the app drops.
    ///
    /// Work that must land, as an export the app waits for, goes in the app's `Drop` or in the
    /// frame that reads [`Window::close_requested`](crate::Window::close_requested), and not after this
    /// returns: the end of a session waits for the app's drop, and may end the process past it.
    /// Windows waits 5 s, and Linux 1 s.
    ///
    /// # Errors
    ///
    /// Returns event-loop failures, and the first window's window, surface, adapter or device
    /// failures. A window [`Recorder::open_window`](crate::widget::Recorder::open_window) opens later logs its failure
    /// and stays closed.
    ///
    /// A lost device is replaced before the next frame: every window keeps its UI state and paints
    /// whole, and every registered image is not [resident](crate::ImageHandle::is_resident), as
    /// its texture went with the old device. [`WinitHostError::DeviceLost`] when no new device
    /// opens, [`WinitHostError::DeviceKeptLost`] when the new ones are lost too.
    pub fn run(self) -> Result<(), WinitHostError> {
        let Self {
            event_loop,
            mut driver,
        } = self;
        let event_loop_result = event_loop.run_app(&mut driver);
        let HostDriver { phase, handle } = driver;
        let (result, runtime) = match phase {
            HostPhase::Bootstrap(_) => (Ok(()), None),
            HostPhase::Running(mut runtime) => {
                runtime.close_all_windows();
                (Ok(()), Some(runtime))
            }
            HostPhase::Ended {
                result, runtime, ..
            } => (result, runtime),
        };
        finish_run(&handle.frame_log, result, runtime, event_loop_result)
    }
}

impl<T: App + 'static> HostDriver<T> {
    fn running(&mut self) -> Option<&mut WinitRuntime<T>> {
        match &mut self.phase {
            HostPhase::Running(runtime) => Some(runtime),
            HostPhase::Bootstrap(_) | HostPhase::Ended { .. } => None,
        }
    }

    /// End the host with `error`: its windows close now, and the app drops once the loop returned,
    /// as at a quit.
    fn fail(&mut self, error: WinitHostError) {
        let running = mem::replace(&mut self.phase, HostPhase::ended(Err(error)));
        if let HostPhase::Running(mut running) = running
            && let HostPhase::Ended { runtime, .. } = &mut self.phase
        {
            running.close_all_windows();
            *runtime = Some(running);
        }
    }

    /// End a host whose first window has not opened. One that ended already keeps its result.
    fn quit_before_first_window(&mut self) {
        if matches!(self.phase, HostPhase::Bootstrap(_)) {
            self.phase = HostPhase::ended(Ok(()));
        }
    }
}

/// End a run whose windows closed: the handles read no window, then `runtime` drops, the app with
/// it, so an app that waits in its `Drop` for a thread with a [`Remote`](crate::Remote) waits for
/// none of its frames. Answers how the host ended, then how the loop did.
fn finish_run<R>(
    frame_log: &FrameLog,
    ended: Result<(), WinitHostError>,
    runtime: R,
    event_loop_result: Result<(), EventLoopError>,
) -> Result<(), WinitHostError> {
    frame_log.clear();
    drop(runtime);
    ended?;
    event_loop_result.map_err(|source| WinitHostError::RunEventLoop { source })
}

impl<T> ApplicationHandler<UserEvent<T>> for HostDriver<T>
where
    T: App + 'static,
{
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent<T>) {
        match event {
            UserEvent::Watch(WatchEvent::Settings(report)) => {
                if let Some(runtime) = self.running() {
                    runtime.apply_system_report(report);
                }
            }
            UserEvent::Watch(WatchEvent::LowMemory) => {
                if let Some(runtime) = self.running() {
                    runtime.purge();
                }
            }
            UserEvent::Watch(WatchEvent::QuitAsked(reply)) => match self.running() {
                Some(runtime) => match runtime.request_close_all() {
                    Ok(answer) => reply.give(answer),
                    Err(error) => self.fail(error),
                },
                None => self.quit_before_first_window(),
            },
            UserEvent::Quit => match self.running() {
                Some(runtime) => runtime.close_all_windows(),
                None => self.quit_before_first_window(),
            },
            UserEvent::Repaint(token, latch) => {
                latch.lower();
                if let Some(runtime) = self.running()
                    && let Some(win) = runtime.by_token(token)
                {
                    win.on_wake();
                }
            }
            UserEvent::Input(token, event) => {
                if let Some(runtime) = self.running()
                    && let Some(win) = runtime.by_token(token)
                {
                    win.on_sent_input(event.as_event());
                }
            }
            UserEvent::Query(token, task) => {
                if let Some(runtime) = self.running() {
                    runtime.query(token, task);
                }
            }
            UserEvent::Read(token, task) => {
                if let Some(runtime) = self.running() {
                    runtime.read(token, task);
                }
            }
            UserEvent::Shot(token, ask) => {
                if let Some(runtime) = self.running()
                    && let Some(win) = runtime.by_token(token)
                {
                    win.ask_shot(ask);
                }
            }
            UserEvent::LoseDevice(token, asked) => {
                if let Some(runtime) = self.running() {
                    runtime.lose_device(token, asked);
                }
            }
            UserEvent::RunOnMain(task) => match &mut self.phase {
                HostPhase::Bootstrap(bootstrap) => bootstrap.pending_tasks.push(task),
                HostPhase::Running(runtime) => {
                    task(&mut runtime.app);
                    runtime.follow_all();
                }
                HostPhase::Ended { .. } => {}
            },
        }
        if let Some(runtime) = self.running() {
            runtime.wake_due(Instant::now());
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let handle = self.handle.clone();
        let HostPhase::Bootstrap(bootstrap) = &mut self.phase else {
            return;
        };
        match WinitRuntime::new(event_loop, bootstrap, handle) {
            Ok(runtime) => self.phase = HostPhase::Running(Box::new(runtime)),
            Err(error) => self.fail(error),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let next = match &mut self.phase {
            HostPhase::Bootstrap(_) => LoopNext::Wait,
            HostPhase::Ended { turned, .. } => {
                if mem::replace(turned, true) {
                    LoopNext::Exit
                } else {
                    LoopNext::Again
                }
            }
            HostPhase::Running(runtime) => match runtime.next(event_loop, now) {
                Ok(next) => next,
                Err(error) => {
                    self.fail(error);
                    LoopNext::Again
                }
            },
        };
        next.apply(event_loop);
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(runtime) = self.running() else {
            return;
        };
        let Some(slot) = runtime.slot_of_id(id) else {
            return;
        };
        let wheel_lines = runtime.wheel_lines();
        let win = runtime.window(slot);

        if win.on_window_event(&event, wheel_lines) {
            win.pace.ask_now();
        }
        let was_hidden = win.is_hidden();

        match event {
            WindowEvent::RedrawRequested | WindowEvent::CloseRequested => {
                let turn = if event == WindowEvent::CloseRequested {
                    FrameTurn::Close
                } else {
                    FrameTurn::Redraw
                };
                if let Err(error) = runtime.draw(slot, turn) {
                    self.fail(error);
                    return;
                }
            }

            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                win.system_scale = SystemScale::from_platform(scale_factor);
                win.invalidate_facts();
                win.ask_frame();
            }
            WindowEvent::Moved(_)
            | WindowEvent::CursorEntered { .. }
            | WindowEvent::Focused(true) => win.invalidate_facts(),
            // Windows reports a minimize as a zero-size resize and sends no `Occluded`.
            WindowEvent::Resized(new) if new.width == 0 || new.height == 0 => {
                win.set_minimized(true);
            }
            WindowEvent::Resized(new) => {
                if win.set_minimized(false) {
                    win.ask_frame();
                }
                win.resize(UVec2::new(new.width, new.height));
            }
            WindowEvent::Occluded(occluded) => {
                win.set_occluded(occluded);
                if !occluded {
                    // A window moved while hidden gets no `Moved`.
                    win.invalidate_facts();
                    win.ask_frame();
                }
            }

            WindowEvent::Ime(Ime::Enabled) => win.on_ime_enabled(),

            _ => {}
        }
        // One check after every arm, so an arm that hides or shows the window cannot skip it.
        if runtime.window(slot).is_hidden() != was_hidden {
            runtime.log_visibility(slot);
        }
        runtime.wake_due(Instant::now());
    }
}

#[cfg(test)]
mod tests;
