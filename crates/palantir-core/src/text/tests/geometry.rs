use super::*;
use crate::primitives::geometry::urect::URect;
use crate::primitives::math::domain::MAX_LANE;
use crate::primitives::paint::raster_image::RasterOutcome;
use crate::text::font_scope::suite_internals::INTER;
use crate::text::hard_lines::hard_lines;
use crate::text::probe::{Caret, TextProbe};
use crate::text::raster_edge_max::RasterEdgeMax;
use crate::text::run_placement::RunPlacement;
use crate::text::shaper::ShaperParts;
use std::ops;

/// `cursor_xy(...).x` on the mono fallback: each ASCII byte is `font_size * 0.5` wide, independent
/// of `line_height`. Empty text and zero offset give zero.
#[test]
fn cursor_xy_x_cases() {
    let cases: &[(&str, &str, usize, f32, f32, f32)] = &[
        ("zero_offset", "hello", 0, 16.0, 16.0, 0.0),
        ("empty_string", "", 0, 16.0, 16.0, 0.0),
        ("mono_one_char", "abc", 1, 16.0, 16.0, 8.0),
        ("mono_two_chars", "abc", 2, 16.0, 16.0, 16.0),
        ("mono_three_chars", "abc", 3, 16.0, 16.0, 24.0),
        ("line_height_independent_short", "abc", 2, 16.0, 16.0, 16.0),
        ("line_height_independent_tall", "abc", 2, 16.0, 24.0, 16.0),
        // Byte 3 of "éa" ends after `a`: two chars in, not three bytes.
        ("multibyte_counts_chars", "éa", 3, 16.0, 16.0, 16.0),
    ];
    let m = TextShaper::test_mono();
    for (label, text, offset, font_size, line_height, expected) in cases {
        assert_eq!(
            m.cursor_xy(text, *offset, shape(*font_size).leading(*line_height))
                .x,
            *expected,
            "case: {label}"
        );
    }
}

/// Caret x at each byte boundary advances with the run's reading direction, from the edge the
/// direction starts on.
///
/// LTR, bundled Inter at 16 px: advances h 9.4609375, e 9.328125, l 3.875, o 9.59375; the carets
/// are their running sums.
///
/// RTL: no bundled face covers Hebrew, so each letter is the 10.5 px missing-glyph box. Byte 0
/// sits at the right edge, 4 × 10.5 = 42, and the caret walks left. Letters are two bytes, so odd
/// offsets resolve to the caret after the letter.
#[test]
fn cursor_xy_walks_with_the_paragraph_direction() {
    let shaper = TextShaper::new();
    let shape = ui_shape(16.0);
    let carets = |text: &str| -> Vec<f32> {
        (0..=text.len())
            .map(|i| shaper.cursor_xy(text, i, shape).x)
            .collect()
    };

    // Each advance is a multiple of 1/128, so every sum is exact in f32.
    let (h, e, l, o) = (9.4609375, 9.328125, 3.875, 9.59375);
    assert_eq!(
        carets("hello"),
        [
            0.0,
            h,
            h + e,
            h + e + l,
            h + e + 2.0 * l,
            h + e + 2.0 * l + o
        ],
    );

    let rtl_text = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    assert_eq!(
        carets(rtl_text),
        [42.0, 31.5, 31.5, 21.0, 21.0, 10.5, 10.5, 0.0, 0.0],
    );
    // The extent spans every glyph, not just the last in the array (leftmost in RTL). One letter
    // alone rounds 10.5 up to 11.
    assert_eq!(shaper.measure(rtl_text, shape).extent.size.w, 42.0);
    assert_eq!(shaper.measure("\u{5e9}", shape).extent.size.w, 11.0);
}

#[test]
fn byte_at_xy_mono_fallback() {
    // Mono shaper: glyph_w = 8 px at 16 px font; `byte_at_xy` ignores y and picks the boundary
    // whose prefix-x is closest to `target_x`.
    let m = TextShaper::test_mono();
    let cases: &[(&str, f32, usize)] = &[
        ("origin", 0.0, 0),
        ("first_boundary", 8.0, 1),
        ("mid_glyph_rounds_to_nearer_boundary", 11.0, 1),
        ("mid_glyph_rounds_to_nearer_boundary_other", 13.0, 2),
        ("past_end_clamps", 100.0, 5),
    ];
    for (label, x, expected) in cases {
        let got = m.byte_at_xy("hello", *x, 0.0, shape(16.0));
        assert_eq!(got, *expected, "case: {label}");
    }
    // Two-byte chars: x = 16 is after the second `é`, byte 4, not byte 2.
    assert_eq!(m.byte_at_xy("ééé", 16.0, 0.0, shape(16.0)), 4);
}

/// Real shaping: each caret x of "hello" hits back to its own offset, and either side of a
/// glyph's midpoint picks the nearer edge (`h` spans 0 to 9.4609375, midpoint 4.73046875). An x
/// past the end clamps.
#[test]
fn byte_at_xy_cosmic_path_hits_each_caret_and_clamps() {
    let m = TextShaper::new();
    let s = "hello";
    let shape = ui_shape(16.0);
    let probes: Vec<usize> = (0..=s.len())
        .map(|i| m.byte_at_xy(s, m.cursor_xy(s, i, shape).x, 0.0, shape))
        .collect();
    assert_eq!(probes, [0, 1, 2, 3, 4, 5]);
    assert_eq!(m.byte_at_xy(s, 4.7, 0.0, shape), 0);
    assert_eq!(m.byte_at_xy(s, 4.8, 0.0, shape), 1);
    assert_eq!(
        m.byte_at_xy(s, 10_000.0, 0.0, shape),
        s.len(),
        "x past end must clamp to text.len()",
    );
}

