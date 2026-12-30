//! Content-size queries: which sizes one asks for, the sizes a node answers, and
//! [`IntrinsicPass`](intrinsic_pass::IntrinsicPass), which memoizes each answer and, on a miss,
//! walks the subtree: `Sizing` overrides, padding/margin and `min_size`/`max_size` clamps around
//! each driver's `intrinsic()` for content-driven sizes, and leaf intrinsics.
//!
//! Per-driver intrinsic logic lives beside that driver's `measure`/`arrange`, reached through
//! [`drivers::intrinsic`](crate::layout::drivers::intrinsic).

pub(crate) mod intrinsic_pass;
pub(crate) mod intrinsic_query;
pub(crate) mod intrinsic_range;
pub(crate) mod intrinsic_sizes;

#[cfg(test)]
mod tests;
