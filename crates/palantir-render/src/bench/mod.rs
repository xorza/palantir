//! The bench kit, the backends, the ids and the sampling every case of palantir follows, and the
//! benches of what this crate draws with alone. `bench` of `palantir-tests` states the rules, runs
//! these, and holds every bench that needs a crate above.

pub mod backends;
pub mod case_group;
pub mod kind;

use crate::bench::backends::Backends;
use crate::gpu::backdrop::backdrop_blur;
use crate::gpu::frame::schedule;
use crate::gpu::pipeline::quad_pipeline::cutout_tables;
use crate::gpu::raster::text_backend;
use crate::gpu::resource::{self, shelf_packer};
use crate::renderer::frontend::composer;
use crate::renderer::row_table;
use criterion::Criterion;

/// Every case of the crate.
pub fn atomic(c: &mut Criterion, backends: &Backends) {
    backdrop_blur::bench::atomic(c, backends);
    composer::bench::atomic(c);
    cutout_tables::bench::atomic(c, backends);
    row_table::bench::atomic(c);
    resource::bench::atomic(c, backends);
    shelf_packer::bench::atomic(c);
    schedule::bench::atomic(c);
    text_backend::bench::atomic(c, backends);
}
