//! What a field asks of the shaper: the runs it shapes, and how often. They assert the block-local
//! half of alignment: a shaped run is a block with its left edge at x = 0 and the owner places it,
//! so halign shows here only as the offset of a narrow line relative to the widest.

use glam::UVec2;
use palantir_core::internals::{LineAlign, Ui};
use palantir_core::parts::{NodeId, ShapeRecord};
use palantir_core::suite_internals::TestShape;
use palantir_core::{
    Align, Configure, FontFamily, FontSlant, FontWeight, GlyphFont, HAlign, Layer, Recording,
    TextPos, TextShaper, TextStyleOverrides, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::internals::TextEditState;
use palantir_widgets::{Panel, TextEdit, WidgetsTheme};

const FS: f32 = 16.0;
const LINE_HEIGHT: f32 = 19.2;

fn cosmic_ui() -> Harness {
    Harness::new(UVec2::new(800, 200))
}

fn shape(wrap: f32, halign: HAlign) -> TestShape {
    TestShape::new(GlyphFont {
        font_size: FS,
        line_height: LINE_HEIGHT,
        family: FontFamily::SANS,
        weight: FontWeight::REGULAR,
        slant: FontSlant::Normal,
    })
    .width(wrap)
    .halign(halign)
}

/// The node a field records its text on, its one child.
fn block_of(h: &Harness, field: NodeId) -> NodeId {
    let mut children = h.ui().tree(Layer::Main).children(field);
    children.next().expect("the field records one block").id
}

const ALL: [HAlign; 3] = [HAlign::Left, HAlign::Center, HAlign::Right];

/// A single-line run fills its block, so its caret has the same block-local x under every halign.
#[test]
fn a_single_line_caret_is_halign_independent() {
    let ui = cosmic_ui();
    let text = "hi";
    let xs: Vec<f32> = ALL
        .iter()
        .map(|&halign| {
            ui.ui()
                .shaper()
                .cursor_xy(text, text.len(), shape(300.0, halign))
                .x
        })
        .collect();
    for (halign, x) in ALL.iter().zip(&xs) {
        assert_eq!(
            *x, xs[0],
            "{halign:?} caret {x} must match Left {} on a single line",
            xs[0]
        );
    }
    let measured = ui.ui().shaper().measure(text, shape(300.0, HAlign::Right));
    // The caret sits at the glyphs' own extent (h 9.4609375 + i 3.875), not the 300 px target.
    assert_eq!(xs[0], 9.4609375 + 3.875);
    assert_eq!(measured.extent.size.w, xs[0].ceil());
}

/// Halign *does* move a line narrower than the widest one, within the block: Right
/// to the block's right edge, Center to half the slack, Left not at all.
#[test]
fn a_narrow_line_shifts_within_the_block() {
    let ui = cosmic_ui();
    let text = "wwwwww\ni";
    let wrap = 300.0;
    let block = ui
        .ui()
        .shaper()
        .measure(text, shape(wrap, HAlign::Right))
        .extent
        .size
        .w;
    let caret = |halign| {
        ui.ui()
            .shaper()
            .cursor_xy(text, text.len(), shape(wrap, halign))
            .x
    };
    let (left, center, right) = (
        caret(HAlign::Left),
        caret(HAlign::Center),
        caret(HAlign::Right),
    );
    // Right takes the short line to the block's right edge (six 13.09375 px `w`s,
    // ceiled to 79), not the 300 px wrap target; Left leaves it at its own 3.875 px
    // width.
    assert_eq!(left, 3.875);
    assert_eq!(right, 6.0 * 13.09375);
    assert_eq!(block, right.ceil());
    assert_eq!(center, f32::midpoint(left, right));
}

/// Measured width is the glyphs' own extent under every halign, not the wrap target
/// a right-aligned run would otherwise span.
#[test]
fn measured_width_is_the_content_extent_not_the_wrap_target() {
    let c = TextShaper::new();
    let wrap = 290.0_f32;
    let widths: Vec<f32> = ALL
        .iter()
        .map(|&halign| c.measure("hi\nyo", shape(wrap, halign)).extent.size.w)
        .collect();
    for (halign, w) in ALL.iter().zip(&widths) {
        assert_eq!(
            *w, widths[0],
            "{halign:?} measured {w} must match Left {}",
            widths[0]
        );
    }
    assert_eq!(
        widths[0], 19.0,
        "the wider line, \"yo\", ceiled — not the {wrap} px wrap target",
    );
}

#[test]
fn an_empty_buffer_caret_is_at_the_block_origin() {
    let ui = cosmic_ui();
    for halign in ALL {
        let x = ui.ui().shaper().cursor_xy("", 0, shape(300.0, halign)).x;
        assert_eq!(x, 0.0, "{halign:?} empty caret");
    }
}

/// Regression: a multi-line editor whose content fits the wrap target must still shape through
/// the wrap path so cosmic bakes per-line `set_align` offsets; otherwise `cursor_xy` reads an
/// aligned entry while the encoder paints an unaligned one.
#[test]
fn rendered_buffer_uses_per_line_align_even_when_content_fits() {
    let mut h = cosmic_ui();
    let buf = String::from("hi\nyo");
    let mut record = |ui: &mut Ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::new(buf.as_str())
                    .id(WidgetId::from_hash("fits-ml"))
                    .multiline(true)
                    .text_align(Align::TOP_RIGHT)
                    .size((300.0, 120.0))
                    .show(ui)
                    .node(ui)
            })
            .inner
    };
    h.frame_value(&mut record);
    let node = h.frame_value(&mut record);
    let node = block_of(&h, node);
    let texts = h.ui().node_texts(Layer::Main, node);
    assert_eq!(texts.len(), 1, "one text on the block");
    let key = texts[0].key;
    assert_eq!(
        key.line_align(),
        LineAlign::Right,
        "rendered buffer must carry the user's halign in its cache key (got {:?})",
        key.line_align(),
    );
    assert!(
        key.wrap_width().is_some(),
        "rendered buffer must have a finite wrap target so cosmic per-line align fires",
    );
}

