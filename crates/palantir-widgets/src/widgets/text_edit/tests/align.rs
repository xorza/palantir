//! Tests for `TextEdit::text_align` and per-mode default alignment. Mono fallback: 8 px/char at
//! 16 px font, line height 19.203125 (`round(19.2 × 64) / 64`). Editor 280×40, padding (8, 4) plus
//! 1 px stroke folded in: effective (9, 5), inner rect 262×30.

use crate::widgets::canvas::Canvas;
use palantir_core::{Recording, Size, SizeSpec};

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::text_edit::tests::*;
use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
use palantir_core::internals::{BoxGeometry, ClosedGeometry, LINE_HEIGHT_FACTOR};
use palantir_core::parts::{ClosedPaint, LoweredPaint, extent};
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
) -> NodeId {
    let mut node: Option<NodeId> = None;
    let mut record = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let mut e = TextEdit::live(ui, edit_id(), buf).size((EDIT_W, EDIT_H));
            if let Some(a) = text_align {
                e = e.text_align(a);
            }
            if let Some(p) = placeholder {
                e = e.placeholder(p);
            }
            node = Some(e.show(ui).node(ui));
        });
    };
    h.frame(&mut record);
    node.unwrap()
}

/// Two frames: the first warms the cascade so `response.rect` is real, the second is read.
fn warmup_then(
    h: &mut Harness,
    buf: &mut String,
    text_align: Option<Align>,
    placeholder: Option<&'static str>,
) -> NodeId {
    frame(h, buf, text_align, placeholder);
    frame(h, buf, text_align, placeholder)
}

/// The id every field below is recorded under.
fn edit_id() -> WidgetId {
    WidgetId::from_hash("align-ed")
}

/// Where the block child (see [`PaintInput::record`](crate::widgets::text_edit::paint_input::PaintInput::record))
/// was arranged, relative to its field's corner.
fn block_at(ui: &Ui, field: NodeId) -> Vec2 {
    let tree = ui.tree(Layer::Main);
    let of = |node: NodeId| {
        ui.response_for(tree.cur.nodes.widget_id()[node.idx()])
            .layout_rect
            .expect("arranged")
    };
    of(block_of(ui, field)).min - of(field).min
}

/// Where the text and the caret start, in the field's own coordinates.
#[derive(Debug)]
struct Origins {
    text: Option<Vec2>,
    caret: Option<Vec2>,
}

/// [`Origins`] of the field at `node`. Paint order is wash, text, caret: the caret is the last rounded rect with a `local_rect`.
fn shape_origins(ui: &Ui, node: NodeId) -> Origins {
    let at = block_at(ui, node);
    let block = block_of(ui, node);
    let tree = ui.tree(Layer::Main);
    let mut text_origin = None;
    let mut caret_origin = None;
    for s in tree.shapes_of(block) {
        match s {
            ShapeRecord::Text {
                local_origin: Some(o),
                ..
            } => text_origin = Some(*o + at),
            ShapeRecord::Closed {
                geometry:
                    ClosedGeometry::Box(BoxGeometry {
                        local_rect: Some(r),
                        ..
                    }),
                paint: ClosedPaint::Fill(LoweredPaint { .. }),
            } => caret_origin = Some(Vec2::new(r.min.x, r.min.y) + at),
            _ => {}
        }
    }
    Origins {
        text: text_origin,
        caret: caret_origin,
    }
}

/// **The first frame an editor exists on aligns like the ones after it.**
///
/// Alignment needs the arranged rect, which record lacks, so the block is a child placed against
/// the fresh rect. Compared against the settled answer, not restated numbers.
#[test]
fn the_first_frame_aligns_like_the_ones_after_it() {
    let settled = {
        let mut h = Harness::mono(NARROW);
        let mut buf = String::from("abcd");
        let node = warmup_then(&mut h, &mut buf, Some(Align::CENTER), None);
        shape_origins(h.ui(), node)
            .text
            .expect("text shape emitted")
    };
    assert_eq!(
        settled.x,
        PAD_L + (INNER_W - TEXT_W_4CH) / 2.0,
        "centered in the inner width, the caret reserve split around it",
    );

    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("abcd");
    let node = frame(&mut h, &mut buf, Some(Align::CENTER), None);
    let first = shape_origins(h.ui(), node)
        .text
        .expect("text shape emitted");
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
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("abcd");
    let node = warmup_then(&mut h, &mut buf, None, None);
    let origin = shape_origins(h.ui(), node).text;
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
        let mut h = Harness::mono(NARROW);
        let mut buf = String::from("abcd");
        let node = warmup_then(&mut h, &mut buf, Some(align), None);
        let origin = shape_origins(h.ui(), node).text;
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
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("abcd");
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    h.click(Vec2::new(260.0, 20.0));
    h.key(Key::End);
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    let node = frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    let Origins {
        text: text_origin,
        caret: caret_origin,
    } = shape_origins(h.ui(), node);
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
    let mut h = Harness::mono(NARROW);
    let mut buf = String::new();
    frame(&mut h, &mut buf, None, None);
    h.click(Vec2::new(50.0, 20.0));
    frame(&mut h, &mut buf, None, None);
    let node = frame(&mut h, &mut buf, None, None);
    let caret_origin = shape_origins(h.ui(), node).caret;
    let c = caret_origin.expect("focused empty editor still paints caret");
    let line_height = 1229.0 / 64.0;
    assert_eq!(
        line_height,
        (16.0 * LINE_HEIGHT_FACTOR * 64.0).round() / 64.0
    );
    assert_eq!(BLOCK_H, line_height.ceil());
    let dy = (INNER_H - BLOCK_H) * 0.5;
    assert_eq!(c.x, PAD_L, "caret.x = {}", c.x);
    assert_eq!(c.y, PAD_T + dy, "caret.y = {}", c.y);
}

