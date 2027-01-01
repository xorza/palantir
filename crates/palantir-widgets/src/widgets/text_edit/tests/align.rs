//! Tests for `TextEdit::text_align` and per-mode default alignment. Mono fallback: 8 px/char at
//! 16 px font, line height 19.203125 (`round(19.2 × 64) / 64`). Editor 280×40, padding (8, 4) plus
//! 1 px stroke folded in: effective (9, 5), inner rect 262×30.

use crate::widgets::canvas::Canvas;
use palantir_core::Size;

use crate::widgets::text_edit::tests::*;
use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
use palantir_core::{Align, PointerButton, TranslateScale};

const EDIT_W: f32 = 280.0;
const EDIT_H: f32 = 40.0;
/// Theme padding (8, 4) plus chrome stroke (1), folded as the encoder's clip and TextEdit do.
const PAD_L: f32 = 9.0;
const PAD_T: f32 = 5.0;
/// Default `TextEditTheme::caret_width`; a single line reserves twice it, after left- and
/// right-aligned glyphs and half on each side of centered ones.
const CARET_W: f32 = 1.5;
const INNER_W: f32 = EDIT_W - 2.0 * PAD_L; // 262
const INNER_H: f32 = EDIT_H - 2.0 * PAD_T; // 30
const ALIGN_W: f32 = INNER_W - 2.0 * CARET_W; // 259
/// One line's block: the stock 19.203125 px line (16 × 1.2 on the 1/64 grid), rounded up to whole
/// pixels as the shaper measures a block.
const BLOCK_H: f32 = 20.0;
const TEXT_W_4CH: f32 = 32.0; // mono "abcd" width

/// One frame of a single-line editor, enough for alignment; hit-test or scroll tests use
/// [`warmup_then`].
fn frame(
    h: &mut Harness,
    buf: &mut String,
    text_align: Option<Align>,
    placeholder: Option<&'static str>,
) {
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let mut e = field::live(ui, EDIT_ID, buf).size((EDIT_W, EDIT_H));
            if let Some(a) = text_align {
                e = e.text_align(a);
            }
            if let Some(p) = placeholder {
                e = e.placeholder(p);
            }
            e.show(ui);
        });
    });
}

/// Two frames: the first warms the cascade so `response.rect` is real, the second is read.
fn warmup_then(
    h: &mut Harness,
    buf: &mut String,
    text_align: Option<Align>,
    placeholder: Option<&'static str>,
) {
    frame(h, buf, text_align, placeholder);
    frame(h, buf, text_align, placeholder);
}

/// The id every field below is recorded under.
const EDIT_ID: WidgetId = WidgetId::named("align-ed");

/// Where the text and the caret of the field start, from its corner.
#[derive(Debug)]
struct Origins {
    text: Option<Vec2>,
    caret: Option<Vec2>,
}

impl Origins {
    fn of(h: &Harness) -> Self {
        let corner = h.rect(EDIT_ID).expect("arranged").min;
        Self {
            text: shown_text(h, EDIT_ID).map(|words| words.rect.min - corner),
            caret: boxes(h, EDIT_ID).last().map(|caret| caret.min - corner),
        }
    }
}

/// **The first frame an editor exists on aligns like the ones after it.**
///
/// Alignment needs the arranged rect, which record lacks, so the block is a child placed against
/// the fresh rect. Compared against the settled answer, not restated numbers.
#[test]
fn the_first_frame_aligns_like_the_ones_after_it() {
    let settled = {
        let mut h = harness_kit::mono(NARROW);
        let mut buf = String::from("abcd");
        warmup_then(&mut h, &mut buf, Some(Align::CENTER), None);
        Origins::of(&h).text.expect("text shape emitted")
    };
    assert_eq!(
        settled.x,
        PAD_L + (INNER_W - TEXT_W_4CH) / 2.0,
        "centered in the inner width, the caret reserve split around it",
    );

    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::from("abcd");
    frame(&mut h, &mut buf, Some(Align::CENTER), None);
    let first = Origins::of(&h).text.expect("text shape emitted");
    assert_eq!(
        first.x, settled.x,
        "first frame painted x = {} where the settled frame paints {}",
        first.x, settled.x
    );
    assert_eq!(
        first.y, settled.y,
        "first frame painted y = {} where the settled frame paints {}",
        first.y, settled.y
    );
}

