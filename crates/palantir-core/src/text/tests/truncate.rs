use super::*;
use crate::text::shaper::ShaperParts;

#[test]
fn fitting_truncate_returns_the_unbounded_root_without_reshaping() {
    let mut text = TextSystem::cosmic();
    let widget_id = WidgetId::from_hash("fitting truncate");
    let fitting = shape(16.0).width(200.0).halign(HAlign::Center);

    // `capped_w` is the run's Inter width once cut to the 20 px bound. Ellipsis is narrower than
    // Truncate because its "…" must fit inside the same bound.
    for (ordinal, wrap, capped_w, end) in [
        (0u16, TextWrap::Truncate, 17.0, CutEnd::Flush),
        (1, TextWrap::Ellipsis, 14.0, CutEnd::Ellipsis),
    ] {
        let run_slot = slot_at(widget_id, ordinal);
        let natural = text.shape_run(run_slot, "ok", fitting.unbounded(), wrap);
        let calls = text.shaper().measure_calls();
        let resident = text.shaper().cosmic_cache_len();

        let fitted = text.shape_run(run_slot, "ok", fitting, wrap);
        assert_eq!(
            fitted.key, natural.key,
            "a fitting {wrap:?} must reuse the unbounded root's identity",
        );
        assert_eq!(fitted.size, natural.size);
        assert_eq!(fitted.intrinsic_min, natural.intrinsic_min);
        assert_eq!(
            text.shaper().measure_calls(),
            calls,
            "a fitting {wrap:?} must not dispatch a second shape",
        );
        assert_eq!(
            text.shaper().cosmic_cache_len(),
            resident,
            "a fitting {wrap:?} must not mint a bounded cache entry",
        );

        let truncated = text.shape_run(run_slot, "wider than twenty", fitting.width(20.0), wrap);
        assert_eq!(truncated.buffer_key().cut().unwrap().end, end);
        assert_eq!(truncated.size.w, capped_w, "{wrap:?} caps inside 20 px");
    }

    // A multi-line source collapses to its first line under Clip/Ellipsis, so the unbounded root
    // can't stand in even when its widest line fits.
    let multiline = text.shape_run(slot_at(widget_id, 2), "a\nb", fitting, TextWrap::Ellipsis);
    assert_eq!(
        multiline.buffer_key().cut(),
        Some(TextCut {
            prefix_end: 1,
            end: CutEnd::Ellipsis
        }),
        "multi-line text must resolve through the truncating path",
    );
    // One line at the 16 px leading `fitting` carries; the collapse makes a two-line source
    // measure one line tall.
    assert_eq!(multiline.size.h, one_line_h(fitting));
}

/// A second line is cut away under every width, none and a wide one alike, and the mark says so:
/// the run measures as `"ab…"` does, a middle cut too, whose line lost nothing to join over.
#[test]
fn an_ellipsis_marks_a_second_line_under_any_width() {
    let m = TextShaper::new();
    let run = |text, wrap, max_width| TextRun {
        text,
        font: ui_shape(16.0).font,
        wrap,
        align: Align::LEFT,
        max_width,
    };
    let marked = ShaperParts::of(&m)
        .layout(&run("ab…", TextWrap::SingleLine, None))
        .size();
    for width in [None, Some(400.0)] {
        let cut = ShaperParts::of(&m)
            .layout(&run("ab\ncd", TextWrap::Ellipsis, width))
            .size();
        assert_eq!(cut, marked, "at {width:?}");
    }

    let mut c = CosmicMeasure::default();
    let shape = ui_shape(16.0);
    for width in [marked.w, marked.w + 4.0, 400.0, WrapBound::WIDEST] {
        let cut = c.measure_truncated("ab\ncd", shape.width(width), LineFit::EllipsisMiddle);
        assert_eq!(shaped_text(&c, cut.buffer_key()), "ab…", "at {width}");
    }
}

