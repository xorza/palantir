//! What the suites and benches of more than one crate share.

pub(crate) mod cache_fixture;
#[cfg(test)]
mod hot_struct_sizes;
#[cfg(test)]
mod module_order;
pub mod oracle;
pub mod oracle_scene;
#[cfg(test)]
mod scratch_report;
#[cfg(test)]
mod wgpu_guard;
#[cfg(test)]
mod widgets_public;