#[test]
fn single_line_default_is_left_vcenter() {
    // No `.text_align(...)`: mode default `Align::LEFT`. "abcd" (32 × 20): dx = 0, dy = (inner height − block height) / 2.
    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::from("abcd");
    warmup_then(&mut h, &mut buf, None, None);
    let origin = Origins::of(&h).text;
    let o = origin.expect("text shape emitted for non-empty buffer");
    assert_eq!(o.x, PAD_L, "x = {}", o.x);
    let dy = (INNER_H - BLOCK_H) * 0.5;
    assert_eq!(o.y, PAD_T + dy, "y = {}", o.y);
}

#[test]
fn single_line_text_align_table() {
    // Sweep every (HAlign × VAlign) on single-line "abcd"; overflow clamping does not fire.
    let cx = (INNER_W - TEXT_W_4CH) * 0.5; // 115
    let rx = ALIGN_W - TEXT_W_4CH; // 227
    let cy = (INNER_H - BLOCK_H) * 0.5;
    let by = INNER_H - BLOCK_H;
    let cases: &[(Align, f32, f32, &str)] = &[
        (Align::TOP_LEFT, 0.0, 0.0, "TOP_LEFT"),
        (Align::TOP, cx, 0.0, "TOP"),
        (Align::TOP_RIGHT, rx, 0.0, "TOP_RIGHT"),
        (Align::LEFT, 0.0, cy, "LEFT (= default single-line)"),
        (Align::CENTER, cx, cy, "CENTER"),
        (Align::RIGHT, rx, cy, "RIGHT"),
        (Align::BOTTOM_LEFT, 0.0, by, "BOTTOM_LEFT"),
        (Align::BOTTOM, cx, by, "BOTTOM"),
        (Align::BOTTOM_RIGHT, rx, by, "BOTTOM_RIGHT"),
    ];
    for &(align, dx, dy, label) in cases {
        let mut h = harness_kit::mono(NARROW);
        let mut buf = String::from("abcd");
        warmup_then(&mut h, &mut buf, Some(align), None);
        let origin = Origins::of(&h).text;
        let o = origin.expect("text shape emitted");
        assert_eq!(
            o.x,
            PAD_L + dx,
            "{label}: text.x = {} (expected {})",
            o.x,
            PAD_L + dx
        );
        assert_eq!(
            o.y,
            PAD_T + dy,
            "{label}: text.y = {} (expected {})",
            o.y,
            PAD_T + dy
        );
    }
}

#[test]
fn caret_tracks_aligned_text() {
    // Caret at end of "abcd", HAlign::Right: it shifts by the text's `ALIGN_W − TEXT_W_4CH` too.
    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::from("abcd");
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    h.click(Vec2::new(260.0, 20.0));
    h.key(Key::End);
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    let Origins {
        text: text_origin,
        caret: caret_origin,
    } = Origins::of(&h);
    let t = text_origin.expect("text shape");
    let c = caret_origin.expect("caret rect emitted while focused");
    let dx = ALIGN_W - TEXT_W_4CH; // 227
    let dy = (INNER_H - BLOCK_H) * 0.5;
    assert_eq!(t.x, PAD_L + dx, "text.x = {}", t.x);
    assert_eq!(
        c.x,
        PAD_L + dx + TEXT_W_4CH,
        "caret.x = {} (expected {})",
        c.x,
        PAD_L + dx + TEXT_W_4CH
    );
    assert_eq!(
        c.x + 2.0 * CARET_W,
        PAD_L + INNER_W,
        "the line should reserve 2 × CARET_W before the clip edge: caret.x + 2 × CARET_W = {}",
        c.x + 2.0 * CARET_W
    );
    assert_eq!(c.y, PAD_T + dy, "caret.y = {}", c.y);
}