#[test]
fn selection_rects_empty_range_rewrites_the_buffer_empty() {
    let m = TextShaper::new();
    let mut out: Vec<Rect> = Vec::new();
    let pre = Rect::new(1.0, 2.0, 3.0, 4.0);
    out.push(pre); // pre-populate
    m.probe_layout("hello", ui_shape(16.0), |layout| {
        layout.selection_rects(5..5, &mut out);
    });
    assert!(out.is_empty(), "the stale rect {pre:?} is gone");
}

#[test]
fn selection_rects_match_cosmic_highlight_spans() {
    #[derive(Debug)]
    struct Case {
        label: &'static str,
        text: &'static str,
        range: ops::Range<usize>,
        max_width: Option<f32>,
    }

    let m = TextShaper::new();
    let cases = [
        Case {
            label: "single_line",
            text: "hello",
            range: 1..4,
            max_width: None,
        },
        Case {
            label: "hard_breaks",
            text: "abc\ndef\nghi",
            range: 0..11,
            max_width: None,
        },
        // "def" only: lines before and after the range emit nothing.
        Case {
            label: "middle_line_only",
            text: "abc\ndef\nghi",
            range: 4..7,
            max_width: None,
        },
        // "ef\ng" — spans lines 1–2, line 0 must emit nothing.
        Case {
            label: "tail_span",
            text: "abc\ndef\nghi",
            range: 5..9,
            max_width: None,
        },
        Case {
            label: "mixed_bidi",
            text: "abc אבג def",
            range: 2..12,
            max_width: None,
        },
        // A combining mark makes a two-`char` grapheme, and a ligature one glyph of several
        // graphemes; the range ends inside the ligature.
        Case {
            label: "multi_char_clusters",
            text: "e\u{301}ffi office",
            range: 1..12,
            max_width: None,
        },
        Case {
            label: "soft_wrap_and_graphemes",
            text: "á one two three four five",
            range: 0..27,
            max_width: Some(48.0),
        },
    ];
    for case in cases {
        let params = match case.max_width {
            Some(w) => ui_shape(16.0).width(w),
            None => ui_shape(16.0),
        };
        let mut expected = Vec::new();
        m.probe_layout(case.text, params, |layout| {
            let buffer = layout.buffer_for_test().unwrap();
            let start = probe::cursor_from_byte(buffer, case.text, case.range.start);
            let end = probe::cursor_from_byte(buffer, case.text, case.range.end);
            for run in buffer.layout_runs() {
                // Raw `highlight` marks a run whose line differs from both cursors as fully
                // selected; cosmic's editor guards with this line-range check, so the oracle must too.
                if run.line_i < start.line || run.line_i > end.line {
                    continue;
                }
                expected.extend(
                    run.highlight(start, end)
                        .map(|(x, w)| Rect::new(x, run.line_top, w, run.line_height)),
                );
            }
        });

        let mut actual: Vec<Rect> = Vec::new();
        m.probe_layout(case.text, params, |layout| {
            layout.selection_rects(case.range, &mut actual);
        });
        assert_eq!(
            actual.as_slice(),
            expected.as_slice(),
            "case: {}",
            case.label
        );
        // Independent of the oracle: hand-computed placement for partial ranges. A line is
        // 16 × 1.2 = 19.2 px, snapped to round(19.2 × 64) / 64 = 19.203125; the lines sit at
        // y = 0, line_height, 2 · line_height.
        let line_height = 19.203125;
        assert_eq!(
            16.0 * UI_LEADING,
            19.2,
            "premise: the leading `ui_shape` sets"
        );
        let ys: Vec<f32> = actual.iter().map(|r| r.min.y).collect();
        let want: &[f32] = match case.label {
            "single_line" => &[0.0],
            "middle_line_only" => &[line_height],
            "tail_span" => &[line_height, 2.0 * line_height],
            _ => continue,
        };
        assert_eq!(ys, want, "case: {}", case.label);
        for rect in &actual {
            assert_eq!(
                rect.size.h, line_height,
                "case: {}: one line tall",
                case.label
            );
        }
    }
}

/// A selection reports from the block's left edge as the carets do, though an aligned line lies
/// further right in its buffer: 100 px less the width of `hi`, or half of that.
#[test]
fn a_selection_of_an_aligned_line_starts_at_the_block() {
    let m = TextShaper::new();
    for (halign, share) in [
        (HAlign::Left, 0.0),
        (HAlign::Center, 0.5),
        (HAlign::Right, 1.0),
    ] {
        let mut rects = Vec::new();
        m.probe_layout("hi", ui_shape(16.0).width(100.0).halign(halign), |layout| {
            let run = layout
                .buffer_for_test()
                .unwrap()
                .layout_runs()
                .next()
                .unwrap();
            let glyphs_w: f32 = run.glyphs.iter().map(|glyph| glyph.w).sum();
            assert_eq!(run.glyphs[0].x, (100.0 - glyphs_w) * share, "{halign:?}");
            layout.selection_rects(0..2, &mut rects);
            let ends = [0, 2].map(|at| layout.caret(TextPos::downstream(at)).x);
            assert_eq!(rects.len(), 1, "{halign:?}");
            assert_eq!(rects[0].min.x, 0.0, "{halign:?}");
            assert_eq!([rects[0].min.x, rects[0].max().x], ends, "{halign:?}");
        });
    }
}

