//! `WinitHost`: the winit [`ApplicationHandler`] glue around a [`WinitRuntime`], with its
//! lifecycle encoded by [`HostPhase`].
//!
//! This file owns only what winit's lifecycle dictates: deferred construction (winit hands out
//! `&ActiveEventLoop` only inside callbacks) and event dispatch. Shared host work lives in
//! [`runtime`]; winit types are converted in [`native`] and [`input`].
//!
//! The app implements [`App`]: [`App::record`] may replay for warmup or relayout, and
//! [`Ui::record_pass`](crate::Ui::record_pass) tells the passes apart. The closure given to
//! [`WinitHostBuilder::build`] makes the app once the first window's `Ui` and [`HostHandle`] are
//! ready.
//!
//! Usage:
//!
//! ```no_run
//! # use palantir::{AnimationSpec, ColorScheme, Theme, Ui, WindowToken, WinitHost, WinitHostError};
//! # fn demo() -> Result<(), WinitHostError> {
//! struct MyApp;
//! impl palantir::App for MyApp {
//!     fn record(&mut self, _window: WindowToken, ui: &mut Ui) { /* build ui */ }
//! }
//! WinitHost::builder(WindowToken(0))
//!     .title("title")
//!     .build(|ui, _handle| {
//!         for scheme in ColorScheme::ALL {
//!             let mut theme = Theme::stock(scheme);
//!             theme.button.defaults.transition = AnimationSpec::SPRING;
//!             ui.set_scheme_theme(scheme, theme).expect("a stock theme names no press effect");
//!         }
//!         MyApp
//!     })?
//!     .run()?;
//! # Ok(())
//! # }
//! ```

mod config;
pub(crate) mod error;
mod frame_log;
mod frame_pace;
mod frame_present;
mod frame_summary;
pub(crate) mod handle;
mod input;
mod native;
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
mod window;
mod window_set;
pub(crate) mod winit_host_builder;

use crate::display::system_scale::SystemScale;
use std::marker::PhantomData;
use std::time::Instant;

use glam::UVec2;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use crate::host::winit::config::WinitHostConfig;
use crate::host::winit::error::WinitHostError;
use crate::host::winit::frame_present::FramePresent;
use crate::host::winit::handle::HostHandle;
use crate::host::winit::runtime::WinitRuntime;
use crate::host::winit::user_event::{MainTask, UserEvent};
use crate::host::winit::window::FrameTurn;
use crate::host::winit::winit_host_builder::WinitHostBuilder;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::window::window_token::WindowToken;
use std::fmt;
use winit::error::EventLoopError;

type AppFactory<T> = Box<dyn FnOnce(&mut Ui, HostHandle<T>) -> T>;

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

enum HostPhase<T: 'static> {
    Bootstrap(Bootstrap<T>),
    Running(Box<WinitRuntime<T>>),
    Failed(WinitHostError),
}

impl<T: 'static> fmt::Debug for HostPhase<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bootstrap(bootstrap) => f.debug_tuple("Bootstrap").field(bootstrap).finish(),
            Self::Running(runtime) => f.debug_tuple("Running").field(runtime).finish(),
            Self::Failed(error) => f.debug_tuple("Failed").field(error).finish(),
        }
    }
}

/// Top-level winit-driven runtime. Owns the app `T: App` and calls its update/record lifecycle
/// once per redraw, per window.
pub struct WinitHost<T: 'static> {
    event_loop: EventLoop<UserEvent<T>>,
    driver: HostDriver<T>,
}

impl<T: 'static> fmt::Debug for WinitHost<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WinitHost")
            .field("event_loop", &self.event_loop)
            .field("driver", &self.driver)
            .finish()
    }
}

/// The [`ApplicationHandler`]: what the event loop calls into while [`WinitHost::run`] owns the
/// loop itself. `HostPhase` makes bootstrap and running ownership mutually exclusive.
struct HostDriver<T: 'static> {
    phase: HostPhase<T>,
    handle: HostHandle<T>,
}

