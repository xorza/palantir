//! Content-size queries: which sizes one asks for, the sizes a node answers, and
//! [`IntrinsicPass`](intrinsic_pass::IntrinsicPass), which memoizes each answer and, on a miss,
//! walks the subtree: `Sizing` overrides, padding/margin and `min_size`/`max_size` clamps around
//! the content sizes a layout answers, and those of a leaf.

pub(crate) mod intrinsic_pass;
pub(crate) mod intrinsic_query;
pub(crate) mod intrinsic_sizes;

#[cfg(test)]
mod tests;