/// A selection inside one glyph of several graphemes splits the glyph in reading order, as the
/// carets inside it fall: from the right edge for a right-to-left glyph. No test face shapes an
/// RTL ligature, so the glyph is lam-alef's two Arabic glyphs merged into one over both
/// graphemes at x 0, w 5.808 + 3.504 = 9.312: the lam, bytes 0..2, is the right half,
/// `4.656..9.312`, and the alef, bytes 2..4, the left, `0..4.656`. cosmic-text's own
/// `LayoutRun::highlight` mirrors the two, so the oracle above holds only for left-to-right
/// clusters.
#[test]
fn a_selection_inside_an_rtl_ligature_follows_its_carets() {
    let m = TextShaper::new();
    m.load_font(ARABIC).expect("the Arabic test face loads");
    let text = "\u{644}\u{627}";
    m.probe_layout(text, ui_shape(16.0), |layout| {
        let buffer = layout.buffer_for_test().unwrap();
        let run = buffer.layout_runs().next().unwrap();
        assert_eq!(
            run.glyphs.len(),
            2,
            "fixture: the face shapes lam and alef apart"
        );
        let w = run.glyphs[0].w + run.glyphs[1].w;
        let merged = [cosmic_text::LayoutGlyph {
            start: 0,
            end: text.len(),
            x: 0.0,
            w,
            ..run.glyphs[0].clone()
        }];
        assert!(merged[0].level.is_rtl(), "fixture: an RTL glyph");
        let ligature = cosmic_text::LayoutRun {
            glyphs: &merged,
            ..run
        };
        let half = w / 2.0;
        for (bytes, want) in [(0..2, (half, w)), (2..4, (0.0, half))] {
            let selection =
                cosmic_text::Cursor::new(0, bytes.start)..cosmic_text::Cursor::new(0, bytes.end);
            let mut rects = Vec::new();
            probe::run_selection_rects(&ligature, &selection, &mut rects);
            let spans: Vec<_> = rects.iter().map(|r| (r.min.x, r.max().x)).collect();
            assert_eq!(spans, [want], "{bytes:?}");
        }
    });
}

/// A shaped buffer breaks where `hard_lines` does, whichever of the two split it: every text of up
/// to five of a letter, a `\r`, a `\n` and a separator cosmic does not split at.
#[test]
fn a_buffer_breaks_where_hard_lines_does() {
    let m = TextShaper::new();
    for len in 1..=5 {
        for code in 0..4_usize.pow(len) {
            let text: String = (0..len)
                .map(|at| ['a', '\r', '\n', '\u{2029}'][code / 4_usize.pow(at) % 4])
                .collect();
            m.probe_layout(&text, ui_shape(16.0), |probe| {
                let buffer = probe.buffer_for_test().unwrap();
                let lines: Vec<_> = buffer.lines.iter().map(BufferLine::text).collect();
                assert_eq!(lines, hard_lines(&text).collect::<Vec<_>>(), "{text:?}");
            });
        }
    }
}

/// A hard line holds one bidi paragraph, whichever character ends it: cosmic refuses a line whose
/// paragraphs run in two directions, and a paragraph with no letter runs left to right. Unbounded,
/// a line a paragraph, the empty ones too; cut, the first line alone.
#[test]
fn every_paragraph_separator_ends_a_line() {
    let m = TextShaper::new();
    let font = ui_shape(16.0).font;
    for (text, want) in [
        ("\u{5d0}\u{2029}hello", 2),
        ("a\u{2029}\u{5d0}", 2),
        ("\u{85}\u{5d0}", 2),
        ("\u{5d0}\u{2029}\u{2029}", 3),
        ("abc\u{1c}\u{5d0}", 2),
        ("a\u{2028}b", 2),
        ("a\u{b}b\u{c}c", 3),
    ] {
        let rows = |wrap: TextWrap, max_width: Option<f32>| {
            let probe = ShaperParts::of(&m).layout(&TextRun {
                text,
                font,
                wrap,
                align: Align::LEFT,
                max_width,
            });
            probe.buffer_for_test().unwrap().layout_runs().count()
        };
        assert_eq!(rows(TextWrap::Wrap, None), want, "{text:?} unbounded");
        assert_eq!(rows(TextWrap::Wrap, Some(40.0)), want, "{text:?} wrapped");
        for wrap in [
            TextWrap::Truncate,
            TextWrap::Ellipsis,
            TextWrap::EllipsisMiddle,
        ] {
            assert_eq!(rows(wrap, Some(20.0)), 1, "{text:?} {wrap:?}");
        }
    }
}

/// Byte offsets map to cosmic cursors through the shaped buffer's own lines, so every ending
/// (`\n`, `\r`, `\r\n`, a separator of three bytes) starts a line there, and a `\n\r` is two. Rows
/// are `(offset, line, idx, back)`: the cursor an offset maps to and the offset it maps back to. An
/// offset inside a longer ending sits at its line's end; one past the text clamps to the end.
#[test]
fn byte_offsets_map_through_cosmic_lines() {
    // (offset, line, index, back)
    type Row = (usize, usize, usize, usize);

    let m = TextShaper::new();
    let rows: &[(&str, &[Row])] = &[
        (
            "ab\ncde\nfg",
            &[
                (0, 0, 0, 0),
                (2, 0, 2, 2),
                (3, 1, 0, 3),
                (6, 1, 3, 6),
                (7, 2, 0, 7),
                (9, 2, 2, 9),
            ],
        ),
        ("ab\rcd", &[(2, 0, 2, 2), (3, 1, 0, 3), (5, 1, 2, 5)]),
        (
            "ab\r\ncd",
            &[(2, 0, 2, 2), (3, 0, 2, 2), (4, 1, 0, 4), (6, 1, 2, 6)],
        ),
        (
            "ab\n\rcd",
            &[(2, 0, 2, 2), (3, 1, 0, 3), (4, 2, 0, 4), (6, 2, 2, 6)],
        ),
        (
            "a\n\r\nb",
            &[(1, 0, 1, 1), (2, 1, 0, 2), (3, 1, 0, 2), (4, 2, 0, 4)],
        ),
        (
            "ab\u{2029}cd",
            &[
                (2, 0, 2, 2),
                (3, 0, 2, 2),
                (5, 1, 0, 5),
                (7, 1, 2, 7),
                (99, 1, 2, 7),
            ],
        ),
        (
            "ab\ncd",
            &[(6, 1, 2, 5), (99, 1, 2, 5), (usize::MAX, 1, 2, 5)],
        ),
    ];
    for &(text, offsets) in rows {
        m.probe_layout(text, ui_shape(16.0), |layout| {
            let buffer = layout.buffer_for_test().unwrap();
            for &(offset, line, idx, back) in offsets {
                let cursor = probe::cursor_from_byte(buffer, text, offset);
                assert_eq!(
                    (cursor.line, cursor.index),
                    (line, idx),
                    "{text:?} at {offset}"
                );
                assert_eq!(
                    probe::cursor_to_byte(buffer, text, cursor),
                    back,
                    "{text:?} at {offset}"
                );
            }
        });
    }
}

