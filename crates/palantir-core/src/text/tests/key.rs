use super::*;
use crate::common::content_hash::ContentHash;
use crate::common::hash;
use crate::internals::panic_probe;
use crate::primitives::text::recorded_text::RecordedText;
use crate::text::shaper::ShaperParts;

#[test]
fn cache_key_discriminates_every_shaping_axis() {
    type Field = fn(TextShapeKey) -> u32;
    // Shaped buffers are cached by key, so any input that changes glyph positions must change the key.
    let mut c = CosmicMeasure::default();
    let base = c.measure("hi", shape(16.0)).buffer_key();

    let cases: [(&str, _, Field, _); 5] = [
        (
            "font size",
            shape(20.0),
            |k: TextShapeKey| k.font_size().to_bits(),
            base.font_size().to_bits(),
        ),
        (
            "line height",
            shape(16.0).leading(24.0),
            |k: TextShapeKey| k.line_height().to_bits(),
            base.line_height().to_bits(),
        ),
        (
            "family",
            shape(16.0).family(FontFamily::MONO),
            |k: TextShapeKey| u32::from(k.family().get()),
            u32::from(base.family().get()),
        ),
        (
            "weight",
            shape(16.0).weight(FontWeight::BOLD),
            |k: TextShapeKey| u32::from(k.weight().get()),
            u32::from(base.weight().get()),
        ),
        (
            "slant",
            shape(16.0).slant(FontSlant::Italic),
            |k: TextShapeKey| k.slant() as u32,
            base.slant() as u32,
        ),
    ];
    for (label, variant, field, base_field) in cases {
        let key = c.measure("hi", variant).buffer_key();
        assert_ne!(base, key, "{label} must enter the cache key");
        assert_ne!(
            field(key),
            base_field,
            "{label} is the discriminating field"
        );
    }

    assert_eq!(base.family(), FamilyKey::from_raw(0));
    assert_eq!(base.weight(), FontWeight::REGULAR);
    assert_eq!(base.slant(), FontSlant::Normal);
    assert_eq!(
        base.text_hash,
        hash::str("hi"),
        "direct shaping and authoring use the same canonical text hash",
    );
    assert_eq!(
        c.measure("hi", shape(16.0)).buffer_key(),
        base,
        "the same request must be deterministic",
    );
}

/// A run with no key costs no more than one with a key, in the tag of its layout. Every hash a text
/// can have is a key's, zero included.
#[test]
fn an_absent_key_is_free_and_a_key_holds_any_text_hash() {
    assert_eq!(size_of::<TextShapeKey>(), 32);
    assert_eq!(
        size_of::<Option<TextShapeKey>>(),
        32,
        "the layout's tag holds the absent key",
    );
    for face in [shape(16.0).font, shape(64.0).leading(90.0).font] {
        for raw in [0, 1, u64::MAX].map(ContentHash::from_u64) {
            let key = TextShapeKey::unbounded(raw, keyed(face));
            assert_eq!(key.text_hash, raw, "a key carries the true hash");
        }
    }
}

