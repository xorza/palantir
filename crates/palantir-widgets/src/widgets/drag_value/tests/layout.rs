//! The box the field keeps while editing, under scale and inside a caller's node.

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use glam::{UVec2, Vec2};

use crate::widgets::canvas::Canvas;
use crate::widgets::drag_value::DragValue;
use crate::widgets::drag_value::number_edit::DragValueState;
use crate::widgets::panel::Panel;
use palantir_core::{Align, Configure, Key, Rect, Size, Sizing, Spacing, TranslateScale, WidgetId};
use palantir_host::Harness;
use palantir_render::DrawnPaint;

#[test]
fn editing_a_long_value_holds_the_field_width() {
    let surface = UVec2::new(400, 120);
    let id = WidgetId::from_hash("dv-width");
    let v = 1.984_573_845_634_985_2_f64;

    // A `Hug` row lets the chip drive the width: the editor seeds the
    // full-precision value and must scroll within the chip's width.
    let render = |ui: &mut Ui, v: f64| {
        Panel::hstack()
            .id(WidgetId::from_hash("dv-row"))
            .size(Sizing::HUG)
            .show(ui, |ui| {
                DragValue::new(v)
                    .decimals(3)
                    .width(Sizing::fill(1.0))
                    .min_width(40.0)
                    .id(id)
                    .show(ui);
            });
    };

    let mut h = harness_kit::mono(surface);
    h.frame(|ui| render(ui, v));
    let display_w = h.layout_rect(id).unwrap().size.w;

    h.focus(id);
    h.key(Key::Enter);
    h.frame(|ui| render(ui, v));
    let edit_w = h.layout_rect(id).unwrap().size.w;

    // "1.985": five 8 px chars + 2 × 1.5 caret reserve + 2 × 12 padding + 2 × 1 border, above
    // the 40 px floor.
    assert_eq!(display_w, 40.0 + 3.0 + 24.0 + 2.0);
    assert_eq!(
        display_w, edit_w,
        "editing the full-precision value must not resize the field \
         (display {display_w}, edit {edit_w})"
    );
}

#[test]
fn editing_under_a_scaled_canvas_does_not_panic() {
    let surface = UVec2::new(400, 120);
    let id = WidgetId::from_hash("dv-zoom");
    let v = 1.984_573_845_634_985_2_f64;

    // A 0.5× parent halves the chip's rect to ~60 while `min_size` is 100: the
    // cap must read the logical width or `AxisSlot::resolve`'s `clamp(100, 60)` panics.
    let mut h = harness_kit::mono(surface);
    let draw = |ui: &mut Ui, v: f64| {
        Panel::zstack()
            .id(WidgetId::from_hash("dv-zoom-row"))
            .transform(TranslateScale::new(Vec2::ZERO, 0.5))
            .size((120.0, 60.0))
            .show(ui, |ui| {
                DragValue::new(v)
                    .decimals(3)
                    .width(Sizing::fill(1.0))
                    .min_width(100.0)
                    .id(id)
                    .show(ui);
            });
    };
    h.frame(|ui| draw(ui, v));
    h.focus(id);
    h.key(Key::Enter);
    h.frame(|ui| draw(ui, v));
}

