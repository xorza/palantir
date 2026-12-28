//! The renderer of [`palantir`](https://docs.rs/palantir): a frame's draw list, and what draws it
//! through wgpu.
//!
//! Promises no stability: `palantir`, which re-exports what an app names, pins it to its own
//! version. Depend on [`palantir`](https://docs.rs/palantir).
#![warn(missing_docs)]
#![expect(
    unnameable_types,
    reason = "what the tests of other crates reach is exported under `internals` alone"
)]
#![cfg_attr(
    not(feature = "suite-internals"),
    expect(
        unreachable_pub,
        reason = "what the tests of other crates reach is exported under a feature: with both on, the lint holds each `pub` to a caller outside"
    )
)]

pub(crate) mod common;
pub(crate) mod device;
pub(crate) mod gpu;
pub(crate) mod renderer;

/// The bench kit, and the benches of this crate alone. **Not a supported API.**
#[cfg(feature = "internals")]
#[doc(hidden)]
pub mod bench;
/// What only the tests and benches of other crates reach. **Not a supported API.**
#[cfg(feature = "internals")]
#[doc(hidden)]
pub mod internals;
/// What only another palantir crate names. **Not a supported API.**
#[doc(hidden)]
pub mod parts;
/// [`internals`], for what reads a value only a test build keeps.
#[cfg(feature = "suite-internals")]
#[doc(hidden)]
pub mod suite_internals;

pub use device::device_requirements::DeviceRequirements;
pub use device::error::{DeviceRequirementsError, GpuRequestError, SurfaceError};
pub use device::gpu::Gpu;
pub use device::gpu_wait::GpuWait;
pub use device::power_preference::PowerPreference;
pub use device::requested_gpu::RequestedGpu;
pub use gpu::surface::render_target::RenderTarget;
pub use gpu::texel::TargetFormat;