/// A truncated run shapes its kept prefix and the ellipsis, so a hit answers a source byte no later
/// than the cut, on a char boundary: `"ééééé"` cut to `"é…"` answers 0 or 2, never 3.
#[test]
fn a_truncated_run_hits_inside_its_kept_prefix() {
    let m = TextShaper::new();
    let text = "ééééé";
    let font = ui_shape(16.0).font;
    let width = ShaperParts::of(&m)
        .layout(&TextRun::new("é…", font))
        .size()
        .w;
    let probe = ShaperParts::of(&m).layout(&TextRun {
        text,
        font,
        wrap: TextWrap::Ellipsis,
        align: Align::LEFT,
        max_width: Some(width + 0.5),
    });
    assert_eq!(probe.size().w, width, "premise: the run is cut to \"é…\"");
    // The kept `é` advances 9.328125: x left of its midpoint 4.6640625
    // answers byte 0, the rest (ellipsis included) answers the cut at byte 2.
    assert_eq!(probe.caret(TextPos::downstream(2)).x, 9.328125);
    let mut x = -2.0;
    while x < width + 4.0 {
        let want = if x < 4.6640625 { 0 } else { 2 };
        assert_eq!(probe.hit(Vec2::new(x, 5.0)).byte, want, "x {x}");
        x += 0.5;
    }
    assert_eq!(
        probe.caret(TextPos::downstream(8)).x,
        probe.caret(TextPos::downstream(2)).x,
        "past the cut sits at the cut"
    );
}

/// A middle cut shapes `prefix…suffix`, and a probe maps both kept ends to their source bytes: a
/// byte the cut dropped sits at the end of the prefix, as one past a trailing cut does.
#[test]
fn a_middle_cut_run_maps_its_kept_suffix_to_the_source() {
    let m = TextShaper::new();
    let text = "DeepSNR_weights_v2_final.onnx\nsecond line";
    let font = ui_shape(16.0).font;
    let run = TextRun {
        text,
        font,
        wrap: TextWrap::EllipsisMiddle,
        align: Align::LEFT,
        max_width: Some(120.0),
    };
    // One probe at a time: each holds the shaper's borrow.
    let shown = ShaperParts::of(&m)
        .layout(&run)
        .buffer_for_test()
        .unwrap()
        .lines[0]
        .text()
        .to_owned();
    // The cut shaped on its own: the same glyphs at the same advances.
    let cut_end = ShaperParts::of(&m)
        .layout(&TextRun::new(&shown, font))
        .caret(TextPos::downstream(shown.len()))
        .x;
    let (prefix, suffix) = shown.split_once('\u{2026}').expect("premise: a middle cut");
    let line_end = text.find('\n').unwrap();
    let suffix_start = line_end - suffix.len();
    assert_eq!(&text[suffix_start..line_end], suffix, "premise: {shown:?}");
    assert!(
        prefix.len() < suffix_start,
        "premise: the cut dropped bytes"
    );

    let probe = ShaperParts::of(&m).layout(&run);
    assert_eq!(
        probe.caret(TextPos::downstream(line_end)).x,
        cut_end,
        "the line's end is the cut's end"
    );
    assert_eq!(
        probe.hit(Vec2::new(probe.size().w + 2.0, 5.0)).byte,
        line_end
    );
    for byte in suffix_start..line_end {
        let caret = probe.caret(TextPos::downstream(byte)).x;
        let next = probe.caret(TextPos::downstream(byte + 1)).x;
        assert!(caret < next, "byte {byte} advances: {caret} then {next}");
        assert_eq!(
            probe
                .hit(Vec2::new(f32::midpoint(caret, next) - 0.25, 5.0))
                .byte,
            byte,
            "byte {byte}"
        );
    }
    let dropped = usize::midpoint(prefix.len(), suffix_start);
    assert_eq!(
        probe.caret(TextPos::downstream(dropped)).x,
        probe.caret(TextPos::downstream(prefix.len())).x,
        "a dropped byte sits at the cut"
    );
}

/// The probe maps through the cut the shaper recorded, not by comparing the two texts: a source
/// made of `…` matches the marker wherever the cut falls, and its kept `.onnx` still maps back to
/// the source's last bytes.
#[test]
fn a_middle_cut_of_ellipses_maps_by_the_recorded_cut() {
    let m = TextShaper::new();
    let text = format!("{}.onnx", "\u{2026}".repeat(30));
    let font = ui_shape(16.0).font;
    let run = TextRun {
        text: &text,
        font,
        wrap: TextWrap::EllipsisMiddle,
        align: Align::LEFT,
        max_width: Some(120.0),
    };
    let shown = ShaperParts::of(&m)
        .layout(&run)
        .buffer_for_test()
        .unwrap()
        .lines[0]
        .text()
        .to_owned();
    let kept_end = &text[text.len() - ".onnx".len()..];
    assert!(
        shown.len() < text.len() && shown.ends_with(kept_end),
        "premise: the cut keeps the extension, {shown:?}"
    );
    let cut_end = ShaperParts::of(&m)
        .layout(&TextRun::new(&shown, font))
        .caret(TextPos::downstream(shown.len()))
        .x;
    let probe = ShaperParts::of(&m).layout(&run);
    assert_eq!(
        probe.caret(TextPos::downstream(text.len())).x,
        cut_end,
        "the source's end is the cut's end"
    );
    for byte in text.len() - ".onnx".len()..text.len() {
        let caret = probe.caret(TextPos::downstream(byte)).x;
        let next = probe.caret(TextPos::downstream(byte + 1)).x;
        assert_eq!(
            probe
                .hit(Vec2::new(f32::midpoint(caret, next) - 0.25, 5.0))
                .byte,
            byte,
            "byte {byte}"
        );
    }
}