/// Both truncating fits cut an over-wide label to one line within the committed width, differing
/// only in the marker (`Ellipsis` reserves `…`, `Clip` cuts flush). Pins "labels never overflow
/// their box", which Button relies on.
#[test]
fn a_truncating_fit_cuts_an_overflowing_label_to_one_fitting_line() {
    let mut c = CosmicMeasure::default();
    let long = "Screenshot 2026-05-28 at 01.21.25.png";
    let params = shape(16.0).width(120.0);
    let w = params.max_width.unwrap();

    let full = c.measure(long, params.unbounded());
    assert!(
        full.size.w > w,
        "precondition: natural line ({}) must overflow the cap ({w})",
        full.size.w,
    );

    let mut keys = Vec::new();
    // "Screenshot 20", "Screenshot 2…" and "Scree….25.png".
    let cut_at = |prefix_end, end| TextCut { prefix_end, end };
    let joined = CutEnd::Joined { suffix_start: 30 };
    for (fit, shown) in [
        (LineFit::Clip, cut_at(13, CutEnd::Flush)),
        (LineFit::Ellipsis, cut_at(12, CutEnd::Ellipsis)),
        (LineFit::EllipsisMiddle, cut_at(5, joined)),
    ] {
        let cut = c.measure_truncated(long, params, fit);
        assert!(
            cut.size.w <= w,
            "{fit:?} width {} must fit cap {w}",
            cut.size.w,
        );
        assert_eq!(
            cut.size.h,
            one_line_h(params),
            "{fit:?} must measure exactly one line",
        );
        assert_eq!(
            cut.intrinsic_min, None,
            "{fit:?} is a bounded resolve, which has no wrapping floor to \
             report — the floor belongs to the unbounded root",
        );
        assert_eq!(cut.buffer_key().cut(), Some(shown), "{fit:?}");
        assert_eq!(
            cut.buffer_key().text_hash,
            full.buffer_key().text_hash,
            "{fit:?}: bounded keys reuse the source text hash",
        );

        let zero = c.measure_truncated(long, params.width(0.0), fit);
        assert_eq!(
            zero.size.w, 0.0,
            "{fit:?} at zero width must collapse to zero",
        );
        keys.push(cut.buffer_key());
    }

    // Each fit and wrap show a different string at one width, so each keys a distinct cache slot.
    let wrapped = c.measure(long, params);
    assert_eq!(wrapped.buffer_key().wrap_width(), Some(120.0));
    keys.push(wrapped.buffer_key());
    for (pos, key) in keys.iter().enumerate() {
        for other in &keys[pos + 1..] {
            assert_ne!(key, other);
        }
    }
}

