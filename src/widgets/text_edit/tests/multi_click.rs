use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::pointer::PointerButton;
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

    let ed_id = WidgetId::from_hash("multi-ed");

    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello world");

    h.at(Duration::from_secs_f32(0.0))
        .frame(|ui| body(ui, &mut buf));

    h.press(Vec2::new(32.0, 20.0), PointerButton::Left);
    h.at(Duration::from_secs_f32(0.0))
        .frame(|ui| body(ui, &mut buf));
    h.release(PointerButton::Left);
    h.at(Duration::from_secs_f32(0.0))
        .frame(|ui| body(ui, &mut buf));
    let st = h.state::<TextEditState>(ed_id).unwrap().clone();
    assert_eq!(st.edit.caret.byte, 3, "single click places the caret");
    assert_eq!(st.edit.selection, None);

    h.on_input(InputEvent::PointerPressed(PointerButton::Left));
    h.at(Duration::from_secs_f32(0.1))
        .frame(|ui| body(ui, &mut buf));
    let st = h.state::<TextEditState>(ed_id).unwrap().clone();
    assert_eq!(
        st.edit.selection_range(),
        Some(0..5),
        "double click selects word"
    );
    h.release(PointerButton::Left);
    h.at(Duration::from_secs_f32(0.1))
        .frame(|ui| body(ui, &mut buf));

    h.on_input(InputEvent::PointerPressed(PointerButton::Left));
    h.at(Duration::from_secs_f32(0.2))
        .frame(|ui| body(ui, &mut buf));
    let st = h.state::<TextEditState>(ed_id).unwrap().clone();
    assert_eq!(
        st.edit.selection_range(),
        Some(0..buf.len()),
        "triple click selects all"
    );
    h.release(PointerButton::Left);
    h.at(Duration::from_secs_f32(0.2))
        .frame(|ui| body(ui, &mut buf));

    // An idle frame advances the event clock; the next click restarts the run.
    h.at(Duration::from_secs_f32(5.0))
        .frame(|ui| body(ui, &mut buf));
    h.on_input(InputEvent::PointerPressed(PointerButton::Left));
    h.at(Duration::from_secs_f32(5.0))
        .frame(|ui| body(ui, &mut buf));
    let st = h.state::<TextEditState>(ed_id).unwrap().clone();
    assert_eq!(
        st.edit.caret.byte, 3,
        "pause resets the run to a single click"
    );
    assert_eq!(
        st.edit.selection, None,
        "no selection after the reset press"
    );
}

/// A double click takes the word under the pointer, not the one that starts at the byte it is
/// nearest: at 8 px a character past 8 px of padding, three quarters into the second `o` of
/// `foo-bar` is nearest byte 3 and still on `foo`, and a quarter into the `-` is on the dash. The
/// caret ends on the word's side of its end, so it stays on the word's row where one breaks there.
#[test]
fn a_double_click_takes_the_word_under_the_pointer() {
    let ed = WidgetId::from_hash("ed");
    for (x, word) in [(8.0 + 2.75 * 8.0, 0..3), (8.0 + 3.25 * 8.0, 3..4)] {
        let mut h = Harness::mono(NARROW);
        let mut buf = String::from("foo-bar");
        h.frame(Field::PADDED.scene(&mut buf));
        let at = h.point_in(ed, Vec2::new(x, 20.0));
        for _ in 0..2 {
            h.press(at, PointerButton::Left);
            h.frame(Field::PADDED.scene(&mut buf));
            h.release(PointerButton::Left);
            h.frame(Field::PADDED.scene(&mut buf));
        }
        let edit = &h.state::<TextEditState>(ed).unwrap().edit;
        assert_eq!(edit.caret, TextPos::upstream(word.end), "at {x}");
        assert_eq!(edit.selection_range(), Some(word), "at {x}");
    }
}
