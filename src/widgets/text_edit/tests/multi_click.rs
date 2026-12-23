use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::widgets::text_edit::tests::*;

/// Double-click selects the word, triple-click the buffer; dispatch follows the input layer's
/// `press_count` run (within `DOUBLE_CLICK_INTERVAL`/`DOUBLE_CLICK_RADIUS` on the event-time
/// clock, hence the idle frame before the pause press).
#[test]
fn double_and_triple_click_select_word_and_all() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(WidgetId::from_hash("multi-ed"))
                .size((Sizing::fixed(280.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    }

    use std::time::Duration;

    let edit_id = WidgetId::from_hash("multi-ed");

    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello world");

    h.set_time(Duration::from_secs_f32(0.0))
        .frame(|ui| body(ui, &mut buf));

    h.press(Vec2::new(32.0, 20.0), PointerButton::Left);
    h.set_time(Duration::from_secs_f32(0.0))
        .frame(|ui| body(ui, &mut buf));
    h.release(PointerButton::Left);
    h.set_time(Duration::from_secs_f32(0.0))
        .frame(|ui| body(ui, &mut buf));
    let state = h.state::<TextEditState>(edit_id).unwrap().clone();
    assert_eq!(state.edit.caret.byte, 3, "single click places the caret");
    assert_eq!(state.edit.selection, None);

    h.on_input(InputEvent::PointerPressed {
        button: PointerButton::Left,
        kind: PointerKind::Mouse,
    });
    h.set_time(Duration::from_secs_f32(0.1))
        .frame(|ui| body(ui, &mut buf));
    let state = h.state::<TextEditState>(edit_id).unwrap().clone();
    assert_eq!(
        state.edit.selection_range(),
        Some(0..5),
        "double click selects word"
    );
    h.release(PointerButton::Left);
    h.set_time(Duration::from_secs_f32(0.1))
        .frame(|ui| body(ui, &mut buf));

    h.on_input(InputEvent::PointerPressed {
        button: PointerButton::Left,
        kind: PointerKind::Mouse,
    });
    h.set_time(Duration::from_secs_f32(0.2))
        .frame(|ui| body(ui, &mut buf));
    let state = h.state::<TextEditState>(edit_id).unwrap().clone();
    assert_eq!(
        state.edit.selection_range(),
        Some(0..buf.len()),
        "triple click selects all"
    );
    h.release(PointerButton::Left);
    h.set_time(Duration::from_secs_f32(0.2))
        .frame(|ui| body(ui, &mut buf));

    // An idle frame advances the event clock; the next click restarts the run.
    h.set_time(Duration::from_secs_f32(5.0))
        .frame(|ui| body(ui, &mut buf));
    h.on_input(InputEvent::PointerPressed {
        button: PointerButton::Left,
        kind: PointerKind::Mouse,
    });
    h.set_time(Duration::from_secs_f32(5.0))
        .frame(|ui| body(ui, &mut buf));
    let state = h.state::<TextEditState>(edit_id).unwrap().clone();
    assert_eq!(
        state.edit.caret.byte, 3,
        "pause resets the run to a single click"
    );
    assert_eq!(
        state.edit.selection, None,
        "no selection after the reset press"
    );
}

/// A double click takes the word under the pointer, not the one that starts at the byte it is
/// nearest: at 8 px a character past 8 px of padding, three quarters into the second `o` of
/// `foo-bar` is nearest byte 3 and still on `foo`, and a quarter into the `-` is on the dash. The
/// caret ends on the word's side of its end, so it stays on the word's row where one breaks there.
#[test]
fn a_double_click_takes_the_word_under_the_pointer() {
    let editor = WidgetId::from_hash("ed");
    for (x, word) in [(8.0 + 2.75 * 8.0, 0..3), (8.0 + 3.25 * 8.0, 3..4)] {
        let mut h = Harness::mono(NARROW);
        let mut buf = String::from("foo-bar");
        h.frame(Field::PADDED.scene(&mut buf));
        let at = h.point_in(editor, Vec2::new(x, 20.0));
        for _ in 0..2 {
            h.press(at, PointerButton::Left);
            h.frame(Field::PADDED.scene(&mut buf));
            h.release(PointerButton::Left);
            h.frame(Field::PADDED.scene(&mut buf));
        }
        let edit = &h.state::<TextEditState>(editor).unwrap().edit;
        assert_eq!(edit.caret, TextPos::upstream(word.end), "at {x}");
        assert_eq!(edit.selection_range(), Some(word), "at {x}");
    }
}

/// A press and the move after it, both before one frame: the selection anchors where the press
/// landed, not where the pointer went. Mono glyphs step 8 px from the 0 px inset.
#[test]
fn a_selection_anchors_at_its_press_when_the_move_lands_in_the_same_frame() {
    let id = WidgetId::from_hash("anchor-ed");
    let mut buf = String::from("abcdef");
    let mut h = Harness::mono(NARROW);
    let record = |ui: &mut Ui, buf: &mut String| {
        TextEdit::new(buf)
            .id(id)
            .padding(0.0)
            .size((Sizing::fixed(280.0), Sizing::fixed(40.0)))
            .show(ui);
    };
    h.prime(2, |ui| record(ui, &mut buf));
    let left = h.rect(id).expect("the field lays out").min;
    h.press(left + Vec2::new(8.0, 10.0), PointerButton::Left);
    h.drag_to(left + Vec2::new(32.0, 10.0));
    h.frame(|ui| record(ui, &mut buf));
    h.frame(|ui| record(ui, &mut buf));
    let edit = h
        .state::<TextEditState>(id)
        .expect("the field is live")
        .edit
        .clone();
    assert_eq!(edit.selection_range(), Some(1..4));
    assert_eq!(edit.caret.byte, 4);
}