/// Each layout of a key leaves its face as written and every other layout unequal: a wrap by its
/// width and align, a cut by what it shows. A cut has no align and no width.
#[test]
fn a_key_names_its_face_and_one_layout() {
    let wrap = |width, halign| WrapBound::new(width, halign, LineFit::Wrap);
    let cut = |prefix_end, end| TextCut { prefix_end, end };
    for slant in [FontSlant::Normal, FontSlant::Italic] {
        for weight in [FontWeight::new(1), FontWeight::new(1000)] {
            let font = keyed(shape(16.0).weight(weight).slant(slant).font);
            let root = TextShapeKey::unbounded(ContentHash::default(), font);
            let keys = [
                (root, None, LineAlign::Auto),
                (
                    root.wrapped(wrap(100.0, HAlign::Auto)),
                    Some(100.0),
                    LineAlign::Auto,
                ),
                (
                    root.wrapped(wrap(100.0, HAlign::Left)),
                    Some(100.0),
                    LineAlign::Left,
                ),
                (
                    root.wrapped(wrap(100.0, HAlign::Center)),
                    Some(100.0),
                    LineAlign::Center,
                ),
                (
                    root.wrapped(wrap(101.0, HAlign::Right)),
                    Some(101.0),
                    LineAlign::Right,
                ),
                (root.cut_to(cut(3, CutEnd::Flush)), None, LineAlign::Auto),
                (root.cut_to(cut(3, CutEnd::Ellipsis)), None, LineAlign::Auto),
                (root.cut_to(cut(4, CutEnd::Ellipsis)), None, LineAlign::Auto),
                (
                    root.cut_to(cut(3, CutEnd::Joined { suffix_start: 5 })),
                    None,
                    LineAlign::Auto,
                ),
                (
                    root.cut_to(cut(3, CutEnd::Joined { suffix_start: 6 })),
                    None,
                    LineAlign::Auto,
                ),
            ];
            for (at, &(key, width, align)) in keys.iter().enumerate() {
                assert_eq!(key.weight(), weight);
                assert_eq!(key.slant(), slant);
                assert_eq!(key.wrap_width(), width);
                assert_eq!(key.line_align(), align);
                assert_eq!(key.is_unbounded(), at == 0);
                assert_eq!(key.cut().is_some(), at >= 5);
                for (other, _, _) in &keys[at + 1..] {
                    assert_ne!(key, *other);
                }
            }
        }
    }
}

/// A face the shaper cannot be asked for measures to nothing and never reaches a dispatch (no
/// buffer key, zero extent). An answer rather than a panic, since `GlyphFont` is public.
#[test]
fn invalid_metrics_measure_to_nothing_without_a_shaping_dispatch() {
    use crate::primitives::geometry::size::Size;
    use crate::primitives::math::domain::EPS;

    let cases = [
        ("zero font", 0.0, 16.0),
        ("negative font", -1.0, 16.0),
        ("sub-epsilon font", EPS * 0.5, 16.0),
        ("epsilon font", EPS, 16.0),
        ("NaN font", f32::NAN, 16.0),
        ("infinite font", f32::INFINITY, 16.0),
        ("zero line height", 16.0, 0.0),
        ("negative line height", 16.0, -1.0),
        ("sub-epsilon line height", 16.0, EPS * 0.5),
        ("epsilon line height", 16.0, EPS),
        ("NaN line height", 16.0, f32::NAN),
        ("infinite line height", 16.0, f32::INFINITY),
    ];
    let mono = TextShaper::test_mono();
    let cosmic = TextShaper::new();
    for (label, font_size, line_height) in cases {
        let params = shape(font_size).leading(line_height);
        for shaper in [&mono, &cosmic] {
            let calls = shaper.measure_calls();
            let shaped = shaper.measure("hi", params);
            assert_eq!(
                shaped.extent.size,
                Size::ZERO,
                "{label}: must measure nothing"
            );
            assert!(
                shaped.key.is_none(),
                "{label}: an unshaped run carries no buffer key",
            );
            assert_eq!(
                shaper.measure_calls(),
                calls,
                "{label}: invalid metrics reached a shaping dispatch",
            );
        }
    }
}

#[test]
fn identity_cache_rejects_invalid_metrics_before_dispatch() {
    use crate::primitives::math::domain::EPS;
    let mut text = TextSystem::cosmic();
    let widget_id = WidgetId::from_hash("invalid metrics");
    let calls = text.shaper().measure_calls();

    panic_probe::assert_panics_with("a shaping fixture needs text and a usable face", || {
        text.shape_run(
            slot(widget_id),
            "hi",
            shape(EPS * 0.5)
                .leading(16.0)
                .width(40.0)
                .halign(HAlign::Center),
            TextWrap::Ellipsis,
        )
    });
    assert!(
        !text.has_entry(widget_id, 0),
        "invalid metrics entered the reuse cache",
    );
    assert_eq!(
        text.shaper().measure_calls(),
        calls,
        "invalid metrics reached a shaping dispatch",
    );
}