#[test]
fn fitting_prefix_cuts_on_logical_cluster_boundaries() {
    // Hand-built glyph runs, so the cut is checked against arithmetic, not installed fonts;
    // entries are (start, end, advance) in visual order.
    type Run = &'static [(usize, usize, f32)];
    const LTR: Run = &[(0, 1, 10.0), (1, 2, 10.0), (2, 3, 10.0)];
    const RTL: Run = &[(2, 3, 10.0), (1, 2, 10.0), (0, 1, 10.0)];
    const CLUSTER: Run = &[(0, 1, 10.0), (1, 9, 10.0), (1, 9, 10.0)];
    const MARK: Run = &[(0, 3, 10.0), (0, 3, 0.0), (3, 4, 10.0)];
    // "ab<cd>e" with a middle RTL segment: visual starts 0,1,3,2,4, inverted only across the pair;
    // other cases pass a first-pair check by luck.
    const BIDI: Run = &[
        (0, 1, 10.0),
        (1, 2, 10.0),
        (3, 4, 10.0),
        (2, 3, 10.0),
        (4, 5, 10.0),
    ];

    const ANY: usize = usize::MAX;
    for (run, avail, max_end, expected, why) in [
        (LTR, 0.0, ANY, 0, "no budget keeps nothing"),
        (LTR, 9.9, ANY, 0, "a glyph is all-or-nothing"),
        (LTR, 10.0, ANY, 1, "an exact fit is a fit"),
        (LTR, 25.0, ANY, 2, "the third glyph would overrun"),
        (LTR, 30.0, ANY, 3, "the whole run fits"),
        (LTR, 1000.0, ANY, 3, "surplus budget keeps the whole run"),
        (
            RTL,
            10.0,
            ANY,
            1,
            "RTL keeps the logical prefix, not the visual one",
        ),
        (RTL, 25.0, ANY, 2, "RTL cut tracks logical order"),
        (RTL, 30.0, ANY, 3, "the whole RTL run fits"),
        (
            CLUSTER,
            10.0,
            ANY,
            1,
            "one glyph of the cluster is unaffordable",
        ),
        (
            CLUSTER,
            25.0,
            ANY,
            1,
            "25 px pays for only one of the two cluster glyphs",
        ),
        (CLUSTER, 30.0, ANY, 9, "30 px pays for the whole cluster"),
        (
            MARK,
            10.0,
            ANY,
            3,
            "a zero-width mark rides along with its base",
        ),
        (MARK, 20.0, ANY, 4, "the following glyph is affordable too"),
        // `max_end` drives the back-off: feeding back the previous answer must retire at least one
        // more cluster, down to nothing.
        (LTR, 1000.0, 3, 2, "the bound retires the last glyph"),
        (LTR, 1000.0, 2, 1, "and the one before it"),
        (LTR, 1000.0, 1, 0, "and the last one standing"),
        (LTR, 1000.0, 0, 0, "an exhausted bound stays at nothing"),
        (RTL, 1000.0, 3, 2, "the bound reads logical order too"),
        (
            BIDI,
            25.0,
            ANY,
            2,
            "the embedded segment has not been paid for",
        ),
        (
            BIDI,
            30.0,
            ANY,
            3,
            "the logically-third glyph sits third in visual order's tail",
        ),
        (BIDI, 50.0, ANY, 5, "the whole bidi run fits"),
        (
            BIDI,
            1000.0,
            5,
            4,
            "the bound retires the logically-last glyph",
        ),
        (
            CLUSTER,
            1000.0,
            9,
            1,
            "backing off a cluster retires all of its glyphs",
        ),
    ] {
        let mut glyphs: Vec<ClusterGlyph> = run
            .iter()
            .map(|&(start, end, advance)| ClusterGlyph {
                start,
                end,
                advance,
            })
            .collect();
        let cut = cluster_glyph::fitting_prefix(&mut glyphs, avail, max_end);
        assert_eq!(cut, expected, "avail={avail} max_end={max_end}: {why}");
        // Every bounded cut falls strictly below its bound, so feeding the answer back always
        // progresses and the back-off terminates. Zero is the floor: production stops on an empty
        // cut.
        assert!(
            max_end == ANY || max_end == 0 || cut < max_end,
            "a bounded cut must fall strictly below its bound",
        );
    }
}

#[test]
fn fitting_suffix_keeps_the_logical_tail_on_cluster_boundaries() {
    // The prefix test's runs, sorted into logical order as `fitting_prefix` leaves them; entries
    // are (start, end, advance).
    type Run = &'static [(usize, usize, f32)];
    const LTR: Run = &[(0, 1, 10.0), (1, 2, 10.0), (2, 3, 10.0)];
    const CLUSTER: Run = &[(0, 1, 10.0), (1, 9, 10.0), (1, 9, 10.0)];
    const MARK: Run = &[(0, 3, 10.0), (0, 3, 0.0), (3, 4, 10.0)];

    for (run, avail, min_start, expected, why) in [
        (LTR, 0.0, 0, None, "no budget keeps nothing"),
        (LTR, 9.9, 0, None, "a glyph is all-or-nothing"),
        (LTR, 10.0, 0, Some(2), "an exact fit keeps the last glyph"),
        (LTR, 25.0, 0, Some(1), "the first glyph would overrun"),
        (LTR, 30.0, 0, Some(0), "the whole run fits"),
        (
            CLUSTER,
            10.0,
            0,
            None,
            "one glyph of the cluster is unaffordable",
        ),
        (
            CLUSTER,
            20.0,
            0,
            Some(1),
            "20 px pays for the whole cluster",
        ),
        (
            CLUSTER,
            25.0,
            0,
            Some(1),
            "the glyph before it would overrun",
        ),
        (MARK, 10.0, 0, Some(3), "the last glyph alone"),
        (
            MARK,
            20.0,
            0,
            Some(0),
            "a zero-width mark rides along with its base",
        ),
        // `min_start` drives the back-off: the previous answer plus one retires a cluster, down to nothing.
        (
            LTR,
            1000.0,
            1,
            Some(1),
            "the bound keeps the first glyph out",
        ),
        (LTR, 1000.0, 2, Some(2), "and the one after it"),
        (LTR, 1000.0, 3, None, "an exhausted bound keeps nothing"),
        (
            CLUSTER,
            1000.0,
            2,
            None,
            "backing off a cluster retires all of its glyphs",
        ),
    ] {
        let glyphs: Vec<ClusterGlyph> = run
            .iter()
            .map(|&(start, end, advance)| ClusterGlyph {
                start,
                end,
                advance,
            })
            .collect();
        let tail = cluster_glyph::fitting_suffix(&glyphs, avail, min_start);
        assert_eq!(tail, expected, "avail={avail} min_start={min_start}: {why}");
        assert!(
            tail.is_none_or(|tail| tail >= min_start),
            "a bounded suffix must start at or above its bound",
        );
    }
}

