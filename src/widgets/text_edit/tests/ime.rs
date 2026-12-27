//! IME composition in a field, and the field asking for IME text while focused.

use glam::{UVec2, Vec2};

use crate::common::span::Span;
use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::sizing::Sizing;
use crate::scene::layer::Layer;
use crate::shape::geometry::box_geometry::BoxGeometry;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::record::ShapeRecord;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::tests::{SMALL, block_of};
use crate::widgets::text_edit::{TextEdit, TextEditState};

fn field() -> WidgetId {
    WidgetId::from_hash("ime-edit")
}

fn record(ui: &mut Ui, buf: &mut String) {
    TextEdit::live(ui, field(), buf).show(ui);
}

fn painted(h: &Harness, caret_width: f32) -> (String, usize) {
    let node = h.node_of(field()).expect("recorded").node;
    let block = block_of(h.ui(), node);
    let text = h.ui().record_store().text.interned();
    let mut shown = String::new();
    let mut underlines = 0;
    for shape in h.ui().tree(Layer::Main).shapes_of(block) {
        match shape {
            ShapeRecord::Text { text: run, .. } => shown.push_str(text.resolve(run.span)),
            ShapeRecord::Closed {
                geometry:
                    ClosedGeometry::Box(BoxGeometry {
                        local_rect: Some(rect),
                        ..
                    }),
                paint: ClosedPaint::Fill(LoweredPaint { .. }),
            } if rect.size.h == caret_width && rect.size.w > caret_width => underlines += 1,
            _ => {}
        }
    }
    (shown, underlines)
}

fn focused_at(text: &str, back: usize) -> (Harness, String) {
    focused_in(Harness::new(SMALL), text, back)
}

fn focused_in(mut h: Harness, text: &str, back: usize) -> (Harness, String) {
    let mut buf = String::from(text);
    h.frame(|ui| record(ui, &mut buf));
    h.ui_mut().set_focus(field());
    h.frame(|ui| record(ui, &mut buf));
    h.key(Key::End);
    h.frame(|ui| record(ui, &mut buf));
    for _ in 0..back {
        h.key(Key::ArrowLeft);
        h.frame(|ui| record(ui, &mut buf));
    }
    (h, buf)
}

/// A composition shows spliced in and underlined; the buffer changes only on commit.
#[test]
fn a_composition_shows_in_place_and_types_on_commit() {
    let caret_width = Theme::stock(ColorScheme::Dark).text_edit.caret_width;
    let (mut h, mut buf) = focused_at("abcd", 2);
    h.on_input(InputEvent::ImePreedit(ImePreedit {
        text: "かな",
        cursor: Some(Span::new(6, 0)),
    }));
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(buf, "abcd", "a composition types nothing");
    assert_eq!(painted(&h, caret_width), ("abかなcd".to_owned(), 1));

    h.insert_text("仮名");
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(buf, "ab仮名cd");
    assert_eq!(painted(&h, caret_width), ("ab仮名cd".to_owned(), 0));
}