#[test]
fn placeholder_uses_own_measured_size_for_alignment() {
    // Pin: empty and unfocused renders the placeholder, offset from its text ("wxyz"), not the empty buffer.
    let mut h = Harness::mono(NARROW);
    let mut buf = String::new();
    let node = warmup_then(&mut h, &mut buf, Some(Align::RIGHT), Some("wxyz"));
    let origin = shape_origins(h.ui(), node).text;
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
        let mut h = Harness::mono(NARROW);
        let mut buf = String::from("abcd");
        frame(&mut h, &mut buf, Some(align), None);
        h.press(Vec2::new(start + 10.0, 20.0), PointerButton::Left);
        frame(&mut h, &mut buf, Some(align), None);
        h.release(PointerButton::Left);
        let caret = h.state::<TextEditState>(edit_id()).unwrap().edit.caret.byte;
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
        let node = h.frame_value(|ui| {
            passes += 1;
            TextEdit::live(ui, edit_id(), &mut String::from("abcd"))
                .text_align(align)
                .size((Sizing::FILL, Sizing::fixed(EDIT_H)))
                .show(ui)
                .node(ui)
        });
        let state = h.state::<TextEditState>(edit_id()).unwrap();
        let look = (
            block_at(h.ui(), node).x,
            state.view.scroll.offset().x,
            h.ui().ime_area().map(|caret| caret.min.x),
        );
        (look, passes)
    };
    for align in [Align::LEFT, Align::CENTER, Align::RIGHT] {
        for focused in [false, true] {
            let mut h = Harness::mono(UVec2::new(200, 100));
            if focused {
                h.ui_mut().set_focus(edit_id());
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
        let mut h = Harness::mono(NARROW);
        let mut buf = "a".repeat(100);
        let node = warmup_then(&mut h, &mut buf, Some(align), None);
        let origin = shape_origins(h.ui(), node).text;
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
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("abcd");
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    frame(&mut h, &mut buf, Some(Align::RIGHT), None);
    h.click(Vec2::new(260.0, 20.0));
    h.key(Key::Home);
    h.hold_modifiers(Modifiers::SHIFT);
    h.key(Key::ArrowRight);
    h.key(Key::ArrowRight);
    h.hold_modifiers(Modifiers::NONE);
    let node = frame(&mut h, &mut buf, Some(Align::RIGHT), None);

    let at = block_at(h.ui(), node);
    let block = block_of(h.ui(), node);
    let first_rounded = h
        .ui()
        .tree(Layer::Main)
        .shapes_of(block)
        .find_map(|s| match s {
            ShapeRecord::Closed {
                geometry: ClosedGeometry::Box(BoxGeometry { local_rect, .. }),
                paint: ClosedPaint::Fill(LoweredPaint { .. }),
            } => *local_rect,
            _ => None,
        });
    let r = first_rounded.expect("selection wash rect present");
    let dx = ALIGN_W - TEXT_W_4CH;
    assert_eq!(
        r.min.x + at.x,
        PAD_L + dx,
        "selection wash must align with right-aligned text: x = {}",
        r.min.x + at.x
    );
}

#[test]
fn multiline_default_is_top_left() {
    // `multiline(true)` defaults to `Align::TOP_LEFT`: the origin sits at padding.
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("abcd");
    let mut node: Option<NodeId> = None;
    let mut record = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            node = Some(
                TextEdit::live(ui, edit_id(), &mut buf)
                    .multiline(true)
                    .size((EDIT_W, 80.0))
                    .show(ui)
                    .node(ui),
            );
        });
    };
    h.prime(2, &mut record);
    let origin = shape_origins(h.ui(), node.unwrap()).text;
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
            let mut h = Harness::mono(NARROW);
            let mut buf = String::from(text);
            h.ui_mut().set_focus(edit_id());
            let mut record = |ui: &mut Ui| {
                Panel::hstack()
                    .auto_id()
                    .show(ui, |ui| {
                        TextEdit::live(ui, edit_id(), &mut buf)
                            .multiline(true)
                            .text_align(align)
                            .size((EDIT_W, 80.0))
                            .show(ui)
                            .node(ui)
                    })
                    .inner
            };
            h.frame_value(&mut record);
            let node = h.frame_value(&mut record);
            let Origins { text: run, caret } = shape_origins(h.ui(), node);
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
                h.frame_value(&mut record);
                let caret = h.state::<TextEditState>(edit_id()).unwrap().edit.caret;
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
            ..h.ui_mut().theme_part::<WidgetsTheme>().text_edit.clone()
        };
        h.frame_value(|ui| {
            Panel::hstack()
                .auto_id()
                .show(ui, |ui| {
                    TextEdit::live(ui, edit_id(), buf)
                        .multiline(true)
                        .style(&style)
                        .size((width, 80.0))
                        .show(ui)
                        .node(ui)
                })
                .inner
        })
    };

    let mut h = Harness::new(NARROW);
    h.ui_mut().set_focus(edit_id());
    let mut end_of_row = |count: usize, inner: f32| {
        let mut buf = "w".repeat(count);
        h.ui_mut()
            .with_state::<TextEditState, _>(edit_id(), |_, state| {
                state.edit.caret = TextPos::downstream(0);
            });
        field(&mut h, &mut buf, 2.0 * PAD_L + inner, CARET_W);
        h.key(Key::End);
        let node = field(&mut h, &mut buf, 2.0 * PAD_L + inner, CARET_W);
        shape_origins(h.ui(), node).caret.expect("focused").x - PAD_L
    };
    let [nineteen, twenty] = [19, 20].map(|count| end_of_row(count, 300.0));
    assert!(twenty > nineteen, "premise: both on one row");
    assert_eq!(end_of_row(40, twenty.ceil()), nineteen);

    let mut h = Harness::mono(NARROW);
    let mut buf = format!("{} abcd\n{}", "a".repeat(27), "b".repeat(31));
    for (width, rows) in [(EDIT_W - 2.0, 3), (EDIT_W + 4.0, 2)] {
        field(&mut h, &mut buf, width, 5.0);
        let node = field(&mut h, &mut buf, width, 5.0);
        let block = block_of(h.ui(), node);
        let painted = h.ui().node_texts(Layer::Main, block)[0].extent.size.h;
        assert_eq!(
            painted,
            extent::block_height(1229.0 / 64.0, rows),
            "{width}"
        );
    }
}