/// A middle cut keeps both ends of a file name, so the kept tail holds the extension, and puts
/// the ellipsis in the middle of the slot's budget.
#[test]
fn ellipsis_middle_keeps_the_start_and_the_extension() {
    let mut c = CosmicMeasure::default();
    let name = "DeepSNR_weights_v2_final.onnx";
    let params = shape(16.0).width(120.0);

    let middle = c.measure_truncated(name, params, LineFit::EllipsisMiddle);
    let trailing = c.measure_truncated(name, params, LineFit::Ellipsis);
    assert_eq!(
        [
            shaped_text(&c, middle.buffer_key()),
            shaped_text(&c, trailing.buffer_key())
        ],
        ["DeepS…al.onnx", "DeepSNR_wei…"],
    );
    assert_eq!(
        [middle.size.w, trailing.size.w],
        [119.0, 120.0],
        "each inside the 120 px slot",
    );
}

#[test]
fn ellipsis_never_measures_wider_than_its_budget() {
    // A cut can overrun its budget by paying for only some of a cluster's glyphs while committing
    // all its bytes (flag, ZWJ emoji), or by reshaping a prefix whose last letter changes form at
    // a word end (Arabic). Both use fonts this crate doesn't bundle, so only the bound holds on
    // every machine.
    //
    // One measurer across all combinations: the cache is keyed by everything affecting shaping,
    // and `truncation_from_cached_unbounded_is_order_independent` pins that prior contents can't
    // change a result. Sharing also spares 15 system-font scans.
    let base = shape(16.0);
    let mut c = CosmicMeasure::default();
    for text in [
        "flag \u{1f1fa}\u{1f1f8} emoji \u{1f600} run",
        "\u{1f469}\u{200d}\u{1f469}\u{200d}\u{1f467} family emoji",
        "\u{627}\u{644}\u{633}\u{644}\u{627}\u{645} \u{639}\u{644}\u{64a}\u{643}\u{645}",
        "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}",
    ] {
        for family in [FontFamily::SANS, FontFamily::MONO] {
            for fit in [LineFit::Clip, LineFit::Ellipsis, LineFit::EllipsisMiddle] {
                for width_px in 0..=160 {
                    let width = width_px as f32;
                    let m = c.measure_truncated(text, base.family(family).width(width), fit);
                    assert!(
                        m.size.w <= width,
                        "{family:?} {fit:?} {text:?}: measured {} against budget {width}",
                        m.size.w,
                    );
                }
            }
        }
    }
}