#[test]
fn empty_focused_caret_vcenters_against_one_line() {
    // An empty buffer measures height 0; the widget floors it at one line's block, as "abcd"
    // measures.
    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::new();
    frame(&mut h, &mut buf, None, None);
    h.click(Vec2::new(50.0, 20.0));
    frame(&mut h, &mut buf, None, None);
    frame(&mut h, &mut buf, None, None);
    let caret_origin = Origins::of(&h).caret;
    let c = caret_origin.expect("focused empty editor still paints caret");
    let line_height = 1229.0 / 64.0;
    let factor = harness_kit::theme().base.text.line_height_factor;
    assert_eq!(line_height, (16.0 * factor * 64.0).round() / 64.0);
    assert_eq!(BLOCK_H, line_height.ceil());
    let dy = (INNER_H - BLOCK_H) * 0.5;
    assert_eq!(c.x, PAD_L, "caret.x = {}", c.x);
    assert_eq!(c.y, PAD_T + dy, "caret.y = {}", c.y);
}

#[test]
fn placeholder_uses_own_measured_size_for_alignment() {
    // Pin: empty and unfocused renders the placeholder, offset from its text ("wxyz"), not the empty buffer.
    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::new();
    warmup_then(&mut h, &mut buf, Some(Align::RIGHT), Some("wxyz"));
    let origin = Origins::of(&h).text;
    let o = origin.expect("placeholder paints when unfocused + empty");
    let dx = ALIGN_W - TEXT_W_4CH;
    assert_eq!(
        o.x,
        PAD_L + dx,
        "placeholder must align right: x = {} (expected {})",
        o.x,
        PAD_L + dx
    );
}

/// A click lands in the text where the frame it was aimed at laid it out. "abcd" of 32 px starts at
/// 9 + (259 - 32) = 236 at the right and at 9 + 227 / 2 + 1.5 = 124 in the middle, and a click 10 px
/// in, past the start of 'b' by less than half of it, lands before it.
#[test]
fn a_click_lands_in_aligned_text() {
    for (align, start) in [
        (Align::LEFT, 9.0),
        (Align::CENTER, 124.0),
        (Align::RIGHT, 236.0),
    ] {
        let mut h = harness_kit::mono(NARROW);
        let mut buf = String::from("abcd");
        frame(&mut h, &mut buf, Some(align), None);
        h.press(Vec2::new(start + 10.0, 20.0), PointerButton::Left);
        frame(&mut h, &mut buf, Some(align), None);
        h.release(PointerButton::Left);
        let caret = h.state::<TextEditState>(EDIT_ID).unwrap().edit.caret.byte;
        assert_eq!(caret, 1, "{align:?}");
    }
}

