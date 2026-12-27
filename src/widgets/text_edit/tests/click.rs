use crate::primitives::input::focus_policy::FocusPolicy;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::shortcut::Shortcut;
use crate::widgets::text_edit::tests::*;

#[test]
fn typing_inserts_text_when_focused() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::new();
    let id = WidgetId::from_hash("editor");

    h.frame(Field::EDITOR.scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(id));

    h.type_text("hi");

    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(buf, "hi");
}

/// A field types what the press produced, not the key it names.
#[test]
fn a_field_types_the_text_a_press_produced() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::new();
    let id = WidgetId::from_hash("editor");

    h.frame(Field::EDITOR.scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(id));

    h.on_input(InputEvent::KeyDown {
        key: Key::Char('^'),
        repeat: false,
        physical: Key::Other,
        text: KeyText::new("^e"),
    });
    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(buf, "^e", "both characters land, from the one press");

    h.on_input(InputEvent::KeyDown {
        key: Key::Other,
        repeat: false,
        physical: Key::Other,
        text: KeyText::from_char('é'),
    });
    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(buf, "^eé", "an unnamed key still types what it produced");
}

/// A command chord types nothing, though macOS reports Cmd+A as text `"a"`.
#[test]
fn a_command_chord_types_nothing_it_reports() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::from("seed");
    let id = WidgetId::from_hash("editor");

    h.frame(Field::EDITOR.scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(id));

    h.hold_modifiers(Modifiers::CTRL);
    h.on_input(InputEvent::KeyDown {
        key: Key::Char('a'),
        repeat: false,
        physical: Key::Char('a'),
        text: KeyText::from_char('a'),
    });
    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(buf, "seed", "the chord selected, and typed nothing");
}

#[test]
fn keystrokes_ignored_when_not_focused() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::new();

    h.key(Key::Char('x'));

    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(buf, "", "unfocused TextEdit must not consume keystrokes");
    assert!(h.ui().focused().is_none());
}

#[test]
fn unrouted_keyboard_input_is_not_delivered_after_focus_changes() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::from("seed");
    let id = WidgetId::from_hash("editor");

    h.frame(Field::EDITOR.scene(&mut buf));
    assert!(h.ui().focused().is_none());
    assert!(!h.key_down(Key::Escape).repaint_requested);
    assert!(!h.key_down(Key::Char('s')).repaint_requested);

    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(id));
    h.frame(Field::EDITOR.scene(&mut buf));

    assert_eq!(buf, "seed", "unfocused text must be discarded on arrival");
    assert_eq!(
        h.ui().focused(),
        Some(id),
        "unfocused Escape must not blur a later focus target",
    );
}

#[test]
fn escape_blurs_focus() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::from("text");
    let id = WidgetId::from_hash("editor");

    h.frame(Field::EDITOR.scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(id));

    h.key(Key::Escape);
    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(h.ui().focused(), None);
}

#[test]
fn caret_clamps_after_external_buffer_shrink() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::from("hello");

    h.frame(Field::EDITOR.scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    h.key(Key::End);
    h.frame(Field::EDITOR.scene(&mut buf));

    buf = String::from("hi");
    h.key(Key::Char('!'));
    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(
        buf, "hi!",
        "clamping must keep insertion at end of shrunken buffer"
    );
}

#[test]
fn typed_text_inserts_at_caret_when_focused() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::new();

    h.frame(Field::EDITOR.scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));

    h.type_text("héllo");
    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(buf, "héllo");
}

#[test]
fn pointer_state_respects_pointer_left() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::new();

    h.frame(Field::EDITOR.scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    h.pointer_left();
    h.key(Key::Char('z'));

    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(buf, "z");
}