#[test]
fn ellipsis_keeps_the_logical_prefix_in_both_reading_directions() {
    // The cut walks glyphs in visual order; in an RTL run a cut driven by `x + w` stops at the
    // first glyph and drops the run. Hebrew, because no bundled face covers it (every glyph would
    // be the same tofu box); the test face is loaded, not scanned.
    let mut c = CosmicMeasure::new(FontScope::Bundled);
    c.load_font(HEBREW.into())
        .expect("the Hebrew test face loads");
    let unbounded = shape(16.0);
    let elide = |c: &mut CosmicMeasure, text: &str, width: f32| {
        c.measure_truncated(text, unbounded.width(width), LineFit::Ellipsis)
            .size
            .w
    };

    // Three shin (widest) then three vav (narrowest), neither positional, so a cut prefix
    // reshapes to its measured advances. Budgets are measured off the face.
    let rtl = "\u{5e9}\u{5e9}\u{5e9}\u{5d5}\u{5d5}\u{5d5}";
    let width_of = |c: &mut CosmicMeasure, text: &str| c.measure(text, unbounded).size.w;
    let marker_only = width_of(&mut c, "\u{2026}");
    let one_prefix = width_of(&mut c, "\u{5e9}\u{2026}");
    let two_prefix = width_of(&mut c, "\u{5e9}\u{5e9}\u{2026}");
    let two_suffix = width_of(&mut c, "\u{5d5}\u{5d5}\u{2026}");
    let whole = width_of(&mut c, rtl);

    assert!(
        two_prefix < whole,
        "two letters and the marker must be a cut, not the whole run: \
         {two_prefix} against {whole}",
    );
    assert!(
        (two_prefix - two_suffix).abs() >= 1.0,
        "prefix and suffix widths must differ for this to prove anything: \
         {two_prefix} vs {two_suffix}",
    );

    let one = elide(&mut c, rtl, one_prefix);
    assert_eq!(
        one, one_prefix,
        "an RTL run with room to spare must keep text, and a bare marker \
         measures {marker_only}",
    );

    let two = elide(&mut c, rtl, two_prefix);
    assert_eq!(
        two, two_prefix,
        "RTL elision must keep the leading letters, and {two_suffix} is what \
         the trailing ones measure",
    );

    let narrow = elide(&mut c, "abcd", 20.0);
    let wide = elide(&mut c, "abcd", 28.0);
    assert!(
        wide > narrow,
        "a wider box must keep more of an LTR run: {wide} vs {narrow}",
    );
}

/// A label that already fits its cap is shaped whole, with exactly the natural extent. The halign
/// row guards that a `Center` label in a 400 px cap does not measure ~half the box, as it would if
/// the buffer baked in the width and the encoder aligned again.
#[test]
fn a_fitting_label_measures_its_natural_width_whatever_the_cap_or_align() {
    let mut c = CosmicMeasure::default();
    for (label, text, cap, halign) in [
        ("short label", "ok", 200.0, HAlign::Auto),
        ("centered in a wide cap", "File", 400.0, HAlign::Center),
        ("right-aligned in a wide cap", "File", 400.0, HAlign::Right),
    ] {
        let params = shape(16.0).width(cap).halign(halign);
        let natural = c.measure(text, params.unbounded());
        for fit in [LineFit::Clip, LineFit::Ellipsis, LineFit::EllipsisMiddle] {
            let fitted = c.measure_truncated(text, params, fit);
            assert_eq!(
                fitted.size, natural.size,
                "{label} ({fit:?}) must measure its natural extent",
            );
        }
    }
}

#[test]
fn mono_ellipsis_caps_width_and_leaves_the_floor_to_the_root() {
    // Mono fallback: an elided long word caps at the available width; the wrap counterpart grows
    // height and keeps the longest-word floor, which only its unbounded root can report.
    let long = "abcdefghijklmnop"; // 16 ASCII bytes × 8 px = 128 px natural
    let params = shape(16.0).width(40.0);
    let w = params.max_width.unwrap();

    let elided = mono_extent(long, params, LineFit::Ellipsis);
    assert_eq!(elided.w, w, "elided mono caps at the width");
    assert_eq!(elided.h, 16.0, "elided mono is one line");
    assert_eq!(mono_extent("ab", params, LineFit::Ellipsis).w, 16.0);

    let wrapped = mono_extent(long, params, LineFit::Wrap);
    assert_eq!(wrapped.h, 64.0, "wrap grows height across lines");
    assert_eq!(
        mono_root(long, params).wrap_floor(),
        128.0,
        "one unbreakable word floors at its whole natural width",
    );
}