/// **A field shows itself whole in the frame that resizes it, and records twice only where that
/// moves its text.** "abcd" and its caret's room take 35 px, and the field's padding 18: they fit a
/// field of 53 and pan in one of 52. The layout places what fits, so the frame needs one record; the
/// frame after shows the same.
#[test]
fn a_resized_field_records_again_only_where_its_text_pans() {
    let shown = |h: &mut Harness, align: Align| {
        let mut passes = 0;
        h.frame(|ui| {
            passes += 1;
            field::live(ui, EDIT_ID, &mut String::from("abcd"))
                .text_align(align)
                .size((Sizing::FILL, Sizing::fixed(EDIT_H)))
                .show(ui);
        });
        let state = h.state::<TextEditState>(EDIT_ID).unwrap();
        let block = FieldEdit::block_id(EDIT_ID);
        let look = (
            h.layout_rect(block).unwrap().min.x - h.layout_rect(EDIT_ID).unwrap().min.x,
            state.view.scroll.offset().x,
            h.window().ime_area().map(|caret| caret.min.x),
        );
        (look, passes)
    };
    for align in [Align::LEFT, Align::CENTER, Align::RIGHT] {
        for focused in [false, true] {
            let mut h = harness_kit::mono(UVec2::new(200, 100));
            if focused {
                h.focus(EDIT_ID);
            }
            shown(&mut h, align);
            if focused {
                h.key(Key::End);
            }
            shown(&mut h, align);
            for (width, records) in [
                (150, 1),
                (53, 1),
                (52, 2),
                (40, 2),
                (52, 2),
                (53, 2),
                (200, 1),
            ] {
                h.resize(UVec2::new(width, 100));
                let label = format!("{align:?}, focused {focused}, {width} px");
                let (look, passes) = shown(&mut h, align);
                assert_eq!(passes, records, "{label}");
                assert_eq!(shown(&mut h, align), (look, 1), "{label}: the frame after");

                let slack = (width as f32 - 2.0 * PAD_L - TEXT_W_4CH - 2.0 * CARET_W).max(0.0);
                let block = match align {
                    Align::LEFT => PAD_L,
                    Align::CENTER => PAD_L + slack * 0.5 + CARET_W,
                    _ => PAD_L + slack,
                };
                assert_eq!(look.0, block, "{label}");
                let past = (TEXT_W_4CH + 2.0 * CARET_W + 2.0 * PAD_L - width as f32).max(0.0);
                // The caret stands at the end of the text, so the view pans by all that is past it.
                let (scroll, caret) = if focused {
                    (past, Some(block + TEXT_W_4CH - past))
                } else {
                    (0.0, None)
                };
                assert_eq!((look.1, look.2), (scroll, caret), "{label}");
            }
        }
    }
}

#[test]
fn align_overflow_clamps_to_zero() {
    // Text wider than the inner rect ("a" × 100 = 800 px > 262): offset clamps to zero, so x =
    // padding.left, past the caret reserve's lead on centered text: half of 2 × CARET_W.
    for (align, lead) in [
        (Align::LEFT, 0.0),
        (Align::RIGHT, 0.0),
        (Align::CENTER, CARET_W),
    ] {
        let mut h = harness_kit::mono(NARROW);
        let mut buf = "a".repeat(100);
        warmup_then(&mut h, &mut buf, Some(align), None);
        let origin = Origins::of(&h).text;
        let o = origin.expect("text shape");
        assert_eq!(
            o.x,
            PAD_L + lead,
            "overflow under {align:?}: text.x = {} (expected {})",
            o.x,
            PAD_L + lead
        );
    }
}

#[test]
fn selection_rects_offset_matches_text() {
    // The wash uses the text's block offset: under Right, x = PAD_L + (ALIGN_W − TEXT_W_4CH).
    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::from("abcd");
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    h.click(Vec2::new(260.0, 20.0));
    h.key(Key::Home);
    h.hold_modifiers(Modifiers::SHIFT);
    h.key(Key::ArrowRight);
    h.key(Key::ArrowRight);
    h.hold_modifiers(Modifiers::NONE);
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);

    let corner = h.rect(EDIT_ID).unwrap().min;
    let [wash, _] = boxes(&h, EDIT_ID)[..] else {
        panic!("a wash and a caret");
    };
    let dx = ALIGN_W - TEXT_W_4CH;
    assert_eq!(wash.min.x - corner.x, PAD_L + dx);
}

#[test]
fn multiline_default_is_top_left() {
    // `multiline(true)` defaults to `Align::TOP_LEFT`: the origin sits at padding.
    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::from("abcd");
    let mut record = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            field::live(ui, EDIT_ID, &mut buf)
                .multiline(true)
                .size((EDIT_W, 80.0))
                .show(ui);
        });
    };
    h.prime(2, &mut record);
    let origin = Origins::of(&h).text;
    let o = origin.expect("text shape");
    assert_eq!(o.x, PAD_L, "x = {}", o.x);
    assert_eq!(o.y, PAD_T, "y = {}", o.y);
}