/// Two-line buffer: the line-1 caret sits one line (16 × 1.2 = 19.2 px, snapped to
/// round(19.2 × 64) / 64) below line 0.
#[test]
fn cursor_xy_multiline_y_top_advances_per_line() {
    let m = TextShaper::new();
    let line_height = 19.203125;
    for (byte, y_top) in [(0, 0.0), (4, line_height)] {
        assert_eq!(
            m.cursor_xy("abc\ndef", byte, ui_shape(16.0)),
            Caret {
                x: 0.0,
                y_top,
                line_height,
            },
            "byte {byte}",
        );
    }
}

/// Right-aligned multi-line buffer: the caret at byte 4 ("abc\n|") lands on the empty second
/// line. Cosmic reports `x = 0` there whatever the alignment, so the empty-line branch uses
/// `empty_line_x`. That edge is the block's, not the wrap target's: measuring against the wrap
/// target would align twice.
#[test]
fn cursor_xy_on_empty_line_respects_right_align() {
    let m = TextShaper::new();
    let text = "abc\n";
    let shape = ui_shape(16.0).width(200.0).halign(HAlign::Right);
    let block = m.measure(text, shape).extent.size.w;
    // "abc" is 28 px, far narrower than the 200 px wrap target.
    assert_eq!(block, 28.0);
    let line_height = 19.203125;
    assert_eq!(
        m.cursor_xy(text, text.len(), shape),
        Caret {
            x: block,
            y_top: line_height,
            line_height,
        },
        "right-aligned caret on the empty trailing line sits at the block's \
         right edge",
    );
    // Left-aligned still anchors at zero.
    assert_eq!(
        m.cursor_xy(text, text.len(), shape.halign(HAlign::Left)).x,
        0.0,
    );
}

/// The lines of a run no width binds align against the widest of them. `"wide enough"` is bytes
/// 0..11, the empty line 12, `"tail"` 13..17.
#[test]
fn the_lines_of_an_unbounded_run_align_against_the_widest() {
    let m = TextShaper::new();
    let run = |wrap, align| TextRun {
        text: "wide enough\n\ntail",
        font: ui_shape(16.0).font,
        wrap,
        align,
        max_width: None,
    };
    for wrap in [TextWrap::SingleLine, TextWrap::Wrap] {
        let left = ShaperParts::of(&m).layout(&run(wrap, Align::LEFT)).size();
        // Three lines of 19.203125 are 57.609375, in whole pixels.
        assert_eq!(left.h, 58.0, "{wrap:?}");
        for align in [Align::LEFT, Align::CENTER, Align::RIGHT] {
            let probe = ShaperParts::of(&m).layout(&run(wrap, align));
            assert_eq!(probe.size(), left, "{wrap:?} {align:?}");
            let [wide_end, tail, tail_end] =
                [11, 13, 17].map(|byte| probe.caret(TextPos::downstream(byte)).x);
            match align.halign() {
                HAlign::Right => assert_eq!(tail_end, wide_end, "{wrap:?}"),
                HAlign::Center => assert!(
                    (tail + tail_end - wide_end).abs() <= 1.0 / 64.0,
                    "{wrap:?}: {tail} and {tail_end} center on {wide_end} / 2",
                ),
                _ => assert_eq!(tail, 0.0, "{wrap:?}"),
            }
        }
    }
}

/// A Hebrew line reads from the right edge, so with no width each of its lines starts there.
#[test]
fn unbounded_hebrew_lines_share_their_right_edge() {
    let m = TextShaper::new();
    m.load_font(HEBREW).expect("the Hebrew test face loads");
    // Two bytes a letter: the second line's two letters are bytes 11..15.
    let probe = ShaperParts::of(&m).layout(&TextRun {
        text: "\u{5d0}\u{5d1}\u{5d2}\u{5d3}\u{5d4}\n\u{5d5}\u{5d6}",
        font: ui_shape(16.0).font,
        wrap: TextWrap::SingleLine,
        align: Align::default(),
        max_width: None,
    });
    assert_eq!(
        probe.caret(TextPos::downstream(11)).x,
        probe.caret(TextPos::downstream(0)).x
    );
    // The size is in whole pixels.
    assert_eq!(probe.caret(TextPos::downstream(0)).x.ceil(), probe.size().w);
}

/// A width-bounded run measures its glyphs, not the distance from the wrap target's left edge.
/// Cosmic anchors a line where alignment and direction put it, so the gap before a
/// non-left-aligned run would count as width (200 px for 43 px of glyphs). The RTL row is
/// reachable without `text_align`: cosmic lays RTL runs out leftward from `line_width`
/// (`shape.rs`'s `start_x`), so `HAlign::Auto` hit it too.
#[test]
fn a_bounded_run_measures_its_glyphs_not_the_gap_before_them() {
    // The RTL row is Arabic, which no bundled face covers; load the Arabic test face.
    let mut m = CosmicMeasure::new(FontScope::Bundled);
    m.load_font(ARABIC.into())
        .expect("the Arabic test face loads");
    let wrap = 200.0;
    let bounded = |halign| ui_shape(16.0).width(wrap).halign(halign);
    // Natural widths far under the 200 px target, or a measurement that ran to the target would
    // pass by accident.
    for (label, text, natural) in [("LTR", "ab cd", 43.0), ("RTL", "مرحبا بالعالم", 78.0)]
    {
        let unbounded = m.measure(text, ui_shape(16.0)).size.w;
        assert_eq!(unbounded, natural, "{label}");
        // The run fits on one line, so binding a width changes only where cosmic puts the glyphs.
        for halign in [
            HAlign::Auto,
            HAlign::Left,
            HAlign::Center,
            HAlign::Right,
            HAlign::Stretch,
        ] {
            let measured = m.measure(text, bounded(halign)).size.w;
            assert_eq!(
                measured, unbounded,
                "{label} {halign:?}: bounded {measured} must equal natural {unbounded}",
            );
        }
    }
}

