use std::cell::Cell;

use crate::theme::Theme;
use crate::widgets::glyph::Glyph;
use crate::widgets::text_edit::tests::*;
use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
use palantir_core::widget::Recorder;
use palantir_core::{ColorScheme, TextStyle, WheelDelta};

/// A field 200 × 40, its padding 10 × 5 inside the theme's 1 px border, over 8 px characters: the
/// icon's square of a text line stands at the padding, centered on the line, and the text 6 px past
/// it. A press on the icon is one on the field, at the start of the text; one on the text places
/// the caret by the text's own start. Text wider than what the icon leaves pans, and the icon
/// stays.
#[test]
fn an_icon_stands_before_the_text_and_stays_as_it_pans() {
    let theme = TextEditTheme {
        gap: 6.0,
        ..Theme::stock(ColorScheme::Dark).widgets.text_edit
    };
    let id = WidgetId::from_hash("editor");
    let text = Cell::new(None::<TextStyle>);
    let record = |ui: &mut Ui, buf: &mut String| {
        field::live(ui, id, buf)
            .icon(Glyph::Painted(&|_, style| text.set(Some(*style))))
            .style(&theme)
            .font_size(16.0)
            .padding((10.0, 5.0))
            .size((200.0, 40.0))
            .show(ui);
    };
    let mut h = harness_kit::mono(SMALL);
    let mut buf = String::from("abcdef");
    h.frame(|ui| record(ui, &mut buf));
    let line = text.get().expect("the icon paints").line_height();
    let icon = Rect::new(11.0, 20.0 - line * 0.5, line, line);
    let start = 11.0 + line + 6.0;
    let block = FieldEdit::block_id(id);
    assert_eq!(h.layout_rect(id.with("icon")), Some(icon));
    assert_eq!(h.layout_rect(block).map(|rect| rect.min.x), Some(start));

    let caret = |h: &Harness| h.state::<TextEditState>(id).unwrap().edit.caret.byte;
    h.click(Vec2::new(start + 3.0 * 8.0 + 1.0, 20.0));
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(h.window().focused(), Some(id));
    assert_eq!(caret(&h), 3);
    h.click(icon.center());
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(h.window().focused(), Some(id));
    assert_eq!(caret(&h), 0);

    // The view is 200 − 11 − `start` wide, and a caret at the end of 800 px of text keeps its own
    // width clear on both sides of it, as in any field.
    let mut long = "a".repeat(100);
    h.frame(|ui| record(ui, &mut long));
    place_caret(&mut h, id, 100);
    h.prime(2, |ui: &mut Ui| record(ui, &mut long.clone()));
    let view = 200.0 - 11.0 - start;
    let pan = h.state::<TextEditState>(id).unwrap().view.scroll.offset();
    assert_eq!(pan, Vec2::new(800.0 + 2.0 * theme.caret_width - view, 0.0));
    assert_eq!(h.layout_rect(id.with("icon")), Some(icon));
}

/// A field that hugs its text is an icon and a gap wider with an icon, and as high.
#[test]
fn an_icon_widens_a_hugging_field() {
    let size = |iconed: bool| {
        let id = WidgetId::from_hash("editor");
        let line = Cell::new(0.0);
        let paint = |_: &mut Recorder, style: &TextStyle| line.set(style.line_height());
        let mut h = harness_kit::mono(SMALL);
        h.prime(2, |ui: &mut Ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                let mut field = TextEdit::new("abc").id(id);
                if iconed {
                    field = field.icon(Glyph::Painted(&paint));
                }
                field.show(ui);
            });
        });
        (h.layout_rect(id).unwrap().size, line.get())
    };
    let ((bare, _), (iconed, line)) = (size(false), size(true));
    let gap = Theme::stock(ColorScheme::Dark).widgets.text_edit.gap;
    assert_eq!(iconed.w, bare.w + line + gap);
    assert_eq!(iconed.h, bare.h);
}

/// The icon stands on the first line of a multi-line field, whose text starts at the top: 1 px of
/// border and 5 of padding down.
#[test]
fn an_icon_stands_on_the_first_line() {
    let id = WidgetId::from_hash("editor");
    let mut h = harness_kit::mono(UVec2::new(200, 120));
    h.prime(2, |ui: &mut Ui| {
        TextEdit::new("one two three four five six")
            .id(id)
            .icon(Glyph::Painted(&|_, _| ()))
            .multiline(true)
            .padding(5.0)
            .size((120.0, 100.0))
            .show(ui);
    });
    let [icon, block] = [id.with("icon"), FieldEdit::block_id(id)].map(|id| h.layout_rect(id));
    assert_eq!([icon, block].map(|rect| rect.unwrap().min.y), [6.0, 6.0]);
}

/// An icon that comes or goes over a field under edit gives its text another box in that frame, and
/// the caret, at the end of 800 px of text, stays at the end of the view: 200 less 2 × 11 wide with
/// no icon, and less the icon and its gap with one. A place the wheel leaves stands, turned in the
/// frame the icon comes too.
#[test]
fn an_icon_that_comes_or_goes_keeps_the_view() {
    let theme = TextEditTheme {
        gap: 6.0,
        ..Theme::stock(ColorScheme::Dark).widgets.text_edit
    };
    let id = WidgetId::from_hash("editor");
    let line = Cell::new(0.0);
    let record = |ui: &mut Ui, iconed: bool| {
        let paint = |_: &mut Recorder, style: &TextStyle| line.set(style.line_height());
        let mut text = "a".repeat(100);
        let mut field = field::live(ui, id, &mut text)
            .style(&theme)
            .font_size(16.0)
            .padding((10.0, 5.0))
            .size((200.0, 40.0));
        if iconed {
            field = field.icon(Glyph::Painted(&paint));
        }
        field.show(ui);
    };
    let pan = |h: &Harness| h.state::<TextEditState>(id).unwrap().view.scroll.offset().x;
    let mut h = harness_kit::mono(SMALL);
    h.frame(|ui| record(ui, false));
    h.click(h.center(id));
    h.frame(|ui| record(ui, false));
    h.key(Key::End);
    h.frame(|ui| record(ui, false));
    let at_end = |lead: f32| 800.0 + 2.0 * theme.caret_width - (200.0 - 22.0 - lead);
    assert_eq!(pan(&h), at_end(0.0));
    for iconed in [true, false] {
        h.frame(|ui| record(ui, iconed));
        let lead = if iconed { line.get() + 6.0 } else { 0.0 };
        assert_eq!(pan(&h), at_end(lead), "iconed: {iconed}");
    }

    h.scroll(id, WheelDelta::pixels(Vec2::new(-300.0, 0.0)));
    for iconed in [true, false] {
        h.frame(|ui| record(ui, iconed));
        assert_eq!(pan(&h), at_end(0.0) - 300.0, "iconed: {iconed}");
    }
}
