use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::scroll_targets::ScrollTargets;
use crate::ui::recorder::Recording;
use crate::widgets::block::Block;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::text_edit::tests::*;
use std::fmt::Write;

/// Fixed-size editor: scroll stays at zero while text fits, grows to keep the caret visible on
/// overflow, and snaps back when the caret returns home. Mono fallback (8 px/char at 16 px
/// font, 1.5 px caret). Inner width is `280 - 2*(8 + 1)` = 262 px: theme padding 8 px plus the
/// 1 px stroke that `Tree::open_node` folds into padding.
#[test]
fn scroll_keeps_caret_inside_visible_inner_rect() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(WidgetId::from_hash("scroll-ed"))
                .size((Sizing::fixed(280.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    }

    let edit_id = WidgetId::from_hash("scroll-ed");

    let mut h = Harness::mono(NARROW);

    let mut buf = String::from("hello");
    h.frame(|ui| body(ui, &mut buf));
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, s| s.edit.caret = TextPos::downstream(5));
    h.frame(|ui| body(ui, &mut buf));
    let scroll = h
        .state::<TextEditState>(edit_id)
        .unwrap()
        .view
        .scroll
        .offset();
    assert_eq!(scroll, Vec2::ZERO, "text fits — no scroll");

    // Long text: caret at end (100) -> x = 800 px. The trailing clamp leaves a
    // caret-width sliver: scroll.x = (800 + 1.5) - (262 - 1.5) = 541.
    let mut long = "a".repeat(100);
    h.frame(|ui| body(ui, &mut long));
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, s| s.edit.caret = TextPos::downstream(100));
    h.frame(|ui| body(ui, &mut long));
    let scroll = h
        .state::<TextEditState>(edit_id)
        .unwrap()
        .view
        .scroll
        .offset();
    assert_eq!(scroll.x, 541.0, "scroll.x = {}", scroll.x);
    assert_eq!(scroll.y, 0.0, "single-line never scrolls y");

    // Caret home: scroll.x snaps back to show the text start.
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, s| s.edit.caret = TextPos::downstream(0));
    h.frame(|ui| body(ui, &mut long));
    let scroll = h
        .state::<TextEditState>(edit_id)
        .unwrap()
        .view
        .scroll
        .offset();
    assert_eq!(scroll.x, 0.0, "scroll snaps to 0 when caret moves home");
}

/// A `Hug`-width single-line editor shows its whole text as it grows, with no permanent left
/// clip. Pins that the editor reserves the caret sliver in its desired width, and that
/// `update_scroll` upper-clamps `scroll.x` to the content end so the transient scroll from the
/// one-frame-stale rect settles to zero. Mono fallback as above.
#[test]
fn hug_width_editor_shows_full_text_after_growth() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(WidgetId::from_hash("hug-ed"))
                .size((Sizing::HUG, Sizing::fixed(40.0)))
                .show(ui);
        });
    }

    let edit_id = WidgetId::from_hash("hug-ed");

    let mut h = Harness::mono(WIDE);

    let mut buf = String::from("1");
    h.frame(|ui| body(ui, &mut buf));
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, s| s.edit.caret = TextPos::downstream(1));
    h.frame(|ui| body(ui, &mut buf));

    // Grow the buffer with the caret pinned at the end. The first frame sees last
    // frame's narrower rect and scrolls left chasing the caret: the transient.
    buf.push_str("2345");
    h.ui_mut().with_state::<TextEditState, _>(edit_id, |_, s| {
        s.edit.caret = TextPos::downstream(buf.len());
    });
    h.frame(|ui| body(ui, &mut buf));
    // Settle: the widened rect is now visible to update_scroll.
    h.frame(|ui| body(ui, &mut buf));

    let scroll = h
        .state::<TextEditState>(edit_id)
        .unwrap()
        .view
        .scroll
        .offset();
    assert_eq!(
        scroll.x, 0.0,
        "hug editor must show its whole text (no left clip); scroll.x = {}",
        scroll.x,
    );
}

/// After horizontal scroll, clicking the widget's left edge must hit the byte visibly there, not
/// byte 0: the input pass adds `state.scroll` back into hit-test coords.
#[test]
fn click_hit_test_compensates_for_scroll() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(WidgetId::from_hash("hit-ed"))
                .size((Sizing::fixed(280.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    }

    let edit_id = WidgetId::from_hash("hit-ed");

    let mut h = Harness::mono(NARROW);
    let mut buf = "a".repeat(100);

    h.frame(|ui| body(ui, &mut buf));
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, s| s.edit.caret = TextPos::downstream(100));
    h.frame(|ui| body(ui, &mut buf));
    // Scrolled to the end: 100 mono glyphs of 8 px plus the 1.5 px caret room
    // at each end, past the 280 - 2 × 9 = 262 px inner rect.
    let scroll_x = h
        .state::<TextEditState>(edit_id)
        .unwrap()
        .view
        .scroll
        .offset()
        .x;
    assert_eq!(scroll_x, 800.0 + 2.0 * 1.5 - 262.0);

    // Click 11 px in, 2 px into the inner rect. With scroll compensation the
    // hit-test sees the nearest glyph boundary to (541 + 2) / 8 = 67.9, 68; without, byte 0.
    h.press(Vec2::new(11.0, 20.0), PointerButton::Left);
    h.frame(|ui| body(ui, &mut buf));
    h.release(PointerButton::Left);
    h.frame(|ui| body(ui, &mut buf));

    let caret = h.state::<TextEditState>(edit_id).unwrap().edit.caret.byte;
    assert_eq!(caret, 68, "the byte visibly at the left edge");
}