/// Entering edit mode must not move, resize or re-place the widget. Chip and editor share one
/// `WidgetId`, so every positioning field of the caller's `Node` must carry across, each of which
/// moves the rect: on a canvas the position and the margin; in a 300 × 100 stack, which the field
/// fills less its margin, the 200 × 60 maximum, centered in the 288 × 84 left, at
/// `3 + (288 − 200) / 2` and `5 + (84 − 60) / 2`.
#[test]
fn entering_edit_mode_preserves_the_callers_node_placement() {
    const POS: Vec2 = Vec2::new(23.0, 11.0);
    let id = WidgetId::from_hash("configured-drag-value");
    let field = || {
        DragValue::new(1.5_f64)
            .id(id)
            .padding(Spacing::all(7.0))
            .margin(Spacing::new(3.0, 5.0, 9.0, 11.0))
            .align(Align::CENTER)
            .min_size(Size::new(40.0, 20.0))
            .max_size(Size::new(200.0, 60.0))
    };
    let canvas = |ui: &mut Ui| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(Sizing::FILL)
            .show(ui, |canvas| canvas.at(POS, |ui| field().show(ui)));
    };
    let stack = |ui: &mut Ui| {
        Panel::zstack()
            .id(WidgetId::from_hash("stack"))
            .size(Sizing::FILL)
            .show(ui, |ui| field().size(Sizing::FILL).show(ui));
    };
    let placed = |scene: &dyn Fn(&mut Ui)| {
        let mut h = harness_kit::mono(UVec2::new(300, 100));
        h.frame(scene);
        let chip = h.layout_rect(id).expect("the chip");
        h.focus(id);
        h.key(Key::Enter);
        h.frame(scene);
        assert!(
            matches!(
                h.state::<DragValueState>(id).unwrap(),
                DragValueState::Editing { .. }
            ),
            "the second frame recorded the editor",
        );
        let editor = h.layout_rect(id).expect("the editor");
        (chip, editor)
    };
    let (chip, editor) = placed(&canvas);
    assert_eq!(chip.min, POS + Vec2::new(3.0, 5.0));
    assert_eq!(chip, editor, "on a canvas");
    let (chip, editor) = placed(&stack);
    assert_eq!(chip, Rect::new(47.0, 17.0, 200.0, 60.0));
    assert_eq!(chip, editor, "in a stack");
}

/// Clicking into the field must not change its box. An unstyled `TextEdit`
/// inherits `theme.text_edit` padding, so the editor wears
/// `DragValueTheme::editor`, the chip's own looks and padding. Height moved; width is pinned to
/// the chip's last rect.
#[test]
fn entering_edit_mode_keeps_the_chips_box() {
    let id = WidgetId::from_hash("dv-box");
    let fps = 120_i64;
    let render = |ui: &mut Ui, v: i64| {
        Panel::hstack()
            .id(WidgetId::from_hash("dv-box-row"))
            .gap(8.0)
            .show(ui, |ui| {
                DragValue::new(v)
                    .range(24.0..=240.0)
                    .decimals(0)
                    .suffix(" fps")
                    .width(110.0)
                    .id(id)
                    .show(ui);
            });
    };

    let mut h = harness_kit::mono(UVec2::new(400, 120));
    h.frame(|ui| render(ui, fps));
    let chip = h.layout_rect(id).unwrap().size;

    h.focus(id);

    h.key(Key::Enter);
    h.frame(|ui| render(ui, fps));
    let editor = h.layout_rect(id).unwrap().size;

    assert_eq!(
        (chip.w, chip.h),
        (editor.w, editor.h),
        "entering edit mode resized the field (chip {chip:?}, editor {editor:?})",
    );
}

/// The suffix takes every form of text (borrowed, owned, interned, `fmt!`) and
/// each labels the chip the same; the interned form is copied out of the arena
/// while formatted into it.
#[test]
fn every_text_form_labels_the_same_suffix() {
    use palantir_core::TextInput;

    type Form = fn(&mut Ui) -> TextInput<'static>;
    let forms: [(&str, Form); 5] = [
        ("none", |_| TextInput::default()),
        ("borrowed", |_| " fps".into()),
        ("owned", |_| " fps".to_owned().into()),
        ("interned", |ui| ui.intern(" fps").into()),
        ("fmt", |ui| palantir_core::fmt!(ui, " {}", "fps").into()),
    ];
    let id = WidgetId::from_hash("dv-suffix");
    let widths = forms.map(|(label, form)| {
        let mut h = harness_kit::mono(UVec2::new(400, 120));
        let fps = 120_i64;
        for _ in 0..2 {
            h.frame(|ui| {
                Panel::hstack().auto_id().show(ui, |ui| {
                    let suffix = form(ui);
                    DragValue::new(fps)
                        .suffix(suffix)
                        .size(Sizing::HUG)
                        .id(id)
                        .show(ui);
                });
            });
        }
        (label, h.layout_rect(id).unwrap().size.w)
    });
    let [none, borrowed, rest @ ..] = widths;
    assert!(borrowed.1 > none.1, "premise: the suffix widens the chip");
    for (label, w) in rest {
        assert_eq!(w, borrowed.1, "{label}");
    }
}