/// Regression: an ancestor `Panel::transform` zoom must not drift the text origin; the text box
/// must come from `response.layout_rect` (pre-transform), not `response.rect`.
#[test]
fn text_origin_invariant_under_ancestor_transform_zoom() {
    fn run(scale: f32) -> Vec2 {
        let mut h = Harness::mono(NARROW);
        let mut buf = String::from("abcd");
        let mut node: Option<NodeId> = None;
        let mut record = |ui: &mut Ui| {
            Canvas::new()
                .auto_id()
                .transform(TranslateScale::new(Vec2::ZERO, scale))
                .show(ui, |canvas| {
                    let ui = canvas.ui();
                    node = Some(
                        TextEdit::live(ui, WidgetId::from_hash("zoom-ed"), &mut buf)
                            .size((EDIT_W, EDIT_H))
                            .show(ui)
                            .node(ui),
                    );
                });
        };
        h.prime(2, &mut record);
        let origin = shape_origins(h.ui(), node.unwrap()).text;
        origin.expect("text shape emitted for non-empty buffer")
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
    let mut h = Harness::mono(WIDE);
    let text = Size::new(TEXT_W_4CH, BLOCK_H);
    let at = Vec2::new(200.0, 40.0);
    let corner = h
        .ui_mut()
        .theme_part::<WidgetsTheme>()
        .text_edit
        .corner_centering(text, at);

    let mut buf = String::from("abcd");
    let mut node: Option<NodeId> = None;
    let mut record = |ui: &mut Ui| {
        Canvas::new().auto_id().show(ui, |canvas| {
            node = canvas.at(corner, |ui| {
                Some(
                    TextEdit::live(ui, edit_id(), &mut buf)
                        .text_align(Align::CENTER)
                        .size(SizeSpec::HUG)
                        .show(ui)
                        .node(ui),
                )
            });
        });
    };
    h.prime(2, &mut record);

    let field = h.layout_rect(edit_id());
    assert_eq!(
        field.unwrap().min,
        corner,
        "the field was put at {:?} having been placed at {corner:?}",
        field.unwrap().min
    );
    let origin = shape_origins(h.ui(), node.unwrap())
        .text
        .expect("text shape emitted");
    let center = field.unwrap().min + origin + Vec2::new(text.w, text.h) * 0.5;
    assert_eq!(
        center, at,
        "the glyphs centered on {center:?} for a field asked to center them on {at:?}"
    );
}