#[test]
fn pressed_button_does_not_route_to_textedit_under_default_policy() {
    let mut h = Harness::new(WIDE);
    let mut buf = String::new();

    h.frame(Field::EDITOR.with_button().scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(WidgetId::from_hash("editor")));

    h.frame(Field::EDITOR.with_button().scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("plain"), Vec2::new(20.0, 20.0)));
    assert_eq!(
        h.ui().focused(),
        None,
        "default ClearOnMiss drops focus when clicking a non-focusable Button",
    );

    h.key(Key::Char('x'));
    h.frame(Field::EDITOR.with_button().scene(&mut buf));
    assert_eq!(buf, "");
}

#[test]
fn pressed_button_under_preserve_policy_keeps_focus() {
    let mut h = Harness::new(WIDE);
    h.edit_settings(|settings| settings.focus_policy = FocusPolicy::PreserveOnMiss);
    let mut buf = String::new();

    h.frame(Field::EDITOR.with_button().scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    h.frame(Field::EDITOR.with_button().scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("plain"), Vec2::new(20.0, 20.0)));

    h.key(Key::Char('x'));
    h.frame(Field::EDITOR.with_button().scene(&mut buf));
    assert_eq!(buf, "x");
}

#[test]
fn pressed_button_pointer_jitter_does_not_steal_caret() {
    // Pointer movement while not pressed must not reset the caret.
    let mut h = Harness::new(WIDE);
    let mut buf = String::from("ab");

    h.frame(Field::EDITOR.scene(&mut buf));
    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    h.key(Key::End);
    h.frame(Field::EDITOR.scene(&mut buf));

    h.hover(Vec2::new(10.0, 20.0));
    h.key(Key::Char('!'));

    h.frame(Field::EDITOR.scene(&mut buf));
    assert_eq!(buf, "ab!");
}

#[test]
fn click_lands_caret_at_pressed_position() {
    // Mono fallback: 8 px per char plus the default 8 px left padding, so x=32 is caret 3.
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello world");

    h.frame(Field::PADDED.scene(&mut buf));
    h.press(
        h.point_in(WidgetId::from_hash("ed"), Vec2::new(32.0, 20.0)),
        PointerButton::Left,
    );

    h.frame(Field::PADDED.scene(&mut buf));
    h.key(Key::Char('X'));
    h.frame(Field::PADDED.scene(&mut buf));
    assert_eq!(buf, "helXlo world");

    // A key ends the press's drag, so the held button neither selects the X, which the next key
    // would replace, nor selects as the pointer moves on.
    h.frames_mut().request_frame();
    h.frame(Field::PADDED.scene(&mut buf));
    h.key(Key::Char('Y'));
    h.frame(Field::PADDED.scene(&mut buf));
    assert_eq!(buf, "helXYlo world");
    h.drag_to(h.point_in(WidgetId::from_hash("ed"), Vec2::new(64.0, 20.0)));
    h.frame(Field::PADDED.scene(&mut buf));
    h.key(Key::Char('Z'));
    h.frame(Field::PADDED.scene(&mut buf));
    assert_eq!(buf, "helXYZlo world");
    h.release(PointerButton::Left);
}

/// A key that leaves the caret, the selection and the text as they are leaves the drag going. A
/// copy mid-drag: byte 3 to byte 7, then on to byte 9, as 8 px per char past 8 px of padding
/// puts 32, 64 and 80 there, so a key replaces `lo wor`.
#[test]
fn a_copy_mid_drag_leaves_the_drag_going() {
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello world");
    let editor = WidgetId::from_hash("ed");
    h.frame(Field::PADDED.scene(&mut buf));
    h.press(
        h.point_in(editor, Vec2::new(32.0, 20.0)),
        PointerButton::Left,
    );
    h.frame(Field::PADDED.scene(&mut buf));
    h.drag_to(h.point_in(editor, Vec2::new(64.0, 20.0)));
    h.frame(Field::PADDED.scene(&mut buf));
    h.key(Shortcut::ctrl('C'));
    h.frame(Field::PADDED.scene(&mut buf));
    h.drag_to(h.point_in(editor, Vec2::new(80.0, 20.0)));
    h.frame(Field::PADDED.scene(&mut buf));
    h.key(Key::Char('Q'));
    h.frame(Field::PADDED.scene(&mut buf));
    assert_eq!(buf, "helQld");
    h.release(PointerButton::Left);
    let left = h.response_in(editor, Field::PADDED.scene(&mut buf)).left;
    assert!(!left.clicked(), "a drag across the text clicks nothing");
}

