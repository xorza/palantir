//! The cells and the outer row the wrap stack cases share.

use crate::layouts::stack::Stack;
use palantir_core::suite_internals::NodeRecorder;
use palantir_core::widget::Widget;
use palantir_core::{Configure, Size, SizeSpec};

pub(super) fn cell(rec: &mut NodeRecorder<'_>, id: &str, size: Size) {
    rec.leaf(id, Widget::new().size(size));
}

/// A Fill hstack around `body`, as an app's root row.
pub(super) fn outer(rec: &mut NodeRecorder<'_>, body: impl FnOnce(&mut NodeRecorder<'_>)) {
    rec.node(
        "outer",
        Widget::new().size(SizeSpec::FILL),
        Stack::row(),
        body,
    );
}