#[test]
fn the_suffix_copy_leaves_with_the_chip() {
    use crate::widgets::drag_value::SuffixScratch;

    let id = WidgetId::from_hash("dv-leaving-suffix");
    let fps = 120_i64;
    let mut h = harness_kit::mono(UVec2::new(400, 120));
    h.frame(|ui| {
        let suffix = ui.intern(" fps");
        DragValue::new(fps).suffix(suffix).id(id).show(ui);
    });
    assert!(
        h.state::<SuffixScratch>(id).is_some(),
        "used while the chip records"
    );
    h.frame(|_| {});
    assert!(
        h.state::<SuffixScratch>(id).is_none(),
        "swept with the chip"
    );
}

/// The chip centers its value unless `text_align` places it: `0.50`, 32 px wide, in a chip of
/// 100 px. Each side keeps the 1 px border and 10 px of padding, and the right one 3 px more, which
/// its editor's caret takes.
#[test]
fn text_align_places_the_value_in_the_chip() {
    let id = WidgetId::from_hash("dv-align");
    for (align, x) in [
        (None, (100.0 - 32.0) / 2.0),
        (Some(Align::CENTER), (100.0 - 32.0) / 2.0),
        (Some(Align::LEFT), 1.0 + 10.0),
        (Some(Align::RIGHT), 100.0 - 1.0 - 10.0 - 3.0 - 32.0),
    ] {
        let mut h = harness_kit::mono(UVec2::new(200, 60));
        h.frame(|ui| {
            let chip = DragValue::new(0.5_f64).id(id).width(100.0).padding(10.0);
            match align {
                Some(align) => chip.text_align(align),
                None => chip,
            }
            .show(ui);
        });
        let value = glyphs(&h, id);
        assert_eq!((value.min.x, value.size.w), (x, 32.0), "{align:?}");
    }
}

/// Where the value of `id` is drawn.
fn glyphs(h: &Harness, id: WidgetId) -> Rect {
    let drawn = h.drawn(id).into_iter();
    let mut texts = drawn.filter(|drawn| matches!(drawn.paint, DrawnPaint::Text { .. }));
    texts.next().expect("the value paints").rect
}

/// The value's glyphs keep their place when the editor takes the chip's box, under every
/// alignment and with an authored padding: the chip keeps the caret reserve the editor keeps
/// around its glyphs, and the editor wears the chip's padding.
#[test]
fn entering_edit_mode_keeps_the_glyphs_in_place() {
    let id = WidgetId::from_hash("dv-glyphs");
    // Stock theme: padding (12, 4) inside a 1 px ring, so a 100 px chip holds its value in
    // 100 − 2 × 13 = 74 px from x = 13; an authored 6 px padding, 100 − 2 × 7 = 86 px from x = 7.
    // A 1.5 px caret reserves 3 px: after left- and right-aligned values, half on each side of
    // a centered one, which so keeps the box's center.
    let paddings = [(None, 13.0, 74.0), (Some(Spacing::all(6.0)), 7.0, 86.0)];
    for (padding, inset, inner) in paddings {
        for align in [Align::LEFT, Align::CENTER, Align::RIGHT] {
            let v = 189_i64;
            let render = |ui: &mut Ui, v: i64| {
                Panel::hstack().auto_id().show(ui, |ui| {
                    let chip = DragValue::new(v).text_align(align).width(100.0).id(id);
                    match padding {
                        Some(padding) => chip.padding(padding),
                        None => chip,
                    }
                    .show(ui);
                });
            };
            let mut h = Harness::new(UVec2::new(200, 60));
            h.prime(2, |ui| render(ui, v));
            let chip = glyphs(&h, id);
            h.focus(id);
            h.key(Key::Enter);
            h.prime(2, |ui| render(ui, v));
            assert!(
                matches!(
                    h.state::<DragValueState>(id),
                    Some(DragValueState::Editing { .. })
                ),
                "{padding:?} {align:?}: the editor shows",
            );
            let editor = glyphs(&h, id);

            let label = format!("{padding:?} {align:?}");
            let w = chip.size.w;
            let expected = if align == Align::LEFT {
                inset
            } else if align == Align::CENTER {
                inset + (inner - w) / 2.0
            } else {
                inset + inner - 3.0 - w
            };
            assert_eq!(chip.min.x, expected, "{label}: the chip's value");
            assert_eq!(chip.min, editor.min, "{label}: the glyphs moved on edit");
            assert_eq!(chip.size, editor.size, "{label}: the run changed on edit");
        }
    }
}