/// A multi-line field places its block by its own alignment, as a single line does: `ab` over
/// `abcd`, 32 px wide, at the right leaves the caret's room of 2 × CARET_W after it, and centered
/// half on each side; the caret of an empty one stands where its first character would end or start.
#[test]
fn a_multiline_block_aligns_in_the_field() {
    let slack = ALIGN_W - TEXT_W_4CH;
    for (align, text_x, empty_x) in [
        (Align::TOP_LEFT, 0.0, 0.0),
        (Align::TOP, slack * 0.5 + CARET_W, INNER_W * 0.5),
        (Align::TOP_RIGHT, slack, ALIGN_W),
    ] {
        for text in ["ab\nabcd", ""] {
            let mut h = harness_kit::mono(NARROW);
            let mut buf = String::from(text);
            h.focus(EDIT_ID);
            let mut record = |ui: &mut Ui| {
                Panel::hstack().auto_id().show(ui, |ui| {
                    field::live(ui, EDIT_ID, &mut buf)
                        .multiline(true)
                        .text_align(align)
                        .size((EDIT_W, 80.0))
                        .show(ui);
                });
            };
            h.prime(2, &mut record);
            let Origins { text: run, caret } = Origins::of(&h);
            if text.is_empty() {
                let caret = caret.expect("a focused field paints its caret");
                assert_eq!(caret.x, PAD_L + empty_x, "{align:?}");
            } else {
                assert_eq!(run.expect("text").x, PAD_L + text_x, "{align:?}");
            }
            // A click past the start of the second glyph, 8 px in, by less than half of it.
            if !text.is_empty() {
                let at = Vec2::new(PAD_L + text_x + 10.0, PAD_T + 9.0);
                h.press(at, PointerButton::Left);
                h.frame(&mut record);
                let caret = h.state::<TextEditState>(EDIT_ID).unwrap().edit.caret;
                assert_eq!(caret.byte, 1, "{align:?}: hit tests");
            }
        }
    }
}

/// A row wraps where the caret after it still fits, in the probe and in the paint alike. In a
/// field that holds twenty `w`s and no caret after them, a row takes nineteen.
/// The 32 glyphs of 8 px of a first line do not fit 260 less two carets of 5 and break after its
/// first word, though the block, as wide as the 31 of the second line and two carets, holds them.
#[test]
fn a_full_row_keeps_room_for_its_caret() {
    let field = |h: &mut Harness, buf: &mut String, width: f32, caret_width: f32| {
        let style = TextEditTheme {
            caret_width,
            ..harness_kit::theme().widgets.text_edit
        };
        h.frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                field::live(ui, EDIT_ID, buf)
                    .multiline(true)
                    .style(&style)
                    .size((width, 80.0))
                    .show(ui);
            });
        });
    };

    let mut h = Harness::new(NARROW);
    h.focus(EDIT_ID);
    let mut end_of_row = |count: usize, inner: f32| {
        let mut buf = "w".repeat(count);
        place_caret(&mut h, EDIT_ID, 0);
        field(&mut h, &mut buf, 2.0 * PAD_L + inner, CARET_W);
        h.key(Key::End);
        field(&mut h, &mut buf, 2.0 * PAD_L + inner, CARET_W);
        Origins::of(&h).caret.expect("focused").x - PAD_L
    };
    let [nineteen, twenty] = [19, 20].map(|count| end_of_row(count, 300.0));
    assert!(twenty > nineteen, "premise: both on one row");
    assert_eq!(end_of_row(40, twenty.ceil()), nineteen);

    let mut h = harness_kit::mono(NARROW);
    let mut buf = format!("{} abcd\n{}", "a".repeat(27), "b".repeat(31));
    // Three rows of 1229/64 px, 57.6, and two, 38.4, up to whole pixels.
    for (width, height) in [(EDIT_W - 2.0, 58.0), (EDIT_W + 4.0, 39.0)] {
        field(&mut h, &mut buf, width, 5.0);
        field(&mut h, &mut buf, width, 5.0);
        assert_eq!(h.words(EDIT_ID).rect.size.h, height, "{width}");
    }
}