#[test]
fn click_uses_overridden_padding() {
    let pad = Some(Spacing::xy(24.0, 6.0));
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello world");

    h.frame(Field::PADDED.with_padding(pad).scene(&mut buf));
    h.press(
        h.point_in(WidgetId::from_hash("ed"), Vec2::new(32.0, 20.0)),
        PointerButton::Left,
    );

    h.frame(Field::PADDED.with_padding(pad).scene(&mut buf));
    h.key(Key::Char('X'));
    h.frame(Field::PADDED.with_padding(pad).scene(&mut buf));
    h.release(PointerButton::Left);

    assert_eq!(buf, "hXello world");
}

/// A drag selects from where its press landed, whatever selected meanwhile: pressed at 5, all
/// selected, then dragged to 7 is 5..7, where it grew the whole selection to 0..7.
#[test]
fn a_drag_selects_from_its_press() {
    let mut text = String::from("hello world");
    let mut state = EditState::default();
    let rules = EditRules {
        multiline: false,
        max_chars: None,
    };
    let mut editor = Editor::new(&mut text, &mut state, rules, Duration::ZERO);
    editor.press(TextPos::downstream(5), 1, CaretMove::Collapse);
    editor.select_all();
    editor.drag_to(TextPos::downstream(7));
    assert_eq!(state.selection_range(), Some(5..7));
}

