//! What each event over a value gives its rows.

use glam::UVec2;

use crate::tests_kit::harness_kit;
use crate::widgets::edit::Edit;
use crate::widgets::tabs::tab_move::TabMove;
use crate::widgets::tabs::tab_operation::TabOperation;
use palantir_core::WidgetId;
use palantir_core::widget::ValueEvent;

/// An event gives its value to the rows it is for and none to the others: a change and a commit
/// apart, a picked tab as both, a closed or a moved one as neither. A text field's are in its own
/// tests, as it reads them from its draft.
#[test]
fn an_event_gives_its_value_to_its_own_rows() {
    let h = harness_kit::mono(UVec2::splat(10));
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