/// Regression: an ancestor `Panel::transform` zoom must not drift the text origin; the text box
/// must come from `response.layout_rect` (pre-transform), not `response.rect`.
#[test]
fn text_origin_invariant_under_ancestor_transform_zoom() {
    fn run(scale: f32) -> Vec2 {
        let mut h = harness_kit::mono(NARROW);
        let mut buf = String::from("abcd");
        let mut record = |ui: &mut Ui| {
            Canvas::new()
                .auto_id()
                .transform(TranslateScale::new(Vec2::ZERO, scale))
                .show(ui, |canvas| {
                    let ui = canvas.ui();
                    field::live(ui, EDIT_ID, &mut buf)
                        .size((EDIT_W, EDIT_H))
                        .show(ui);
                });
        };
        h.prime(2, &mut record);
        Origins::of(&h).text.expect("a text") / scale
    }
    let unscaled = run(1.0);
    for &scale in &[2.0_f32, 0.5, 1.7] {
        let zoomed = run(scale);
        assert_eq!(
            zoomed.x,
            unscaled.x,
            "scale {scale}: text.x = {} drifted from {} (Δ = {})",
            zoomed.x,
            unscaled.x,
            zoomed.x - unscaled.x
        );
        assert_eq!(
            zoomed.y,
            unscaled.y,
            "scale {scale}: text.y = {} drifted from {} (Δ = {})",
            zoomed.y,
            unscaled.y,
            zoomed.y - unscaled.y
        );
    }
}

/// A field placed by
/// [`TextEditTheme::corner_centering`](crate::TextEditTheme::corner_centering) lands its
/// glyphs on the requested point: the offset combines theme padding, the folded chrome stroke and
/// the caret reserve's lead.
#[test]
fn a_field_placed_by_its_own_text_centers_that_text_where_it_was_asked() {
    let mut h = harness_kit::mono(WIDE);
    let text = Size::new(TEXT_W_4CH, BLOCK_H);
    let at = Vec2::new(200.0, 40.0);
    let style = harness_kit::theme().widgets.text_edit;
    let corner = style.corner_centering(text, at);

    let mut buf = String::from("abcd");
    let mut record = |ui: &mut Ui| {
        Canvas::new().auto_id().show(ui, |canvas| {
            canvas.at(corner, |ui| {
                field::live(ui, EDIT_ID, &mut buf)
                    .text_align(Align::CENTER)
                    .size(Sizing::HUG)
                    .show(ui);
            });
        });
    };
    h.prime(2, &mut record);

    let field = h.layout_rect(EDIT_ID);
    assert_eq!(
        field.unwrap().min,
        corner,
        "the field was put at {:?} having been placed at {corner:?}",
        field.unwrap().min
    );
    let words = h.words(EDIT_ID).rect;
    assert_eq!((words.size, words.center()), (text, at));
}

/// Each line of a multi-line field aligns on its own. The short line is 4993/128 px wide and the
/// long 22727/128, its block 178: at the left it starts at 9, and at the right the block ends the
/// caret's room short of the inner edge, 9 + 282 - 3 = 288, where the caret after the short line
/// stands too.
#[test]
fn each_line_of_a_field_aligns_on_its_own() {
    let text = "short\na much longer line here";
    let caret_x = |align: Align, byte: usize| {
        let real = Harness::new(UVec2::new(800, 200));
        let mut h = harness_kit::dressed(real, harness_kit::theme());
        let mut buf = String::from(text);
        let mut record = |ui: &mut Ui| {
            field::live(ui, EDIT_ID, &mut buf)
                .multiline(true)
                .text_align(align)
                .size((300.0, 120.0))
                .show(ui);
        };
        h.focus(EDIT_ID);
        h.frame(&mut record);
        place_caret(&mut h, EDIT_ID, byte);
        h.frame(&mut record);
        Origins::of(&h).caret.expect("focused").x
    };
    let (short, long) = (4993.0 / 128.0, 22727.0 / 128.0);
    assert_eq!(caret_x(Align::TOP_LEFT, text.len()), 9.0 + long);
    assert_eq!(caret_x(Align::TOP_LEFT, 5), 9.0 + short);
    for byte in [5, text.len()] {
        assert_eq!(
            caret_x(Align::TOP_RIGHT, byte),
            288.0 - 178.0 + long,
            "{byte}"
        );
    }
}