fn row_bytes(probe: &TextProbe<'_>, pos: TextPos) -> ops::Range<usize> {
    let row = probe.row_range(pos);
    row.start.byte..row.end.byte
}

/// A wrap that drops nothing leaves one byte on two rows, and the side says which: twenty `a`s
/// eight to a row, at a width half an `a` past eight, break at 8 and 16. A hit answers the side of
/// the row it was on.
#[test]
fn a_byte_at_a_soft_wrap_has_two_places() {
    let m = TextShaper::new();
    let text = "a".repeat(20);
    let line_height = 19.203125;
    let a = m.cursor_xy(&text, 1, ui_shape(16.0)).x;
    m.probe_layout(&text, ui_shape(16.0).width(8.5 * a), |probe| {
        let caret = |pos| {
            let Caret { x, y_top, .. } = probe.caret(pos);
            (x, y_top)
        };
        assert_eq!(caret(TextPos::upstream(8)), (8.0 * a, 0.0));
        assert_eq!(caret(TextPos::downstream(8)), (0.0, line_height));
        for (pos, row) in [
            (TextPos::upstream(8), 0..8),
            (TextPos::downstream(8), 8..16),
            (TextPos::upstream(16), 8..16),
            (TextPos::downstream(20), 16..20),
        ] {
            assert_eq!(row_bytes(&probe, pos), row, "{pos:?}");
        }
        for (x, y, hit) in [
            (0.0, 1.5 * line_height, TextPos::downstream(8)),
            (8.4 * a, 0.5 * line_height, TextPos::upstream(8)),
            (3.0, -1.0, TextPos::downstream(0)),
            (3.0, 3.0 * line_height, TextPos::upstream(20)),
        ] {
            assert_eq!(probe.hit(Vec2::new(x, y)), hit, "({x}, {y})");
        }
    });
}

/// Every row has a place of its own, where the wrap cuts a cluster too, so Down and Up step a row
/// at a time and no byte is read on the wrong one: a thumb and its skin tone, 8 bytes in one
/// cluster, are two 10.5 px boxes in a face without them, so at 18 px the cluster's start is on one
/// row and its end on the next.
#[test]
fn every_row_has_a_place_of_its_own() {
    let m = TextShaper::new();
    let text = "a\u{1f44d}\u{1f3fd}b";
    m.probe_layout(text, ui_shape(16.0).width(18.0), |probe| {
        for (idx, bytes) in [0..1, 1..1, 9..9, 9..10].into_iter().enumerate() {
            let mid = (idx as f32 + 0.5) * 19.203125;
            for x in [-1.0, 1.0, 9.0, 40.0] {
                let hit = probe.hit(Vec2::new(x, mid));
                assert_eq!(row_bytes(&probe, hit), bytes, "row {idx} x {x}");
                let caret = probe.caret(hit);
                assert_eq!(caret.y_top + 0.5 * caret.line_height, mid);
                let row = probe.row_range(hit);
                for end in [row.start, row.end] {
                    assert_eq!(row_bytes(&probe, end), bytes, "row {idx}");
                }
            }
        }
    });
}

/// A word wider than the wrap that runs against its paragraph, after another of its direction,
/// shows every letter: Hebrew letters in a Latin line, Latin ones in a Hebrew line, at a width the
/// second word fills more than once. A line beside it keeps its word breaks: `aa bbb` at 40 px.
#[test]
fn a_long_word_against_its_paragraph_keeps_every_letter() {
    let m = TextShaper::new();
    let shalom = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    let long = shalom.repeat(8);
    for (text, width) in [
        (format!("see {shalom} {long} ok"), 300.0),
        (format!("see {shalom} {long} ok"), 120.0),
        (format!("{shalom} see {} {shalom}", "w".repeat(40)), 200.0),
    ] {
        m.probe_layout(&text, ui_shape(16.0).width(width), |probe| {
            let mut shown = vec![false; text.len()];
            for run in probe.buffer_for_test().unwrap().layout_runs() {
                assert!(!run.glyphs.is_empty(), "{text:?} at {width}");
                for glyph in run.glyphs {
                    shown[glyph.start..glyph.end].fill(true);
                }
            }
            for (at, ch) in text.char_indices().filter(|(_, ch)| *ch != ' ') {
                assert!(shown[at], "{text:?} at {width} loses {ch:?} at {at}");
            }
        });
    }
    let text = format!("aa bbb\nsee {shalom} {long}");
    m.probe_layout(&text, ui_shape(16.0).width(40.0), |probe| {
        assert_eq!(row_bytes(&probe, TextPos::downstream(0)), 0..2);
        assert_eq!(row_bytes(&probe, TextPos::downstream(3)), 3..6);
    });
}

/// The blanks a wrap drops sit at the end of the row before them: `"hello  hi hello"` at 38 px
/// breaks into `0..5`, `7..9` and `10..15`, so bytes 5 and 6 both sit after the first `hello`,
/// whose advances are h 9.4609375, e 9.328125, l 3.875 and o 9.59375.
#[test]
fn a_blank_a_wrap_dropped_sits_at_the_end_of_its_row() {
    let m = TextShaper::new();
    let line_height = 19.203125;
    m.probe_layout("hello  hi hello", ui_shape(16.0).width(38.0), |probe| {
        for (byte, row) in [(0, 0..5), (7, 7..9), (12, 10..15)] {
            assert_eq!(row_bytes(&probe, TextPos::downstream(byte)), row, "premise");
        }
        let at = |byte| {
            let Caret { x, y_top, .. } = probe.caret(TextPos::downstream(byte));
            (x, y_top)
        };
        let end = 9.4609375 + 9.328125 + 2.0 * 3.875 + 9.59375;
        assert_eq!([5, 6].map(at), [(end, 0.0); 2]);
        assert_eq!(at(7), (0.0, line_height));
    });
}

