//! A number field whose input fills the queue, which a stall of the app does.

use glam::{UVec2, Vec2};
use palantir_core::parts::MAX_HELD;
use palantir_core::{Configure, Key, PointerButton, Ui, WidgetId};
use palantir_host::Harness;
use palantir_widgets::{DragValue, Edit};

/// A stall that fills the input queue lands all of it in one frame, a press among it on an editor
/// that a key of the same frame opened and no layout holds yet: at the chip's left edge the caret
/// goes before the 78, where the 9 of the next frame is typed, and Enter commits 978.
#[test]
fn a_press_lands_in_an_editor_opened_in_its_frame() {
    let id = WidgetId::from_hash("dv-spin-press");
    let mut h = Harness::acting(UVec2::new(300, 100));
    let record = |ui: &mut Ui<Edit<f64>>| {
        let chip = DragValue::new(5.0_f64).size((100.0, 40.0)).id(id);
        chip.show(ui).on_event(ui, |edit| edit);
    };
    h.frame(record);
    h.ui_mut().focus(id);
    h.frame(record);
    let edge = h.point_in(id, Vec2::new(2.0, 20.0));
    h.key(Key::Char('7'));
    h.key(Key::Char('8'));
    h.press(edge, PointerButton::Left);
    for _ in 0..MAX_HELD {
        h.key(Key::Other);
    }
    h.frame(record);
    h.key(Key::Char('9'));
    h.key(Key::Enter);
    let edits = h.acts(record);
    assert_eq!(edits.last(), Some(&Edit::Committed(978.0)), "{edits:?}");
}