/// A composition shows what its commit types: no control character, and in a single-line field a
/// space for a run of line breaks, so the field keeps its height. The input method's cursor keeps its
/// place in the text: the caret, after `ab` at rest, stands 8 px further for each character the
/// composition shows before the cursor.
#[test]
fn a_composition_shows_what_its_commit_types() {
    let caret_width = Theme::stock(ColorScheme::Dark).text_edit.caret_width;
    // (preedit, its cursor's byte, single line: shown and characters the caret moves past,
    // multiline: shown)
    for (text, cursor, single, caret_chars, multi) in [
        ("x\ny", Some(2), "abxycd", 1.0, "abxycd"),
        ("x\ty", None, "abxycd", 2.0, "abxycd"),
        (
            "x\u{2028}\u{2029}y",
            Some(4),
            "abx ycd",
            2.0,
            "abx\u{2028}\u{2029}ycd",
        ),
        ("\n", None, "abcd", 0.0, "abcd"),
    ] {
        for (multiline, want) in [(false, single), (true, multi)] {
            let at = format!("{text:?}, multiline {multiline}");
            let record = |ui: &mut Ui, buf: &mut String| {
                TextEdit::live(ui, field(), buf)
                    .multiline(multiline)
                    .show(ui);
            };
            let (mut h, mut buf) = focused_in(Harness::mono(SMALL), "abcd", 2);
            h.frame(|ui| record(ui, &mut buf));
            let height = h.rect(field()).unwrap().size.h;
            let caret_x = |h: &Harness| h.ui().ime_area().expect("focused").min.x;
            let rest = caret_x(&h);
            h.on_input(InputEvent::ImePreedit(ImePreedit {
                text,
                cursor: cursor.map(|at| Span::new(at, 0)),
            }));
            h.frame(|ui| record(ui, &mut buf));
            assert_eq!(painted(&h, caret_width).0, want, "{at}");
            if !multiline {
                assert_eq!(h.rect(field()).unwrap().size.h, height, "{at}");
                assert_eq!(caret_x(&h), rest + caret_chars * 8.0, "{at}");
            }
            h.insert_text(text);
            h.frame(|ui| record(ui, &mut buf));
            assert_eq!(buf, want, "{at}: committed");
        }
    }
}

/// A click while composing lands where it was aimed on the run the field painted. `abかなcd` takes
/// 8 px a character past 8 px of padding: the edge after `c`, five characters in, is byte 3 of
/// `abcd`, one inside the preedit is byte 2, where it is spliced in, and one before it is its own.
/// Behind an `é` committed in its own frame, the click reads the new text: five characters into
/// `abécd` is byte 6.
#[test]
fn a_click_while_composing_lands_in_the_buffer() {
    for (chars, committed, caret) in [
        (5.0, None, 3),
        (3.0, None, 2),
        (3.75, None, 2),
        (4.25, None, 2),
        (1.0, None, 1),
        (5.0, Some("é"), 6),
    ] {
        let (mut h, mut buf) = focused_in(Harness::mono(SMALL), "abcd", 2);
        h.on_input(InputEvent::ImePreedit(ImePreedit {
            text: "かな",
            cursor: None,
        }));
        h.frame(|ui| record(ui, &mut buf));
        if let Some(text) = committed {
            h.insert_text(text);
        }
        let at = h.point_in(field(), Vec2::new(8.0 + chars * 8.0, 10.0));
        h.press(at, PointerButton::Left);
        h.frame(|ui| record(ui, &mut buf));
        let edit = &h.state::<TextEditState>(field()).unwrap().edit;
        assert_eq!(
            edit.caret.byte, caret,
            "{chars} characters in, {committed:?}"
        );
    }
}

/// A drag while composing only places the caret, as the field shows no selection the commit would
/// replace: "hello" composing "n", pressed at its start and dragged past three characters, commits
/// "ni" there and loses nothing.
#[test]
fn a_drag_while_composing_selects_nothing() {
    let (mut h, mut buf) = focused_in(Harness::mono(SMALL), "hello", 0);
    h.on_input(InputEvent::ImePreedit(ImePreedit {
        text: "n",
        cursor: None,
    }));
    // The second frame has the width the composition grew the field to.
    h.prime(2, |ui| record(ui, &mut buf));
    h.press(
        h.point_in(field(), Vec2::new(8.0, 10.0)),
        PointerButton::Left,
    );
    h.frame(|ui| record(ui, &mut buf));
    h.drag_to(h.point_in(field(), Vec2::new(8.0 + 4.0 * 8.0, 10.0)));
    h.frame(|ui| record(ui, &mut buf));
    let edit = &h.state::<TextEditState>(field()).unwrap().edit;
    assert_eq!((edit.caret.byte, edit.selection), (0, None));
    h.release(PointerButton::Left);
    h.frame(|ui| record(ui, &mut buf));
    h.insert_text("ni");
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(buf, "nihello");
}

