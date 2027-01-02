//! `WinitHost`: the winit [`ApplicationHandler`] glue around a [`WinitRuntime`], with its
//! lifecycle encoded by [`HostPhase`].
//!
//! This file owns only what winit's lifecycle dictates: deferred construction (winit hands out
//! `&ActiveEventLoop` only inside callbacks) and event dispatch. Shared host work lives in
//! [`runtime`]; winit types are converted in [`native`] and [`input`].
//!
//! The app implements [`App`]: [`App::update`] takes what the person did ahead of each record, and
//! [`App::record`] shows the app, again where the layout left a read of it untrue. The closure
//! given to [`WinitHostBuilder::build`] makes the app once the first window is open, with the
//! [`Assets`] it loads through and a [`HostHandle`].
//!
//! Usage:
//!
//! ```no_run
//! # use std::vec::Drain;
//! # use palantir_core::{Assets, Commands, Frame, LoadedTheme, Metrics, Palette};
//! # use palantir_core::{Window, WindowSettings, WindowToken};
//! # use palantir_host::{WinitHost, WinitHostError};
//! # use palantir_widgets::Theme;
//! # fn demo() -> Result<(), WinitHostError> {
//! struct MyApp {
//!     // Loads fonts, images and effects for as long as the app runs.
//!     assets: Assets,
//!     theme: LoadedTheme,
//! }
//! enum Action {
//!     Save,
//! }
//! impl palantir_core::App for MyApp {
//!     type Action = Action;
//!
//!     fn update(&mut self, _: &Window, actions: Drain<'_, Action>, _: &mut Commands<Action>) {
//!         for action in actions {
//!             // change the app
//!         }
//!     }
//!
//!     fn record(&self, frame: Frame<'_, Action>) {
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
//!         let theme = assets.load_theme(theme)?;
//!         Ok(MyApp { assets, theme })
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

use std::error::Error;
use std::fmt;
use std::marker::PhantomData;
use std::mem;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::error::EventLoopError;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

use crate::host::winit::config::WinitHostConfig;
use crate::host::winit::error::WinitHostError;
use crate::host::winit::frame_log::FrameLog;
use crate::host::winit::handle::HostHandle;
use crate::host::winit::loop_next::LoopNext;
use crate::host::winit::runtime::WinitRuntime;
use crate::host::winit::system_report::WatchEvent;
use crate::host::winit::user_event::{MainTask, UserEvent};
use crate::host::winit::winit_host_builder::WinitHostBuilder;
use palantir_core::{App, Assets, WindowToken};

type AppFactory<T> =
    Box<dyn FnOnce(Assets, HostHandle<T>) -> Result<T, Box<dyn Error + Send + Sync>>>;

/// What [`WinitHostBuilder::build`] stashes for the first `resumed`: the bootstrap window's token
/// and config, and the app factory. Window, GPU and app construction wait for winit's event loop.
struct Bootstrap<T: 'static> {
    token: WindowToken,
    config: WinitHostConfig,
    create_app: Option<AppFactory<T>>,
    pending_tasks: Vec<MainTask<T>>,
}

impl<T: 'static> Bootstrap<T> {
    /// Make the app, and run on it what was scheduled before it was there.
    ///
    /// # Errors
    ///
    /// [`WinitHostError::CreateApp`] with what its factory reported.
    ///
    /// # Panics
    ///
    /// The second time.
    fn create_app(&mut self, assets: Assets, handle: HostHandle<T>) -> Result<T, WinitHostError> {
        let create = self.create_app.take().expect("an app is made once");
        let mut app =
            create(assets, handle).map_err(|source| WinitHostError::CreateApp { source })?;
        for task in self.pending_tasks.drain(..) {
            task(&mut app);
        }
        Ok(app)
    }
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

    /// End the host with `error`: its windows close now, and the app drops once the loop returned,
    /// as at a quit.
    fn fail(&mut self, error: WinitHostError) {
        let failed = mem::replace(self, Self::ended(Err(error)));
        if let Self::Running(mut running) = failed
            && let Self::Ended { runtime, .. } = self
        {
            running.close_all_windows();
            *runtime = Some(running);
        }
    }

    /// Take `event`. A host with no window yet keeps a task for its app and ends at a quit, and one
    /// that ended keeps its result. Both lower the latch of a wake they drop, and both let a
    /// request to quit go unanswered, which answers it.
    fn on_user_event(&mut self, event: UserEvent<T>) {
        match self {
            Self::Running(runtime) => {
                if let Err(error) = runtime.on_user_event(event) {
                    self.fail(error);
                }
            }
            Self::Bootstrap(bootstrap) => match event {
                UserEvent::RunOnMain(task) => bootstrap.pending_tasks.push(task),
                UserEvent::Quit | UserEvent::Watch(WatchEvent::QuitAsked(_)) => {
                    *self = Self::ended(Ok(()));
                }
                UserEvent::Repaint(_, latch) => latch.lower(),
                UserEvent::Counted(..)
                | UserEvent::Read(..)
                | UserEvent::Shot(..)
                | UserEvent::Watch(WatchEvent::Settings(_) | WatchEvent::LowMemory) => {}
            },
            Self::Ended { .. } => {
                if let UserEvent::Repaint(_, latch) = event {
                    latch.lower();
                }
            }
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
    /// update that takes its [`on_close_request`](palantir_core::Ui::on_close_request), and not
    /// after this returns: the end of a session waits for the app's drop, and may end the process
    /// past it. Windows waits 5 s, and Linux 1 s.
    ///
    /// # Errors
    ///
    /// Returns event-loop failures, and the first window's window, surface, adapter or device
    /// failures. [`WinitHostError::CreateApp`] where the app could not be made. What a window
    /// opened later fails with is the app's to hear, from
    /// [`Commands::open_window`](palantir_core::Commands::open_window).
    ///
    /// A lost device is replaced before the next frame: every window keeps its UI state and paints
    /// whole, and every registered image is
    /// [`Lost`](palantir_core::ImageState::Lost), as its texture went with the old device, or
    /// starts to stream again. [`WinitHostError::DeviceLost`] when no new device opens,
    /// [`WinitHostError::DeviceKeptLost`] when the new ones are lost too.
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
        self.phase.on_user_event(event);
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let handle = self.handle.clone();
        let HostPhase::Bootstrap(bootstrap) = &mut self.phase else {
            return;
        };
        match WinitRuntime::new(event_loop, bootstrap, handle) {
            Ok(runtime) => self.phase = HostPhase::Running(Box::new(runtime)),
            Err(error) => self.phase.fail(error),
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
                    self.phase.fail(error);
                    LoopNext::Again
                }
            },
        };
        next.apply(event_loop);
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let HostPhase::Running(runtime) = &mut self.phase
            && let Err(error) = runtime.on_window_event(id, &event)
        {
            self.phase.fail(error);
        }
    }
}

#[cfg(test)]
mod tests;
