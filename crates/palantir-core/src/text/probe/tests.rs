use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::Align;
use crate::text::font_family::FontFamily;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::text::glyph_font::GlyphFont;
use crate::text::run::TextRun;
use crate::text::shaper::{ShaperParts, TextShaper};
use crate::text::text_pos::TextPos;
use crate::text::wrap::TextWrap;
use glam::Vec2;

/// The probe surface against the mono shaper's exact metric (8 px per glyph at 16 px), through
/// `ShaperParts::layout`, which `Ui::probe_text` calls.
#[test]
fn probing_a_run_maps_bytes_and_positions_both_ways() {
    fn run(text: &str, max_width: Option<f32>) -> TextRun<'_> {
        TextRun {
            text,
            font: GlyphFont {
                font_size: 16.0,
                line_height: 20.0,
                family: FontFamily::SANS,
                weight: FontWeight::REGULAR,
                slant: FontSlant::Normal,
            },
            wrap: TextWrap::SingleLine,
            align: Align::LEFT,
            max_width,
        }
    }

    const EM: f32 = 8.0; // 16 px font, mono half-width advance.
    let shaper = TextShaper::test_mono();

    {
        let probe = ShaperParts::of(&shaper).layout(&run("hello", None));
        assert_eq!(probe.size().w, 5.0 * EM, "run width is 5 mono glyphs");

        for byte in 0..=5 {
            assert_eq!(
                probe.caret(TextPos::downstream(byte)).x,
                byte as f32 * EM,
                "caret at byte {byte}",
            );
        }

        assert_eq!(
            probe.hit(Vec2::new(3.0, 0.0)).byte,
            0,
            "left half of glyph 0"
        );
        assert_eq!(
            probe.hit(Vec2::new(5.0, 0.0)).byte,
            1,
            "right half of glyph 0"
        );
        assert_eq!(
            probe.hit(Vec2::new(3.0 * EM, 0.0)).byte,
            3,
            "exactly on a boundary"
        );
        assert_eq!(
            probe.hit(Vec2::new(999.0, 0.0)).byte,
            5,
            "past the end clamps"
        );

        let mut rects = Vec::new();
        probe.selection_rects(1..4, &mut rects);
        assert_eq!(rects.len(), 1, "one visual line, one rect");
        assert_eq!(rects[0].min.x, EM);
        assert_eq!(rects[0].size.w, 3.0 * EM);

        probe.selection_rects(2..2, &mut rects);
        assert!(
            rects.is_empty(),
            "an empty selection has no rects, and rewrites the buffer"
        );
    }

    // A `SingleLine` run keeps its unbounded shape when given a width (`TextWrap::line_fit`).
    let bounded = ShaperParts::of(&shaper)
        .layout(&run("hello", Some(16.0)))
        .size()
        .w;
    assert_eq!(bounded, 5.0 * EM, "a width is inert on SingleLine");
}

/// Wrapping runs bind their width, so the same text reflows to a greater height.
#[test]
fn a_wrapping_run_binds_its_width_and_a_single_line_run_does_not() {
    let shaper = TextShaper::test_mono();
    let run = |wrap, max_width| TextRun {
        text: "hello world",
        font: GlyphFont {
            font_size: 16.0,
            line_height: 20.0,
            family: FontFamily::SANS,
            weight: FontWeight::REGULAR,
            slant: FontSlant::Normal,
        },
        wrap,
        align: Align::LEFT,
        max_width,
    };

    let single = ShaperParts::of(&shaper)
        .layout(&run(TextWrap::SingleLine, Some(40.0)))
        .size();
    assert_eq!(single.w, 88.0);

    let wrapped = ShaperParts::of(&shaper)
        .layout(&run(TextWrap::Wrap, Some(40.0)))
        .size();
    assert!(
        wrapped.w <= 40.0,
        "a wrapping run fits its bound, got {}",
        wrapped.w,
    );
    assert!(
        wrapped.h > single.h,
        "and reflows onto more lines ({} vs {})",
        wrapped.h,
        single.h,
    );

    // A non-finite `max_width` (a public field filled from caller arithmetic) binds nothing.
    let unbounded = ShaperParts::of(&shaper)
        .layout(&run(TextWrap::Wrap, None))
        .size();
    for width in [f32::INFINITY, f32::NAN] {
        let got = ShaperParts::of(&shaper)
            .layout(&run(TextWrap::Wrap, Some(width)))
            .size();
        assert_eq!(
            got, unbounded,
            "a {width} width must leave the run unbounded"
        );
    }
}

/// A face the shaper cannot be asked for (caller-built `GlyphFont`) measures nothing, like empty
/// text.
#[test]
fn an_unusable_face_probes_to_nothing() {
    let shaper = TextShaper::test_mono();
    let run = |font_size, line_height| TextRun {
        text: "hello",
        font: GlyphFont {
            font_size,
            line_height,
            family: FontFamily::SANS,
            weight: FontWeight::REGULAR,
            slant: FontSlant::Normal,
        },
        wrap: TextWrap::SingleLine,
        align: Align::LEFT,
        max_width: None,
    };

    assert_eq!(
        ShaperParts::of(&shaper).layout(&run(16.0, 20.0)).size().w,
        5.0 * 8.0
    );
    for (size, line_height, label) in [
        (0.0, 20.0, "zero size"),
        (f32::NAN, 20.0, "NaN size"),
        (f32::INFINITY, 20.0, "infinite size"),
        (16.0, 0.0, "zero leading"),
        (16.0, f32::NAN, "NaN leading"),
    ] {
        let probe = ShaperParts::of(&shaper).layout(&run(size, line_height));
        assert_eq!(probe.size(), Size::ZERO, "{label} must measure nothing");
        assert_eq!(
            probe.caret(TextPos::downstream(3)).x,
            0.0,
            "{label} must put every caret at the origin",
        );
    }
}

/// `new` describes the run the five fields do with one line, left-aligned and unbounded, and each
/// `with_*` sets its field alone. At 16 px a mono glyph is 8 px, so five are 40 px on one line.
#[test]
fn a_run_builds_from_its_text_and_font() {
    let font = GlyphFont::new(16.0).with_line_height(20.0);
    let shaper = TextShaper::test_mono();
    let new = TextRun::new("abc d", font);
    let fields = TextRun {
        text: "abc d",
        font,
        wrap: TextWrap::SingleLine,
        align: Align::LEFT,
        max_width: None,
    };
    assert_eq!(
        ShaperParts::of(&shaper).layout(&new).size(),
        Size::new(40.0, 20.0)
    );
    assert_eq!(
        ShaperParts::of(&shaper).layout(&fields).size(),
        Size::new(40.0, 20.0)
    );

    let own = |run: TextRun<'_>| (run.wrap, run.align, run.max_width);
    let (wrap, align) = (TextWrap::SingleLine, Align::LEFT);
    assert_eq!(own(new), (wrap, align, None));
    for (run, want) in [
        (new.with_wrap(TextWrap::Wrap), (TextWrap::Wrap, align, None)),
        (new.with_align(Align::CENTER), (wrap, Align::CENTER, None)),
        (new.with_max_width(24.0), (wrap, align, Some(24.0))),
    ] {
        assert_eq!(own(run), want);
    }
}
