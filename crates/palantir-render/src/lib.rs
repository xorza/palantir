//! The renderer of [`palantir`](https://docs.rs/palantir): a frame's draw list, and what draws it
//! through wgpu.
//!
//! Promises no stability: `palantir`, which re-exports what an app names, pins it to its own
//! version. Depend on [`palantir`](https://docs.rs/palantir).
#![warn(missing_docs)]
#![expect(
    unreachable_pub,
    unnameable_types,
    reason = "what the tests and benches of other crates reach is exported under `internals` alone"
)]

pub(crate) mod gpu;
pub(crate) mod renderer;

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

pub use gpu::surface::render_target::RenderTarget;
pub use gpu::texel::TargetFormat;