#[test]
fn drag_select_continues_past_editor_bounds() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(WidgetId::from_hash("drag-ed"))
                .size((Sizing::fixed(280.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    }

    // While held, dragging outside the rect keeps extending the selection: it gates on
    // capture-based `held`, not hover-gated `pressed`.
    let edit_id = WidgetId::from_hash("drag-ed");

    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello world"); // 11 bytes

    h.frame(|ui| body(ui, &mut buf));

    h.press(
        h.point_in(edit_id, Vec2::new(22.0, 20.0)),
        PointerButton::Left,
    );
    h.frame(|ui| body(ui, &mut buf));
    let anchor = h.state::<TextEditState>(edit_id).unwrap().edit.caret.byte;
    assert!(
        anchor > 0 && anchor < buf.len(),
        "press should land mid-text (room to extend both ways), got {anchor}",
    );
    {
        let state = h.state::<TextEditState>(edit_id);
        assert_eq!(state.unwrap().edit.drag_anchor, Some(anchor));
        assert_eq!(
            state.unwrap().edit.selection,
            None,
            "a single press selects nothing yet"
        );
    }

    h.drag_to(Vec2::new(4000.0, 20.0));
    h.frame(|ui| body(ui, &mut buf));
    {
        let state = h.state::<TextEditState>(edit_id);
        assert_eq!(
            state.unwrap().edit.caret.byte,
            buf.len(),
            "caret rides to the clamped end past the right edge"
        );
        assert_eq!(
            state.unwrap().edit.selection,
            Some(anchor),
            "selection extends from the anchor — not lost"
        );
        assert_eq!(
            state.unwrap().edit.drag_anchor,
            Some(anchor),
            "anchor survives the out-of-bounds drag"
        );
    }

    h.drag_to(Vec2::new(-2000.0, 20.0));
    h.frame(|ui| body(ui, &mut buf));
    {
        let state = h.state::<TextEditState>(edit_id);
        assert_eq!(
            state.unwrap().edit.caret.byte,
            0,
            "caret clamps to 0 past the left edge"
        );
        assert_eq!(
            state.unwrap().edit.selection,
            Some(anchor),
            "still selected — the anchor held"
        );
    }

    h.pointer_left();
    h.frame(|ui| body(ui, &mut buf));
    {
        let state = h.state::<TextEditState>(edit_id);
        assert_eq!(
            state.unwrap().edit.selection,
            Some(anchor),
            "off-surface must not drop the selection"
        );
        assert_eq!(
            state.unwrap().edit.drag_anchor,
            Some(anchor),
            "off-surface must not drop the anchor"
        );
    }

    h.release(PointerButton::Left);
    h.frame(|ui| body(ui, &mut buf));
    {
        let state = h.state::<TextEditState>(edit_id);
        assert_eq!(
            state.unwrap().edit.selection,
            Some(anchor),
            "selection survives release"
        );
        assert_eq!(
            state.unwrap().edit.drag_anchor,
            None,
            "release clears the drag anchor"
        );
    }
}

#[test]
fn two_textedits_only_one_focused_at_a_time() {
    let mut h = Harness::new(WIDE);
    let mut a = String::new();
    let mut b = String::new();
    let id_a = WidgetId::from_hash("a");
    let id_b = WidgetId::from_hash("b");

    let body = |ui: &mut Ui, a: &mut String, b: &mut String| {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(a)
                .id(WidgetId::from_hash("a"))
                .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                .show(ui);
            TextEdit::new(b)
                .id(WidgetId::from_hash("b"))
                .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    };

    h.frame(|ui| body(ui, &mut a, &mut b));
    h.click(h.point_in(id_a, Vec2::new(50.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(id_a));

    h.key(Key::Char('1'));
    h.frame(|ui| body(ui, &mut a, &mut b));
    assert_eq!(a, "1");
    assert_eq!(b, "");

    h.click(h.point_in(id_b, Vec2::new(70.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(id_b));

    h.key(Key::Char('2'));
    h.frame(|ui| body(ui, &mut a, &mut b));
    assert_eq!(a, "1", "A's buffer untouched once focus moved to B");
    assert_eq!(b, "2");
}

#[test]
fn select_all_on_focus_gates_on_the_flag() {
    // Programmatic focus (DragValue click-to-edit): the flag selects the buffer.
    let mut h = Harness::new(WIDE);
    let mut on = String::from("1.985");
    let mut off = String::from("42.0");
    let on_id = WidgetId::from_hash("sa-on");
    let off_id = WidgetId::from_hash("sa-off");

    let render = |ui: &mut Ui, on: &mut String, off: &mut String| {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(on)
                .id(on_id)
                .select_all_on_focus(true)
                .size((Sizing::fixed(120.0), Sizing::fixed(40.0)))
                .show(ui);
            TextEdit::new(off)
                .id(off_id)
                .size((Sizing::fixed(120.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    };

    h.frame(|ui| render(ui, &mut on, &mut off));
    h.ui_mut().set_focus(on_id);
    h.frame(|ui| render(ui, &mut on, &mut off));
    {
        let state = h.state::<TextEditState>(on_id);
        assert_eq!(
            state.unwrap().edit.selection,
            Some(0),
            "flag on: focus selects from the start"
        );
        assert_eq!(
            state.unwrap().edit.caret.byte,
            "1.985".len(),
            "flag on: ...to the end of the buffer"
        );
    }

    h.ui_mut().set_focus(off_id);
    h.frame(|ui| render(ui, &mut on, &mut off));
    assert_eq!(
        h.state::<TextEditState>(off_id).unwrap().edit.selection,
        None,
        "flag off: focus leaves the selection untouched"
    );

    // A click past the text: the press puts a bare caret at the end, the release selects all.
    let selection = |h: &Harness| {
        let state = &h.state::<TextEditState>(on_id).unwrap().edit;
        (state.selection, state.caret.byte)
    };
    h.press(
        h.point_in(on_id, Vec2::new(110.0, 20.0)),
        PointerButton::Left,
    );
    h.frame(|ui| render(ui, &mut on, &mut off));
    assert_eq!(h.ui().focused(), Some(on_id));
    assert_eq!(selection(&h), (None, 5), "the press places a bare caret");
    h.release(PointerButton::Left);
    h.frame(|ui| render(ui, &mut on, &mut off));
    assert_eq!(selection(&h), (Some(0), 5), "the release selects all");

    // A drag from the end to the start keeps its anchor at 5, where select-all's is 0.
    h.ui_mut().set_focus(off_id);
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.advance_past_double_click();
    h.press(
        h.point_in(on_id, Vec2::new(110.0, 20.0)),
        PointerButton::Left,
    );
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.drag_to(h.point_in(on_id, Vec2::new(2.0, 20.0)));
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.release(PointerButton::Left);
    h.frame(|ui| render(ui, &mut on, &mut off));
    assert_eq!(
        selection(&h),
        (Some(5), 0),
        "the drag into the left padding keeps its own 5..0"
    );

    // A key taken mid-press acts on the press's caret, and the release keeps the result.
    h.ui_mut().set_focus(off_id);
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.advance_past_double_click();
    h.press(
        h.point_in(on_id, Vec2::new(110.0, 20.0)),
        PointerButton::Left,
    );
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.key(Key::Char('7'));
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.release(PointerButton::Left);
    h.frame(|ui| render(ui, &mut on, &mut off));
    assert_eq!(on, "1.9857", "the key typed at the press's caret");
    assert_eq!(selection(&h), (None, 6), "the release selected nothing");

    // Focus moved away mid-press: the release selects nothing in the field it left.
    h.ui_mut().set_focus(off_id);
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.advance_past_double_click();
    h.press(
        h.point_in(on_id, Vec2::new(110.0, 20.0)),
        PointerButton::Left,
    );
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.ui_mut().set_focus(off_id);
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.release(PointerButton::Left);
    h.frame(|ui| render(ui, &mut on, &mut off));
    assert_eq!(
        selection(&h),
        (None, 6),
        "the unfocused field selected nothing"
    );

    // The flag off: the same click leaves the bare caret the press placed.
    h.ui_mut().set_focus(on_id);
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.advance_past_double_click();
    h.click(h.point_in(off_id, Vec2::new(110.0, 20.0)));
    h.frame(|ui| render(ui, &mut on, &mut off));
    h.frame(|ui| render(ui, &mut on, &mut off));
    let state = &h.state::<TextEditState>(off_id).unwrap().edit;
    assert_eq!(
        (state.selection, state.caret.byte),
        (None, 4),
        "flag off: a click selects nothing"
    );
}

#[test]
fn caret_click_is_scale_invariant_under_zoom() {
    use crate::primitives::geometry::translate_scale::TranslateScale;

    // The same field fraction must hit the same glyph at any zoom; the click arrives post-transform.
    fn caret_at_scale(scale: f32) -> usize {
        let mut h = Harness::new(WIDE).with_fixture_font_size();
        let mut buf = String::from("abcdefghij");
        let id = WidgetId::from_hash("scaled-ed");
        let render = |ui: &mut Ui, buf: &mut String| {
            Panel::zstack()
                .id(WidgetId::from_hash("scale-row"))
                .transform(TranslateScale::new(Vec2::ZERO, scale))
                .size((Sizing::fixed(300.0), Sizing::fixed(60.0)))
                .show(ui, |ui| {
                    TextEdit::new(buf)
                        .id(id)
                        .size((Sizing::fixed(200.0), Sizing::fixed(40.0)))
                        .show(ui);
                });
        };
        h.frame(|ui| render(ui, &mut buf));
        h.press(h.point_in(id, Vec2::new(80.0, 20.0)), PointerButton::Left);
        h.frame(|ui| render(ui, &mut buf));
        h.state::<TextEditState>(id).unwrap().edit.caret.byte
    }

    let full = caret_at_scale(1.0);
    let zoomed_out = caret_at_scale(0.5);
    let zoomed_in = caret_at_scale(2.0);
    assert_eq!(full, 8, "80 px into the field lands after `abcdefgh`");
    assert_eq!(
        full, zoomed_out,
        "caret placement must be zoom-invariant (1x={full}, 0.5x={zoomed_out})"
    );
    assert_eq!(
        full, zoomed_in,
        "caret placement must be zoom-invariant (1x={full}, 2x={zoomed_in})"
    );
}

/// Focus and hover each answer "within" by the same ancestry walk; the pointer leaving ends
/// hover but keeps focus.
#[test]
fn focus_and_hover_within_follow_their_targets_ancestry() {
    let mut h = Harness::new(SMALL);
    let mut buf = String::new();
    let editor = WidgetId::from_hash("editor");
    let holder = WidgetId::from_hash("holder");
    let bystander = WidgetId::from_hash("bystander");
    let mut record = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::hstack().id(holder).show(ui, |ui| {
                TextEdit::new(&mut buf)
                    .id(editor)
                    .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                    .show(ui);
            });
            Panel::hstack()
                .id(bystander)
                .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                .show(ui, |_| {});
        });
    };

    h.frame(&mut record);
    assert!(
        !h.ui().is_focus_within(holder),
        "nothing focused → no ancestor owns focus"
    );

    h.click(h.point_in(WidgetId::from_hash("editor"), Vec2::new(50.0, 20.0)));
    assert_eq!(h.ui().focused(), Some(editor));
    assert!(h.ui().is_focus_within(editor), "self-inclusive");
    assert!(h.ui().is_focus_within(holder));
    assert!(!h.ui().is_focus_within(bystander));
    assert!(!h.ui().is_focus_within(WidgetId::from_hash("unrecorded")));
    assert!(h.ui().is_hover_within(editor), "self-inclusive");
    assert!(h.ui().is_hover_within(holder));
    assert!(!h.ui().is_hover_within(bystander));

    h.hover(Vec2::new(120.0, 20.0));
    h.frame(&mut record);
    assert!(
        !h.ui().is_hover_within(holder),
        "the pointer left the holder"
    );
    assert!(
        !h.ui().is_hover_within(bystander),
        "nothing sensed is hovered"
    );
    assert!(h.ui().is_focus_within(holder), "focus stays where it was");
}

/// A tap (press and release fed together) places the caret; the press lands a frame before its release.
#[test]
fn a_tap_places_the_caret() {
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello");
    let edit_id = WidgetId::from_hash("ed");
    h.prime(2, Field::PADDED.scene(&mut buf));
    h.ui_mut().set_focus(edit_id);
    h.key(Key::End);
    h.frame(Field::PADDED.scene(&mut buf));
    assert_eq!(
        h.state::<TextEditState>(edit_id).unwrap().edit.caret.byte,
        5
    );

    // Mono, 8 px per char: x = inner.min + 14 is 1.75 glyphs in, so caret 2.
    let rect = h.layout_rect(edit_id);
    let inner_left = h.ui().theme().text_edit.defaults.padding.left();
    let mid = rect.unwrap().size.h * 0.5;
    h.click(h.point_in(edit_id, Vec2::new(inner_left + 14.0, mid)));
    h.frame(Field::PADDED.scene(&mut buf));
    assert_eq!(
        h.state::<TextEditState>(edit_id).unwrap().edit.caret.byte,
        2
    );

    // Shift held, a tap at inner.min + 30 extends from 2: selection 2..4.
    h.hold_modifiers(Modifiers::SHIFT);
    h.click(h.point_in(edit_id, Vec2::new(inner_left + 30.0, mid)));
    h.frame(Field::PADDED.scene(&mut buf));
    let edit = &h.state::<TextEditState>(edit_id).unwrap().edit;
    assert_eq!(
        (edit.selection, edit.caret.byte),
        (Some(2), 4),
        "Shift+tap extends"
    );
}