/// The wheel pans a multi-line editor whose content overflows, and the caret does not drag the
/// view back. Pins that the node carries a wheel sense and that caret-follow is conditional.
///
/// Mono wraps by character count: ~600 chars over a ~33-char line is ~18 wrapped lines at 16 px,
/// past the ~87 px inner height of a 100 px editor.
#[test]
fn wheel_pans_a_multiline_editor_and_the_caret_does_not_snap_it_back() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(WidgetId::from_hash("wheel-ed"))
                .multiline(true)
                .padding(10.0)
                .size((Sizing::fixed(280.0), Sizing::fixed(100.0)))
                .show(ui);
        });
    }

    let edit_id = WidgetId::from_hash("wheel-ed");

    let mut h = Harness::mono(NARROW);
    let mut buf = String::new();
    for i in 0..100 {
        writeln!(buf, "line{i}").unwrap();
    }

    // Caret at the top, so a caret-follow would pull the view to zero.
    h.frame(|ui| body(ui, &mut buf));
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, s| s.edit.caret = TextPos::downstream(0));
    h.frame(|ui| body(ui, &mut buf));
    assert_eq!(
        h.state::<TextEditState>(edit_id)
            .unwrap()
            .view
            .scroll
            .offset()
            .y,
        0.0,
        "precondition: caret at the top holds the view at the top",
    );

    h.scroll_pixels(Vec2::new(140.0, 50.0), Vec2::new(0.0, 48.0));
    h.frame(|ui| body(ui, &mut buf));
    let scrolled = h
        .state::<TextEditState>(edit_id)
        .unwrap()
        .view
        .scroll
        .offset()
        .y;
    assert!(
        scrolled > 0.0,
        "wheel over a multi-line editor must pan it; scroll.y = {scrolled}",
    );

    // A page per notch pans a page of the text's view, inside the padding, and not of the
    // 100 px box. The chrome's 1 px stroke folds into the 10 px padding, so the view is
    // 100 − 2 × 11 = 78: 0.875 × 78 = 68.25 against 78 − 40 = 38.
    h.on_input(InputEvent::Scroll(WheelDelta {
        notches: Vec2::new(0.0, 1.0),
        lines: Vec2::ZERO,
        pages: Vec2::new(0.0, 1.0),
        ..WheelDelta::ZERO
    }));
    h.frame(|ui| body(ui, &mut buf));
    let paged = h
        .state::<TextEditState>(edit_id)
        .unwrap()
        .view
        .scroll
        .offset()
        .y;
    assert_eq!(paged - scrolled, 68.25);
    let scrolled = paged;

    // A frame with no input leaves the view where the wheel put it.
    h.frame(|ui| body(ui, &mut buf));
    assert_eq!(
        h.state::<TextEditState>(edit_id)
            .unwrap()
            .view
            .scroll
            .offset()
            .y,
        scrolled,
        "an idle frame must not drag the view back to the caret",
    );

    // Moving the caret *does* pull the view back: the wheel didn't disable it.
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, s| s.edit.caret = TextPos::downstream(0));
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, s| s.edit.caret = TextPos::downstream(1));
    h.frame(|ui| body(ui, &mut buf));
    assert_eq!(
        h.state::<TextEditState>(edit_id)
            .unwrap()
            .view
            .scroll
            .offset()
            .y,
        0.0,
        "a caret move must scroll it back into view",
    );
}