/// Truncation reads probe glyphs from the cached unbounded buffer: a fresh measurer and one
/// holding unrelated shapes must agree on both derived key and exact measurement.
#[test]
fn truncation_from_cached_unbounded_is_order_independent() {
    let long = "the quick brown fox jumps over the lazy dog";
    let target = shape(14.0).width(80.0).halign(HAlign::Left);

    let mut fresh = CosmicMeasure::default();
    let r_fresh = fresh.truncate(long, target, LineFit::Ellipsis);

    let mut reused = CosmicMeasure::default();
    reused.measure_truncated(
        "a considerably longer string that grows the probe buffer capacity",
        shape(20.0)
            .width(220.0)
            .family(FontFamily::MONO)
            .halign(HAlign::Left),
        LineFit::Ellipsis,
    );
    reused.measure_truncated(
        "short",
        shape(10.0).width(30.0).halign(HAlign::Left),
        LineFit::Clip,
    );
    let r_reused = reused.measure_truncated(long, target, LineFit::Ellipsis);

    assert_eq!(
        r_fresh.fitted.size, r_reused.size,
        "unrelated cached buffers changed the measured size",
    );
    assert_eq!(
        r_fresh.fitted.key, r_reused.key,
        "same inputs must map to the same cache key regardless of prior shaping",
    );

    assert!(
        r_fresh.fitted.size.w < r_fresh.unbounded.size.w,
        "expected truncation: ellipsized {} should be < unbounded {}",
        r_fresh.fitted.size.w,
        r_fresh.unbounded.size.w,
    );
    assert_eq!(
        r_fresh.fitted.size.w, 73.0,
        "the kept prefix and its ellipsis, inside the 80 px budget",
    );
}

/// A continuous font-size zoom over ellipsized text mints a new quantized size every frame; every
/// size must still land inside one budget.
///
/// The "…" advance is memoized per face, and one slot was not enough: interleaved faces (header
/// above detail, bold beside regular) missed on every truncation. Driven at a fresh width each
/// round so each call reaches the memo.
#[test]
fn the_ellipsis_memo_survives_interleaved_faces() {
    const TEXT: &str = "a label far too long for the column it sits in";
    let mut c = CosmicMeasure::default();
    let faces = [
        shape(14.0).leading(18.0),
        shape(20.0).leading(24.0).weight(FontWeight::BOLD),
    ];

    for face in faces {
        c.truncate(TEXT, face.width(120.0), LineFit::Ellipsis);
    }
    let warm = c.cache_counts();
    assert_eq!(
        warm.ellipsis_misses, 2,
        "premise: first touch of each face reshapes the marker once",
    );

    // Alternate with a fresh width each round (a drag over a two-style list): every round is a
    // truncation miss and must still find its face.
    for round in 0..8 {
        for face in faces {
            c.truncate(TEXT, face.width(119.0 - round as f32), LineFit::Ellipsis);
        }
    }
    let churn = c.cache_counts() - warm;
    assert_eq!(churn.shapes, 2, "premise: the drag comes to new cuts");
    assert_eq!(
        churn.ellipsis_misses, 0,
        "an interleaved second face must not evict the first",
    );

    let many: Vec<_> = (0..8)
        .map(|i| shape(10.0 + i as f32).leading(24.0))
        .collect();
    for face in &many {
        c.truncate(TEXT, face.width(100.0), LineFit::Ellipsis);
    }
    let before = c.cache_counts();
    for face in &many {
        c.truncate(TEXT, face.width(99.0), LineFit::Ellipsis);
    }
    assert!(
        (c.cache_counts() - before).ellipsis_misses > 0,
        "eight faces cannot all fit four slots — the memo must be bounded",
    );
}

#[test]
fn ellipsis_stays_within_budget_under_size_churn() {
    let mut c = CosmicMeasure::default();
    let long = "the quick brown fox jumps over the lazy dog";
    let width = 60.0;
    for i in 0..261 {
        let fs = 8.0 + i as f32 * 0.1;
        let r = c.measure_truncated(
            long,
            shape(fs).width(width).halign(HAlign::Left),
            LineFit::Ellipsis,
        );
        assert!(
            r.size.w <= width,
            "size {fs} measured {} against budget {width}",
            r.size.w,
        );
    }
}

