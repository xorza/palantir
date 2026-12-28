//! The rule in `Response`'s doc, held over every widget's response: no wrapper derefs to it. And what
//! each event over a value gives its rows.

use std::ops::Deref;

use glam::UVec2;
use static_assertions::assert_not_impl_any;

use crate::widgets::edit::Edit;
use crate::widgets::tabs::tab_move::TabMove;
use crate::widgets::tabs::tab_operation::TabOperation;
use crate::widgets::tooltip::TooltipResponse;
use palantir_core::widget::ValueEvent;
use palantir_core::{InnerResponse, WidgetId};
use palantir_host::Harness;

assert_not_impl_any!(InnerResponse<()>: Deref);
assert_not_impl_any!(TooltipResponse: Deref);

/// An event gives its value to the rows it is for and none to the others: a change and a commit
/// apart, a picked tab as both, a closed or a moved one as neither. A text field's are in its own
/// tests, as it reads them from its draft.
#[test]
fn an_event_gives_its_value_to_its_own_rows() {
    let h = Harness::mono(UVec2::splat(10));
    let id = WidgetId::from_hash("test.event");
    let given = |event: &dyn ValueEvent<Value = usize>| {
        let window = h.window();
        (event.changed(id, window), event.committed(id, window))
    };
    assert_eq!(given(&Edit::Changed(3)), (Some(3), None));
    assert_eq!(given(&Edit::Committed(4)), (None, Some(4)));
    assert_eq!(given(&TabOperation::Activate(5)), (Some(5), Some(5)));
    assert_eq!(given(&TabOperation::Close(5)), (None, None));
    let moved = TabOperation::Move(TabMove { from: 1, to: 2 });
    assert_eq!(given(&moved), (None, None));
}