/// Each wheel axis goes to the topmost row that pans it, as in browser scroll chaining. A
/// single-line field pans only x: vertical wheel scrolls the page behind it.
#[test]
fn a_vertical_wheel_over_a_field_scrolls_the_page_behind_it() {
    let page = WidgetId::from_hash("page");
    let edit_id = WidgetId::from_hash("chained-ed");
    let body = |ui: &mut Ui, buf: &mut String| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Scroll::vertical()
                .id(page)
                .size((Sizing::fixed(300.0), Sizing::fixed(200.0)))
                .show(ui, |ui| {
                    TextEdit::new(buf)
                        .id(edit_id)
                        .size((Sizing::fixed(280.0), Sizing::fixed(40.0)))
                        .show(ui);
                    Block::new()
                        .id_salt("filler")
                        .size((Sizing::fixed(280.0), Sizing::fixed(600.0)))
                        .show(ui);
                });
        });
    };
    let mut h = Harness::mono(NARROW);
    // 100 glyphs at 8 px overflow the 262 px inner width.
    let mut long = "a".repeat(100);
    h.prime(2, |ui| body(ui, &mut long));
    h.hover(Vec2::new(50.0, 20.0));
    assert_eq!(
        h.ui().input().scroll_targets(),
        ScrollTargets {
            x: Some(edit_id),
            y: Some(page),
        },
    );

    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, 10.0))));
    h.frame(|ui| body(ui, &mut long));
    assert_eq!(
        h.state::<ScrollState>(page).unwrap().offset(),
        Vec2::new(0.0, 10.0)
    );
    assert_eq!(
        h.state::<TextEditState>(edit_id)
            .unwrap()
            .view
            .scroll
            .offset(),
        Vec2::ZERO
    );

    // The page moved the field up 10 px, to y -10..30, so (50, 20) is still on it.
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(30.0, 0.0))));
    h.frame(|ui| body(ui, &mut long));
    assert_eq!(
        h.state::<ScrollState>(page).unwrap().offset(),
        Vec2::new(0.0, 10.0)
    );
    assert_eq!(
        h.state::<TextEditState>(edit_id)
            .unwrap()
            .view
            .scroll
            .offset(),
        Vec2::new(30.0, 0.0),
    );
}

/// With no row under the pointer that pans y, a single-line field takes a plain
/// vertical wheel turn as horizontal movement (done by routing; the field reads
/// only x). A field whose text fits senses no wheel axis.
#[test]
fn a_lone_field_with_overflowing_text_pans_on_a_vertical_wheel() {
    let edit_id = WidgetId::from_hash("lone-ed");
    let body = |ui: &mut Ui, buf: &mut String| {
        Panel::vstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(edit_id)
                .size((Sizing::fixed(280.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    };
    let mut h = Harness::mono(NARROW);
    let mut short = String::from("hello");
    h.prime(2, |ui| body(ui, &mut short));
    h.hover(Vec2::new(50.0, 20.0));
    assert_eq!(
        h.ui().input().scroll_targets(),
        ScrollTargets::default(),
        "five glyphs fit, so the field leaves the wheel to what is behind it",
    );

    let mut long = "a".repeat(100);
    h.prime(2, |ui| body(ui, &mut long));
    assert_eq!(
        h.ui().input().scroll_targets(),
        ScrollTargets {
            x: Some(edit_id),
            y: None,
        },
    );
    // One line a notch; a swipe never turns.
    for (turn, x) in [
        (WheelDelta::pixels(Vec2::new(0.0, 50.0)), 0.0),
        (WheelDelta::notches(Vec2::new(0.0, 1.0)), 19.203125),
    ] {
        h.on_input(InputEvent::Scroll(turn));
        h.frame(|ui| body(ui, &mut long));
        let state = h.state::<TextEditState>(edit_id).unwrap();
        assert_eq!(state.view.scroll.offset(), Vec2::new(x, 0.0), "{turn:?}");
    }
}

/// The box of a field narrows in the frame that types into it, as a block beside it appears: the
/// caret, brought into sight for the wider box, is brought in again. The field fills a row of
/// 280 px, 262 inside its padding and stroke, and the 101 chars are 808 px, so the caret's end lies
/// at 809.5 less the 260.5 shown: 549. The block of 40 px makes that 589. A view the wheel moved
/// away stays where it is as the box changes.
#[test]
fn a_caret_stays_in_sight_as_the_box_narrows() {
    let id = WidgetId::from_hash("narrowing");
    let body = |ui: &mut Ui, buf: &mut String, wide: bool| {
        Panel::hstack()
            .auto_id()
            .size((Sizing::fixed(280.0), Sizing::HUG))
            .show(ui, |ui| {
                TextEdit::new(buf)
                    .id(id)
                    .size((Sizing::FILL, Sizing::fixed(40.0)))
                    .show(ui);
                if !wide {
                    Block::new().auto_id().size((40.0, 40.0)).show(ui);
                }
            });
    };
    let offset = |h: &Harness| h.state::<TextEditState>(id).unwrap().view.scroll.offset().x;

    let mut h = Harness::mono(NARROW);
    let mut buf = "a".repeat(100);
    h.frame(|ui| body(ui, &mut buf, true));
    h.ui_mut().set_focus(id);
    h.key(Key::End);
    h.frame(|ui| body(ui, &mut buf, true));
    assert_eq!(offset(&h), 541.0, "premise");
    h.key(Key::Char('a'));
    h.frame(|ui| {
        let wide = buf.len() <= 100;
        body(ui, &mut buf, wide);
    });
    h.frame(|ui| body(ui, &mut buf, false));
    assert_eq!(offset(&h), 589.0);

    h.hover(id);
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        -5000.0, 0.0,
    ))));
    h.frame(|ui| body(ui, &mut buf, false));
    assert_eq!(offset(&h), 0.0, "premise: the wheel moved it");
    h.frame(|ui| body(ui, &mut buf, true));
    h.frame(|ui| body(ui, &mut buf, false));
    h.frame(|ui| body(ui, &mut buf, false));
    assert_eq!(offset(&h), 0.0, "the wheel's place stands");
}