/// A point past a row's edge answers that end of the row, whatever its alignment and direction: the
/// short line of a centered or right-aligned block starts well right of the block's edge, and four
/// Hebrew letters, 42 px, start on the right.
#[test]
fn a_hit_past_a_rows_edge_answers_that_end() {
    let m = TextShaper::new();
    let line_height = 19.203125;
    for halign in [HAlign::Center, HAlign::Right] {
        let shape = ui_shape(16.0).width(300.0).halign(halign);
        m.probe_layout("wwwwww\nabc", shape, |probe| {
            let hit = |x| probe.hit(Vec2::new(x, 1.5 * line_height));
            assert_eq!(hit(0.0), TextPos::downstream(7), "{halign:?}");
            assert_eq!(
                hit(probe.size().w + 1.0),
                TextPos::upstream(10),
                "{halign:?}"
            );
        });
    }
    m.probe_layout("\u{5e9}\u{5dc}\u{5d5}\u{5dd}", ui_shape(16.0), |probe| {
        let hit = |x| probe.hit(Vec2::new(x, 0.0));
        assert_eq!(hit(-1.0), TextPos::upstream(8));
        assert_eq!(hit(43.0), TextPos::downstream(0));
    });
}

/// Caret and hit-test must stay exact inverses: `cursor_xy` subtracts the block origin and
/// `byte_at_xy` adds it back, so a sign slip in either breaks the round trip.
#[test]
fn caret_and_hit_test_round_trip_in_block_local_space() {
    let m = TextShaper::new();
    // Two hard-broken lines of different widths under right align: the narrow
    // line has a non-zero block-local offset, where an unpaired correction shows.
    let text = "wwwwww\ni";
    let shape = ui_shape(16.0).width(300.0).halign(HAlign::Right);
    for byte in [0usize, 1, 3, 6, 7, 8] {
        assert!(
            text.is_char_boundary(byte),
            "byte {byte} must be a boundary"
        );
        let caret = m.cursor_xy(text, byte, shape);
        // Probe just inside the caret so the hit lands on its glyph.
        let hit = m.byte_at_xy(
            text,
            caret.x + 0.5,
            caret.y_top + caret.line_height * 0.5,
            shape,
        );
        assert_eq!(hit, byte, "byte {byte} at x = {} round-trips", caret.x);
    }
}

/// A run's ink outsets, cross-checked against the rasterizer: glyphs drawn as the backend draws
/// them, from the block origin, at scale 1 and at 1/4. The pixels drawn must lie inside the block
/// grown by the outset, scaled and rounded out to physical pixels, and at scale 1 the outset no
/// more than one whole pixel past the coverage (the rounding up). At 1/4 the 64 px run draws at
/// 16 ppem, where stem darkening grows a side by 0.0121 and 0.015125 of the size, its bound.
///
/// Cases: an italic `f` hangs top right and tail left, at a variable face's regular and bold; a
/// synthetic italic leans right via skew, and its stem lies near enough the pen for the darkening
/// bound to reach left; a ring above a capital and a descender below leave the line box; a
/// negative left bearing starts left of the pen. A plain `x` stays inside on every side.
#[test]
fn ink_outsets_cover_what_the_rasterizer_draws() {
    let inter_regular_only = || {
        let mut m = CosmicMeasure::with_no_fonts();
        let family = m.load_font(INTER.into()).expect("the bundled Inter loads");
        (m, family)
    };
    // (label, text, slant, weight, leading = size, sides that must reach)
    let cases = [
        (
            "italic",
            "f",
            FontSlant::Italic,
            FontWeight::REGULAR,
            false,
            [true, false, true, false],
        ),
        (
            "bold italic",
            "f",
            FontSlant::Italic,
            FontWeight::BOLD,
            false,
            [true, false, true, false],
        ),
        (
            "ring and descender",
            "Åg",
            FontSlant::Normal,
            FontWeight::REGULAR,
            true,
            [false, true, false, true],
        ),
        (
            "negative bearing",
            "j",
            FontSlant::Normal,
            FontWeight::REGULAR,
            false,
            [true, false, false, false],
        ),
        (
            "inside",
            "x",
            FontSlant::Normal,
            FontWeight::REGULAR,
            false,
            [false, false, false, false],
        ),
    ];
    let synthetic = (
        "synthetic italic",
        "f",
        FontSlant::Italic,
        FontWeight::REGULAR,
        false,
        [true, false, true, false],
    );
    for (idx, (label, text, slant, weight, tight, reaches)) in
        cases.into_iter().chain([synthetic]).enumerate()
    {
        let (mut m, family) = if idx == cases.len() {
            inter_regular_only()
        } else {
            (CosmicMeasure::default(), FontFamily::SANS)
        };
        let base = if tight { shape(64.0) } else { ui_shape(64.0) };
        let request = base
            .family(family)
            .slant(slant)
            .weight(weight)
            .unbounded_request(text);
        let root = m.root(request, WrapFloor::Skip);
        let size = root.extent.size;
        let ink = root.extent.ink.to_array();
        for scale in [1.0, 0.25] {
            let mut placed = Vec::new();
            m.extract_glyphs(
                request,
                RunPlacement {
                    origin: Vec2::ZERO,
                    scale,
                    bounds: None,
                },
                &mut placed,
            );
            let (mut lo, mut hi) = (glam::IVec2::MAX, glam::IVec2::MIN);
            for glyph in &placed {
                let outcome = m.rasterize_glyph(glyph.raster_key, RasterEdgeMax::FOREIGN);
                let RasterOutcome::Image(image) = outcome else {
                    continue;
                };
                let top_left = glam::IVec2::new(
                    glyph.physical_pos.x + image.bearing.x,
                    glyph.physical_pos.y - image.bearing.y,
                );
                lo = lo.min(top_left);
                hi = hi.max(top_left + image.size.as_ivec2());
            }
            // Each side's edge, outward positive: the left and top negated.
            let drawn = [-lo.x, -lo.y, hi.x, hi.y].map(|edge| edge as f32);
            let block = [0.0, 0.0, size.w, size.h];
            for side in 0..4 {
                let inked = ((block[side] + ink[side]) * scale).ceil();
                assert!(
                    drawn[side] <= inked,
                    "{label} at {scale}x: side {side} draws to {drawn:?}, ink {ink:?}",
                );
                if scale == 1.0 {
                    let past = (drawn[side] - block[side]).max(0.0);
                    assert!(
                        ink[side] <= past + 1.0,
                        "{label}: side {side} draws to {drawn:?}, ink {ink:?}",
                    );
                }
            }
        }
        for side in 0..4 {
            assert_eq!(
                ink[side] > 0.0,
                reaches[side],
                "{label}: side {side}, ink {ink:?}"
            );
        }
    }
}

