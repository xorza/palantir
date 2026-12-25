//! Compact encodings: four f16 lanes in eight bytes, their wire format, and
//! the fill words a quad reads.

pub(crate) mod f16x4_lanes;
pub(crate) mod fill_axis;
pub(crate) mod half_simd;
pub(crate) mod serde;