#[test]
fn bounded_width_canonicalizes_and_leaves_non_finite_values_unbound() {
    let base = shape(16.0).leading(19.2);
    let shaper = TextShaper::new();
    let natural = shaper.measure("hi", base);
    let unbounded = natural.buffer_key();
    assert!(
        unbounded.wrap_width().is_none(),
        "None is the unbounded form",
    );
    let zero = shaper.measure("hi", base.width(0.0)).buffer_key();
    assert_eq!(
        zero.wrap_width(),
        Some(0.0),
        "zero is a valid bounded width"
    );
    // Negative widths (over-constrained layouts) clamp to the zero-width key.
    let negative = shaper.measure("hi", base.width(-1.0)).buffer_key();
    assert_eq!(negative, zero);
    // A width that names no width binds nothing: the run keeps its unbounded shape, since
    // `TextRun::max_width` is a public field.
    for (label, width) in [
        ("NaN", f32::NAN),
        ("positive infinity", f32::INFINITY),
        ("negative infinity", f32::NEG_INFINITY),
    ] {
        let bound = shaper.measure("hi", base.width(width));
        assert_eq!(
            bound.buffer_key(),
            unbounded,
            "{label}: must stay unbounded"
        );
        assert_eq!(bound.extent.size, natural.extent.size, "{label}");
    }
}

#[test]
fn above_epsilon_metrics_survive_cache_key_canonicalization() {
    use crate::primitives::math::domain::EPS;

    let mut cosmic = CosmicMeasure::default();
    let key = cosmic.measure("x", shape(EPS * 2.0)).buffer_key();
    // Both floor onto the key's 1/64-px grid, not zero.
    assert_eq!(key.font_size(), 1.0 / 64.0);
    assert_eq!(key.line_height(), 1.0 / 64.0);
    assert!(cosmic.resident_run(key).is_some());
}

#[test]
fn cache_key_collapses_halign_when_unbounded() {
    // Halign moves glyphs only with a wrap target, so the key folds it to Auto without one; with a
    // target it must discriminate.
    let mut c = CosmicMeasure::default();
    let key = |c: &mut CosmicMeasure, halign, max_width: Option<f32>| {
        let base = shape(16.0).halign(halign);
        c.measure(
            "hi",
            match max_width {
                Some(w) => base.width(w),
                None => base,
            },
        )
        .buffer_key()
    };
    let unbounded_auto = key(&mut c, HAlign::Auto, None);
    let bounded_auto = key(&mut c, HAlign::Auto, Some(200.0));
    for (halign, line_align) in [
        (HAlign::Left, LineAlign::Left),
        (HAlign::Center, LineAlign::Center),
        (HAlign::Right, LineAlign::Right),
    ] {
        let unbounded = key(&mut c, halign, None);
        assert_eq!(
            unbounded, unbounded_auto,
            "unbounded: {halign:?} must collapse to Auto in the key",
        );
        assert_eq!(unbounded.line_align(), LineAlign::Auto);
        let bounded = key(&mut c, halign, Some(200.0));
        assert_ne!(
            bounded, bounded_auto,
            "wrap-bounded: {halign:?} must enter the key",
        );
        assert_eq!(bounded.line_align(), line_align);
    }
}

#[test]
fn bounded_identity_cache_keys_width_and_halign() {
    let mut text = TextSystem::cosmic();
    let widget_id = WidgetId::from_hash("w");
    let params = shape(16.0);
    text.shape_run(slot(widget_id), "hi", params, TextWrap::SingleLine);
    let baseline = text.shaper().measure_calls();

    let wrap_at = |text: &mut TextSystem, width, halign| {
        text.shape_run(
            slot(widget_id),
            "hi",
            params.width(width).halign(halign),
            TextWrap::Wrap,
        );
        text.shaper().measure_calls()
    };

    let after_left = wrap_at(&mut text, 200.0, HAlign::Left);
    assert_eq!(after_left, baseline + 1, "first wrap shape must dispatch");
    assert_eq!(
        wrap_at(&mut text, 200.0, HAlign::Left),
        after_left,
        "identical wrap call must hit cache",
    );
    assert_eq!(
        wrap_at(&mut text, 200.0, HAlign::Right),
        after_left + 1,
        "halign change at same target must bust wrap reuse",
    );
    assert_eq!(
        wrap_at(&mut text, 201.0, HAlign::Right),
        after_left + 2,
        "width change must bust wrap reuse",
    );
}