/// Regression: with the slot cache keyed on width and halign, layout must hit it on every
/// steady-state frame, or per-frame text cost grows with glyph count. `measure_calls` bumps even
/// on a cosmic-cache hit, so compare the delta across stable frames.
#[test]
fn stable_multiline_holds_constant_per_frame_cost() {
    let mut h = cosmic_ui();
    let buf = String::from("hi\nyo");
    let mut record = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf.as_str())
                .id(WidgetId::from_hash("stable-ml"))
                .multiline(true)
                .text_align(Align::TOP_RIGHT)
                .size((300.0, 120.0))
                .show(ui);
        });
    };
    h.prime(2, &mut record);
    let a = h.ui().shaper().measure_calls();
    h.frame(&mut record);
    let b = h.ui().shaper().measure_calls();
    let per_frame = b - a;
    for i in 0..5 {
        let before = h.ui().shaper().measure_calls();
        h.frame(&mut record);
        let after = h.ui().shaper().measure_calls();
        assert_eq!(
            after - before,
            per_frame,
            "frame {i}: per-frame measure cost changed (baseline {per_frame}, this frame {})",
            after - before,
        );
    }
}

/// End-to-end: an empty, unfocused multi-line editor with a long placeholder and
/// `text_align(RIGHT)` shapes the placeholder through layout. Pins that `TextShape` carries
/// `TOP_RIGHT`, the cached buffer key `LineAlign::Right`, and a finite wrap target; else the
/// placeholder would render left-aligned.
#[test]
fn placeholder_per_line_aligns_under_wrap() {
    let mut h = cosmic_ui();
    let buf = String::new();
    let mut record = |ui: &mut Ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::new(buf.as_str())
                    .id(WidgetId::from_hash("ph-ml"))
                    .multiline(true)
                    .text_align(Align::TOP_RIGHT)
                    .placeholder("type a paragraph here — long enough to actually wrap")
                    .size((300.0, 120.0))
                    .show(ui)
                    .node(ui)
            })
            .inner
    };
    h.frame_value(&mut record);
    let node = h.frame_value(&mut record);
    let store = h.ui().record_store();
    let interned_text = store.text.interned();
    let node = block_of(&h, node);
    let tree = h.ui().tree(Layer::Main);
    let shape_align = tree.shapes_of(node).find_map(|s| match s {
        ShapeRecord::Text { align, text, .. } => {
            Some((*align, interned_text.resolve(text.span).to_owned()))
        }
        _ => None,
    });
    let (shape_align, shape_text) = shape_align.expect("placeholder paints as a TextShape");
    assert_eq!(shape_align, Align::TOP_RIGHT);
    assert!(
        shape_text.contains("type a paragraph"),
        "rendered text must be the placeholder, got {shape_text:?}",
    );
    let texts = h.ui().node_texts(Layer::Main, node);
    assert_eq!(texts.len(), 1, "one text on the block");
    let key = texts[0].key;
    assert_eq!(
        key.line_align(),
        LineAlign::Right,
        "placeholder buffer must carry the user's halign in its cache key",
    );
    assert!(
        key.wrap_width().is_some(),
        "placeholder buffer must have a finite wrap target so cosmic per-line align fires",
    );
}

#[test]
fn stable_editor_uses_one_direct_layout_probe() {
    for (multiline, selected) in [(false, false), (true, true)] {
        let mut h = Harness::new(UVec2::new(400, 80));
        let id = WidgetId::from_hash((multiline, selected));
        let text = String::from("editable text across two lines\nwith a selection");
        let text_len = text.len();
        let mut record = |ui: &mut Ui| {
            TextEdit::new(text.as_str())
                .id(id)
                .multiline(multiline)
                .size((240.0, 60.0))
                .show(ui);
        };
        h.prime(2, &mut record);
        if selected {
            h.ui_mut().focus(id);
            h.ui_mut().with_state::<TextEditState, _>(id, |_, state| {
                state.edit.selection = Some(0);
                state.edit.caret = TextPos::downstream(text_len);
            });
            h.frame(&mut record);
        }
        let before = h.ui().shaper().measure_calls();
        h.frame(&mut record);
        assert_eq!(
            h.ui().shaper().measure_calls() - before,
            1,
            "multiline={multiline}, selected={selected}: measurement, caret, and selection must share one direct layout probe",
        );
    }
}

/// A face too small to draw is never shaped.
#[test]
fn a_face_too_small_to_draw_reaches_no_shaper() {
    for (font_size, line_height_factor, calls) in [(16.0, 1.2, 1), (0.0, 1.2, 0), (16.0, 0.0, 0)] {
        let mut h = Harness::new(UVec2::new(400, 80));
        let mut style = h.ui_mut().theme_part::<WidgetsTheme>().text_edit.clone();
        style.looks.normal.text = TextStyleOverrides::NONE
            .with_font_size(font_size)
            .with_line_height_factor(line_height_factor);
        let mut record = |ui: &mut Ui| {
            TextEdit::new("text").auto_id().style(&style).show(ui);
        };
        h.prime(2, &mut record);
        let before = h.ui().shaper().measure_calls();
        h.frame(&mut record);
        let label = format!("{font_size} pt, {line_height_factor}");
        assert_eq!(h.ui().shaper().measure_calls() - before, calls, "{label}");
    }
}
