#![expect(
    clippy::disallowed_types,
    reason = "the tests and benches of the crates' own `gpu` and `device` name wgpu as those do"
)]

pub(crate) mod atlas_memory;
pub(crate) mod backdrop;
pub(crate) mod bench;
pub(crate) mod frame;
pub(crate) mod pipeline;
pub(crate) mod raster;
pub(crate) mod resource;
