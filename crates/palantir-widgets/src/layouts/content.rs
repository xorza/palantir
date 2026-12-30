//! The content sizes of children that share an axis.

use palantir_core::Axis;
use palantir_core::widget::{LenReq, MeasuredChildren};

/// What the largest child takes along `axis`: the content size of a layout whose children share
/// that axis.
pub(crate) fn largest(children: &mut MeasuredChildren<'_>, axis: Axis, req: LenReq) -> f32 {
    let mut size = 0.0_f32;
    for idx in 0..children.count() {
        size = size.max(match req {
            LenReq::MinContent => children.min_content(idx, axis),
            LenReq::MaxContent => children.max_content(idx, axis),
        });
    }
    size
}