/// Inputs that quantize to one key shape from its canonical values.
#[test]
fn quantized_key_shaping_is_insertion_order_independent() {
    let text = "canonical text wraps onto more than one aligned line";
    let first = shape(16.001)
        .leading(19.201)
        .width(101.001)
        .halign(HAlign::Right);
    let second = first.font_size(16.006).leading(19.206).width(101.006);

    let mut first_then_second = CosmicMeasure::default();
    let a = first_then_second.measure(text, first);
    let a_hit = first_then_second.measure(text, second);
    let mut second_then_first = CosmicMeasure::default();
    let b = second_then_first.measure(text, second);
    let b_hit = second_then_first.measure(text, first);

    assert_eq!(a.key, a_hit.key);
    assert_eq!(a.key, b.key);
    assert_eq!(a.key, b_hit.key);
    assert_eq!(a.size, a_hit.size);
    assert_eq!(a.size, b.size);
    assert_eq!(a.size, b_hit.size);
    assert_eq!(a.intrinsic_min, b.intrinsic_min);
    assert_eq!(
        glyph_poss(&first_then_second, a.buffer_key()),
        glyph_poss(&second_then_first, b.buffer_key()),
    );
}

fn key_for(recorded: &RecordedText) -> TextShapeKey {
    TextShapeKey::unbounded(
        recorded.hash,
        keyed(GlyphFont {
            font_size: 16.0,
            line_height: 19.2,
            family: FontFamily::SANS,
            weight: FontWeight::REGULAR,
            slant: FontSlant::Normal,
        }),
    )
}

/// `ShapedTextRef` pairs a shaped-buffer key with its source bytes; `resolve_request` restores
/// the exact request the backend replays.
#[test]
fn shaped_text_ref_resolves_the_recorded_pair() {
    let mut store = RecordStore::default();
    let interned = store.text.intern("hi");
    let recorded = store.text.record(interned);
    assert_eq!(recorded.hash, hash::str("hi"));
    let key = key_for(&recorded);
    let text_ref = ShapedTextRef::new(key, &recorded);

    let interned = store.text.interned();
    let request = text_ref.resolve_request(&interned);
    assert_eq!(request.text, "hi");
    assert_eq!(request.key, key);
}

/// A kept hash that no longer matches its bytes would replay another run's shaped buffer.
/// Debug-only: the check re-hashes the run.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "text paired with a key minted from different bytes")]
fn a_stale_kept_hash_is_rejected() {
    let key = shape(16.0).unbounded_request("hello").key;
    let _ = TextShapeRequest::for_key("other", key);
}

/// Pairing a key with another run's bytes would replay the wrong buffer. Debug-only: the encoder
/// mints one per text run per frame.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "shaped-text key paired with a different run's source bytes")]
fn a_mismatched_key_and_source_are_rejected() {
    let mut store = RecordStore::default();
    let interned = store.text.intern("hi");
    let key = key_for(&store.text.record(interned));
    let other_interned = store.text.intern("bye");
    let other = store.text.record(other_interned);
    let _ = ShapedTextRef::new(key, &other);
}

/// A reuse row compares the text it holds as well as its key, on its first ask in a layout run,
/// so a row asked for another text under its key in a later run shapes that text: forged here by
/// pairing the first text's key with a longer one, whose root then measures as the longer text
/// alone does.
#[test]
fn a_reuse_row_is_verified_against_the_bytes() {
    let mut text = TextSystem::cosmic();
    let s = slot(WidgetId::from_hash("forged"));
    let face = shape(14.0).leading(18.0);
    let keys = ShaperParts::of(text.shaper()).family_keys();
    let first = face.unbounded_request_in(&keys, "short");
    text.begin_run();
    let short = text.natural(&run(s, first, TextWrap::Wrap));
    let other = "a much longer text";
    let forged = TextShapeRequest {
        text: other,
        key: first.key,
    };
    text.begin_run();
    let long = text.natural(&run(s, forged, TextWrap::Wrap));
    let fresh = CosmicMeasure::default().measure(other, face);
    assert_ne!(short.extent.size, long.extent.size, "fixture: two widths");
    assert_eq!(
        long.extent.size, fresh.size,
        "the row shaped the other text"
    );
}

