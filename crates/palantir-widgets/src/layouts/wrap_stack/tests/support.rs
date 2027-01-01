//! The cells and the outer row the wrap stack cases share.

use crate::layouts::stack::Stack;
use crate::tests_kit::layout_rig::RecordNodes as _;
use palantir_core::widget::{Recorder, Widget};
use palantir_core::{Configure, Size, Sizing};

pub(super) fn cell(rec: &mut Recorder, id: &str, size: Size) {
    rec.leaf(id, Widget::new().size(size));
}

/// A Fill hstack around `body`, as an app's root row.
pub(super) fn outer(rec: &mut Recorder, body: impl FnOnce(&mut Recorder)) {
    rec.node(
        "outer",
        Widget::new().size(Sizing::FILL),
        Stack::row(),
        body,
    );
}
