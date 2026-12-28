//! The hosts of [`palantir`](https://docs.rs/palantir): the winit window, the offscreen target and
//! the harness, and the driver that plays input into one.
//!
//! Promises no stability: `palantir`, which re-exports what an app names, pins it to its own
//! version. Depend on [`palantir`](https://docs.rs/palantir).
#![warn(missing_docs)]
#![expect(
    unreachable_pub,
    reason = "what the tests and benches of other crates reach is exported under `internals` alone"
)]

pub(crate) mod driver;
pub(crate) mod host;

/// What only the tests and benches of other crates reach. **Not a supported API.**
#[cfg(feature = "internals")]
#[doc(hidden)]
pub mod internals;
/// [`internals`], for what reads a value only a test build keeps.
#[cfg(feature = "suite-internals")]
#[doc(hidden)]
pub mod suite_internals;

pub use driver::agent_window::{AgentWindow, AppQuery, AppRead};
pub use driver::error::{LocateError, PlayError, StepError};
pub use driver::locate_miss::LocateMiss;
pub use driver::locator::{Found, Locate, Locator};
pub use driver::play_step::PlayStep;
pub use host::harness::Harness;
pub use host::harness::harness_builder::{HarnessBuilder, HarnessDepth};
pub use host::harness::harness_session::HarnessSession;
pub use host::offscreen::offscreen_host_builder::OffscreenHostBuilder;
pub use host::offscreen::{OffscreenHost, OffscreenTime};
#[cfg(feature = "winit")]
pub use host::winit::{
    WinitHost,
    error::{HostHandleError, WinitHostError},
    handle::HostHandle,
    remote::Remote,
    winit_host_builder::WinitHostBuilder,
};