impl<T: 'static> fmt::Debug for HostDriver<T> {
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

    /// Drive the event loop to completion.
    ///
    /// # Errors
    ///
    /// Returns event-loop failures, and the first window's window, surface, adapter or device
    /// failures. A window [`Ui::open_window`](crate::Ui::open_window) opens later logs its failure
    /// and stays closed.
    ///
    /// A lost device is replaced before the next frame: every window keeps its UI state and paints
    /// whole, and every registered image is not [resident](crate::ImageHandle::is_resident), as
    /// its texture went with the old device. [`WinitHostError::DeviceLost`] when no new device
    /// opens.
    pub fn run(self) -> Result<(), WinitHostError> {
        let Self {
            event_loop,
            mut driver,
        } = self;
        let event_loop_result = event_loop.run_app(&mut driver);
        driver.handle.frame_log.clear();
        let failure = match driver.phase {
            HostPhase::Failed(error) => Some(error),
            HostPhase::Bootstrap(_) | HostPhase::Running(_) => None,
        };
        finish_run(failure, event_loop_result)
    }
}

impl<T: App + 'static> HostDriver<T> {
    fn running(&mut self) -> Option<&mut WinitRuntime<T>> {
        match &mut self.phase {
            HostPhase::Running(runtime) => Some(runtime),
            HostPhase::Bootstrap(_) | HostPhase::Failed(_) => None,
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: WinitHostError) {
        self.phase = HostPhase::Failed(error);
        event_loop.exit();
    }
}

fn finish_run(
    failure: Option<WinitHostError>,
    event_loop_result: Result<(), EventLoopError>,
) -> Result<(), WinitHostError> {
    match failure {
        Some(error) => Err(error),
        None => event_loop_result.map_err(|source| WinitHostError::RunEventLoop { source }),
    }
}

impl<T> ApplicationHandler<UserEvent<T>> for HostDriver<T>
where
    T: App + 'static,
{
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent<T>) {
        match event {
            UserEvent::System(report) => {
                if let Some(runtime) = self.running() {
                    runtime.apply_system_report(report);
                }
            }
            UserEvent::MemoryPressure => {
                if let Some(runtime) = self.running() {
                    runtime.purge();
                }
            }
            UserEvent::CloseRequested(reply) => match self.running() {
                Some(runtime) => match runtime.request_close_all() {
                    Ok(answer) => reply.give(answer),
                    Err(error) => self.fail(event_loop, error),
                },
                None => event_loop.exit(),
            },
            UserEvent::Quit => match self.running() {
                Some(runtime) => runtime.close_all_windows(),
                None => event_loop.exit(),
            },
            UserEvent::Repaint(token, latch) => {
                latch.lower();
                if let Some(runtime) = self.running()
                    && let Some(win) = runtime.by_token(token)
                {
                    win.ask_frame();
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
            UserEvent::LoseDevice(token, task) => {
                if let Some(runtime) = self.running() {
                    runtime.lose_device(token, task);
                }
            }
            UserEvent::RunOnMain(task) => match &mut self.phase {
                HostPhase::Bootstrap(bootstrap) => bootstrap.pending_tasks.push(task),
                HostPhase::Running(runtime) => {
                    task(&mut runtime.app);
                    runtime.follow_all();
                }
                HostPhase::Failed(_) => {}
            },
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let handle = self.handle.clone();
        let HostPhase::Bootstrap(bootstrap) = &mut self.phase else {
            return;
        };
        match WinitRuntime::new(event_loop, bootstrap, handle) {
            Ok(runtime) => self.phase = HostPhase::Running(Box::new(runtime)),
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let Some(runtime) = self.running() else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };
        // Wait one iteration so winit processes dropped Wayland windows before this callback;
        // the final `run_on_demand` round trip then clears them before app teardown.
        if runtime.has_no_windows() {
            event_loop.exit();
            return;
        }
        runtime.drain_window_requests(event_loop);
        if runtime.has_no_windows() {
            event_loop.set_control_flow(ControlFlow::Poll);
            return;
        }
        runtime.repaint_on_shared_change();
        runtime.schedule(event_loop, now);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(runtime) = self.running() else {
            return;
        };
        let Some(slot) = runtime.slot_of_id(id) else {
            return;
        };
        let win = runtime.window(slot);

        if win.on_window_event(&event) {
            win.pace.next = FramePresent::Immediate;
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
                    self.fail(event_loop, error);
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

            _ => {}
        }
        // One check after every arm, so an arm that hides or shows the window cannot skip it.
        if runtime.window(slot).is_hidden() != was_hidden {
            runtime.log_visibility(slot);
        }
    }
}

#[cfg(test)]
mod tests;