/// A truncating fit paints exactly one visual line even with a hard newline: the cut comes from
/// the first layout run of the unbounded probe.
#[test]
fn a_truncating_fit_paints_one_line_even_across_a_newline() {
    let mut c = CosmicMeasure::default();
    let text = "first paragraph here\nsecond paragraph";
    let params = shape(16.0).width(90.0);

    // Inside the 90 px budget; the ellipsis costs the clip its last glyphs, and the middle cut
    // its suffix from the first line alone.
    for (fit, width) in [
        (LineFit::Clip, 84.0),
        (LineFit::Ellipsis, 82.0),
        (LineFit::EllipsisMiddle, 78.0),
    ] {
        let r = c.measure_truncated(text, params, fit);
        assert_eq!(
            r.size.h,
            one_line_h(params),
            "{fit:?} must measure one line, got h={}",
            r.size.h,
        );
        assert_eq!(r.size.w, width, "{fit:?}");
        let kept = shaped_text(&c, r.buffer_key());
        assert!(
            !kept.contains("second"),
            "{fit:?} kept the second paragraph: {kept:?}"
        );
        let newline = text.find('\n').unwrap();
        for g in glyph_poss(&c, r.buffer_key()) {
            assert!(
                g.start < newline,
                "{fit:?} kept a glyph from the second paragraph (byte {})",
                g.start,
            );
            assert_eq!(g.line_top, 0.0, "{fit:?} kept a glyph off line 0");
        }
    }

    let wrapped = c.measure(text, params);
    assert_eq!(
        wrapped.size.h,
        one_line_h(params) * 5.0,
        "premise: wrapped keeps every line, one word each at 90 px: \
         first / paragraph / here, then second / paragraph",
    );
}

/// A label at a run of widths, up and back down, each fit after the others, is keyed, measures,
/// shows and is placed as by a measurer that shaped nothing before: a cut's key names what it
/// shows, not the widths that came to it.
#[test]
fn a_cut_is_keyed_by_what_it_shows() {
    let mut kept = CosmicMeasure::default();
    let mut fresh = CosmicMeasure::default();
    for text in [
        "Middling office label",
        "a  b\nsecond line",
        "a\u{301} \u{5d0}\u{5d1}\u{2067}end\u{2069}",
        "a\u{2026}b\u{2026}c\u{2026}",
        // An `A` cut off from its `V` loses the kerning and takes more room than it did.
        "AVAVAVAV",
    ] {
        let fits = [LineFit::Clip, LineFit::Ellipsis, LineFit::EllipsisMiddle];
        for (width, fit) in (1_u16..=64)
            .chain((1..64).rev())
            .flat_map(|width| fits.map(|fit| (width, fit)))
        {
            let params = shape(16.0).width(f32::from(width));
            let want = fresh.measure_truncated(text, params, fit);
            let got = kept.measure_truncated(text, params, fit);
            let key = got.buffer_key();
            let case = format!("{text:?} {fit:?} at {width}");
            assert_eq!(key, want.buffer_key(), "{case}");
            assert_eq!(got.size, want.size, "{case}");
            assert_eq!(kept.cached_extent(key), fresh.cached_extent(key), "{case}");
            assert_eq!(shaped_text(&kept, key), shaped_text(&fresh, key), "{case}");
            assert_eq!(glyph_poss(&kept, key), glyph_poss(&fresh, key), "{case}");
            fresh.drop_all_buffers();
        }
    }
    let collisions = kept.cache_counts().collisions;
    assert_eq!(collisions, 0, "a cut is found again under its key");
}

/// `MMMM` at 20 and at 21 px has room for the 14 px marker and for no 13 px letter beside it,
/// under either ellipsis, and at 40 px for one letter: three cuts asked for, two shaped. Each is
/// painted again from its key and text alone.
#[test]
fn widths_and_fits_that_cut_alike_are_one_shape() {
    let mut c = CosmicMeasure::default();
    let mut at = |width, fit| {
        c.measure_truncated("MMMM", shape(16.0).width(width), fit)
            .buffer_key()
    };
    let marker = at(20.0, LineFit::Ellipsis);
    assert_eq!(at(21.0, LineFit::Ellipsis), marker);
    assert_eq!(at(20.0, LineFit::EllipsisMiddle), marker);
    let letter = at(40.0, LineFit::Ellipsis);
    assert_eq!(c.cache_counts().shapes, 3, "the text and two cuts of it");

    c.drop_all_buffers();
    for (key, shown) in [(marker, "\u{2026}"), (letter, "M\u{2026}")] {
        c.ensure_buffer(TextShapeRequest::for_key("MMMM", key).unwrap());
        assert_eq!(shaped_text(&c, key), shown);
    }
    assert_eq!(c.cache_len(), 2);
}
