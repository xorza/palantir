//! The device: what Palantir asks of an adapter, the handles it hands out, and how a frame leaves a
//! backbuffer on it.

#![expect(
    clippy::disallowed_types,
    reason = "with `gpu`, the modules that name wgpu; `clippy.toml` stops every other module doing the same"
)]

pub(crate) mod ahead_builds;
pub(crate) mod apple_gpu;
pub(crate) mod backbuffer_out;
pub(crate) mod copy_pitch;
pub(crate) mod device_floor;
mod device_health;
pub(crate) mod device_requirements;
pub(crate) mod error;
pub(crate) mod flag_names;
pub(crate) mod gpu;
pub(crate) mod gpu_instance;
pub(crate) mod gpu_wait;
pub(crate) mod hidden_fragments;
pub(crate) mod pass_traffic;
pub(crate) mod pipeline_builds;
pub(crate) mod power_preference;
pub(crate) mod requested_gpu;
pub(crate) mod tiler_family;
