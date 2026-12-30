//! The two intrinsic content sizes on one axis.

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct IntrinsicRange {
    pub(crate) min: f32,
    pub(crate) max: f32,
}