/// A composition starting over a selection deletes it once; later preedits delete nothing.
#[test]
fn a_composition_starting_over_a_selection_deletes_it() {
    let (mut h, mut buf) = focused_at("hello", 0);
    h.hold_modifiers(Modifiers::CTRL);
    h.key(Key::Char('a'));
    h.frame(|ui| record(ui, &mut buf));
    h.hold_modifiers(Modifiers::NONE);
    for text in ["x", "xy"] {
        h.on_input(InputEvent::ImePreedit(ImePreedit { text, cursor: None }));
        h.frame(|ui| record(ui, &mut buf));
        assert_eq!(buf, "", "{text}: the selection went, and only it");
    }
}

/// While focused the field asks for IME text with its caret in screen space; it stops when focus
/// leaves.
#[test]
fn a_focused_field_asks_for_ime_at_its_caret() {
    let caret_width = Theme::stock(ColorScheme::Dark).text_edit.caret_width;
    let (mut h, mut buf) = focused_at("abcd", 0);
    h.frame(|ui| record(ui, &mut buf));
    let area = h.ui().ime_area().expect("a focused field asks");
    let field_rect: Rect = h.ui().response_for(field()).rect.expect("arranged");
    assert!(
        field_rect.contains_rect(area),
        "{area:?} inside {field_rect:?}"
    );
    assert_eq!(area.size.w, caret_width);

    // A caller that shortens the buffer moves the caret with no input, so one record pass both
    // follows it back and asks for the area where the caret paints after the follow.
    let narrow = |ui: &mut Ui, buf: &mut String| {
        TextEdit::live(ui, field(), buf)
            .size((Sizing::fixed(60.0), Sizing::HUG))
            .show(ui);
    };
    h.frame(|ui| narrow(ui, &mut buf));
    h.type_text("efghijklmnop");
    h.frame(|ui| narrow(ui, &mut buf));
    buf.truncate(2);
    h.frame(|ui| narrow(ui, &mut buf));
    let area = h.ui().ime_area().expect("a focused field asks");
    let field_rect: Rect = h.ui().response_for(field()).rect.expect("arranged");
    assert!(
        field_rect.contains_rect(area),
        "{area:?} inside {field_rect:?}"
    );

    h.ui_mut().clear_focus();
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(
        h.ui().ime_area(),
        None,
        "an unfocused field asks for nothing"
    );
}

/// The area stands at the caret where the frame that moves the field lays it out, in one pass: down
/// by a gap that opens above, left with the edge of a window that narrows, and in a zoomed
/// ancestor's scale.
#[test]
fn the_ime_area_follows_the_field_in_the_frame_that_moves_it() {
    let (mut h, mut buf) = focused_in(Harness::mono(UVec2::new(600, 400)), "abcd", 0);
    let mut shown = |width: u32, gap: f32, zoom: f32| {
        h.resize(UVec2::new(width, 400));
        let mut passes = 0;
        h.frame(|ui| {
            passes += 1;
            Panel::vstack()
                .auto_id()
                .size(Sizing::FILL)
                .padding((0.0, gap, 0.0, 0.0))
                .transform(TranslateScale::from_scale(zoom))
                .show(ui, |ui| {
                    TextEdit::live(ui, field(), &mut buf)
                        .size((Sizing::fixed(100.0), Sizing::fixed(30.0)))
                        .align(Align::RIGHT)
                        .show(ui);
                });
        });
        (h.ui().ime_area().expect("a focused field asks"), passes)
    };
    let _ = shown(600, 0.0, 1.0);
    let (rest, _) = shown(600, 0.0, 1.0);
    for (width, gap, zoom, min, scale) in [
        (600, 100.0, 1.0, rest.min + Vec2::new(0.0, 100.0), 1.0),
        (500, 100.0, 1.0, rest.min + Vec2::new(-100.0, 100.0), 1.0),
        (600, 0.0, 0.5, rest.min * 0.5, 0.5),
        (600, 0.0, 1.0, rest.min, 1.0),
    ] {
        let size = rest.size.scaled_by(scale);
        let want = (Rect { min, size }, 1);
        assert_eq!(shown(width, gap, zoom), want, "{width}, {gap}, {zoom}");
    }
}