/// A font size has no upper bound, and the ink past the block saturates at 65504, the largest f16
/// lane, rather than panicking: an italic `f` at 1e9 px reaches far past its left, right and
/// bottom edges, and its top stays inside.
#[test]
fn ink_past_an_f16_lane_saturates() {
    let mut m = CosmicMeasure::default();
    let request = ui_shape(1e9)
        .family(FontFamily::SANS)
        .slant(FontSlant::Italic)
        .unbounded_request("f");
    let root = m.root(request, WrapFloor::Skip);
    assert_eq!(
        root.extent.ink.to_array(),
        [MAX_LANE, 0.0, MAX_LANE, MAX_LANE]
    );
}

/// The y-cull keeps a line while its ink reaches into the clip. At 200 px on 200 px of leading a
/// `g` ends some 14 px past its line's box and an `Å` starts some 18 px above it, so a clip 10 px
/// clear of the box still draws the line, and one 40 px clear does not.
#[test]
fn the_y_cull_keeps_a_line_whose_ink_reaches_the_clip() {
    let mut m = CosmicMeasure::default();
    for (text, top, bottom, want) in [
        ("g\ng", 210, 400, (2, false)),
        ("g\ng", 240, 400, (1, true)),
        ("\u{c5}\n\u{c5}", 0, 190, (2, false)),
        ("\u{c5}\n\u{c5}", 0, 160, (1, true)),
    ] {
        let mut placed = Vec::new();
        let culled = m.extract_glyphs(
            shape(200.0).unbounded_request(text),
            RunPlacement {
                origin: Vec2::ZERO,
                scale: 1.0,
                bounds: Some(URect::new(0, top, 100, bottom - top)),
            },
            &mut placed,
        );
        assert_eq!((placed.len(), culled), want, "{text:?} in {top}..{bottom}");
    }
}

/// A mark keeps its place against its letter wherever the run goes: each glyph of a marked letter
/// moves 200 rows from a run at 100 to one at -100, and an origin 0.4 px off a row draws where the
/// row does.
#[test]
fn a_mark_keeps_its_row_against_its_letter() {
    let mut m = CosmicMeasure::default();
    for size in [16.0, 17.0, 23.0, 31.0] {
        let request = shape(size)
            .family(FontFamily::SANS)
            .unbounded_request("X\u{301}x\u{301}\u{302}g\u{323}");
        let mut rows = |y: f32| {
            let mut placed = Vec::new();
            m.extract_glyphs(
                request,
                RunPlacement {
                    origin: Vec2::new(0.0, y),
                    scale: 1.0,
                    bounds: None,
                },
                &mut placed,
            );
            placed
                .iter()
                .map(|glyph| glyph.physical_pos.y)
                .collect::<Vec<_>>()
        };
        let below = rows(100.0);
        assert!(
            below.iter().any(|row| *row != below[0]),
            "premise: {below:?}"
        );
        for (y, moved) in [(-100.0, -200), (99.6, 0), (100.4, 0), (-100.4, -200)] {
            let want: Vec<i32> = below.iter().map(|row| row + moved).collect();
            assert_eq!(rows(y), want, "{size} px at {y}");
        }
    }
}

/// No line the y-cull leaves out draws a pixel in the clip, at any fraction of a pixel a scroll
/// stops at: a `g` and an `Å` pass over both edges of a clip of rows 100 to 104 in steps of 0.3 px,
/// at three scales.
#[test]
fn a_line_the_y_cull_leaves_out_draws_nothing_in_the_clip() {
    let mut m = CosmicMeasure::default();
    let (top, bottom) = (100, 104);
    let mut left_out = 0;
    for (text, scale) in [("g", 1.0), ("\u{c5}", 1.0), ("g", 0.35), ("\u{c5}", 1.7)] {
        let request = shape(24.0).unbounded_request(text);
        for step in 0..300 {
            let mut placement = RunPlacement {
                origin: Vec2::new(0.0, 40.0 + 0.3 * step as f32),
                scale,
                bounds: Some(URect::new(0, top, 100, bottom - top)),
            };
            let mut placed = Vec::new();
            if !m.extract_glyphs(request, placement, &mut placed) {
                continue;
            }
            left_out += 1;
            placement.bounds = None;
            m.extract_glyphs(request, placement, &mut placed);
            let glyph = placed[0];
            let outcome = m.rasterize_glyph(glyph.raster_key, RasterEdgeMax::FOREIGN);
            let RasterOutcome::Image(image) = outcome else {
                panic!("{outcome:?} is no image");
            };
            let y = glyph.physical_pos.y - image.bearing.y;
            let rows = y..y + image.size.y as i32;
            assert!(
                rows.end <= top as i32 || rows.start >= bottom as i32,
                "{text:?} at {placement:?} draws {rows:?}",
            );
        }
    }
    assert!(left_out > 0, "premise: the cull leaves lines out");
}