/// Within one layout run a slot answers one text, so its second ask compares the key alone: a
/// forged text under the same key in the same run is a broken contract, caught in a debug build.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a layout run asks a slot for one text")]
fn a_reuse_row_answers_one_text_a_run() {
    let mut text = TextSystem::cosmic();
    let s = slot(WidgetId::from_hash("forged"));
    let face = shape(14.0).leading(18.0);
    let keys = ShaperParts::of(text.shaper()).family_keys();
    let first = face.unbounded_request_in(&keys, "short");
    text.begin_run();
    let _ = text.natural(&run(s, first, TextWrap::Wrap));
    let forged = TextShapeRequest {
        text: "a much longer text",
        key: first.key,
    };
    let _ = text.natural(&run(s, forged, TextWrap::Wrap));
}

/// A key carries a hash of its text, so two texts can share one. A hit compares the bytes, and a
/// lookup that finds another text's buffer evicts it and shapes its own. Forged here by pairing one
/// key with two texts: where each line ends is compared, and not which break ends it. A truncated
/// entry compares the source it was cut from, not the `prefix + "…"` its buffer holds.
#[test]
fn a_hit_is_verified_against_the_bytes() {
    let face = shape(14.0).leading(18.0);
    for (text, other) in [
        ("hello", "world"),
        ("a\r\nb\n", "a\r\nb"),
        ("one\n\rtwo", "one\ntwo"),
        ("a\nb", "ab"),
        ("a\nb", "a\nbc"),
        ("ab", "a\nb"),
    ] {
        let mut c = CosmicMeasure::default();
        let key = c.measure(text, face).buffer_key();
        let before = c.cache_counts();
        c.root(TextShapeRequest { text, key }, WrapFloor::Skip);
        let genuine = c.cache_counts() - before;
        assert_eq!(
            (genuine.hits, genuine.shapes, genuine.collisions),
            (1, 0, 0),
            "{text:?} hits its own buffer",
        );

        let forged = TextShapeRequest { text: other, key };
        let root = c.root(forged, WrapFloor::Skip);
        let collided = c.cache_counts() - before;
        assert_eq!(
            (collided.shapes, collided.collisions),
            (1, 1),
            "{other:?} under {text:?}'s key reshapes",
        );
        let fresh = CosmicMeasure::default().measure(other, face);
        assert_eq!(root.extent.size, fresh.size, "{other:?}");
        assert!(c.shaped_run(forged).is_some());
        assert!(c.shaped_run(TextShapeRequest { text, key }).is_none());
    }

    // The same lines, whichever break ends them, are one shape.
    for (text, other) in [("a\nb", "a\r\nb"), ("x\r", "x\u{2029}")] {
        let mut c = CosmicMeasure::default();
        let key = c.measure(text, face).buffer_key();
        let before = c.cache_counts();
        c.root(TextShapeRequest { text: other, key }, WrapFloor::Skip);
        let counts = c.cache_counts() - before;
        assert_eq!(
            (counts.hits, counts.shapes, counts.collisions),
            (1, 0, 0),
            "{other:?} under {text:?}'s key"
        );
    }

    let long = "a label far too long for its slot";
    let narrow = face.width(60.0);
    let mut c = CosmicMeasure::default();
    let key = c
        .truncate(long, narrow, LineFit::Ellipsis)
        .fitted
        .buffer_key();
    let before = c.cache_counts();
    c.ensure_buffer(TextShapeRequest { text: long, key });
    let genuine = c.cache_counts() - before;
    assert_eq!(
        (genuine.hits, genuine.collisions),
        (1, 0),
        "the cut compares what it shows of its text"
    );
    let other = "another label too long for its slot";
    c.ensure_buffer(TextShapeRequest { text: other, key });
    assert_eq!((c.cache_counts() - before).collisions, 1);
    let cut = key.cut().unwrap();
    assert!(cut.shows(&shaped_text(&c, key), other));
    assert!(!cut.shows(&shaped_text(&c, key), long));
}
