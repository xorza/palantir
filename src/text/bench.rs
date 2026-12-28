use crate::bench::backends::Backend;
use crate::bench::case_group::CaseGroup;
use crate::bench::kind::{Kind, Scale};
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdSet};
use crate::primitives::layout::align::{Align, HAlign, VAlign};
use crate::text::PROBATION_KEEP_FRAMES;
use crate::text::family_keys::FamilyKeys;
use crate::text::font_family::FontFamily;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::text::glyph_font::GlyphFont;
use crate::text::key::WrapBound;
use crate::text::request::TextShapeRequest;
use crate::text::run::TextRun;
use crate::text::shaped_text::ShapedText;
use crate::text::shaper::TextShaper;
use crate::text::shaping_font::ShapingFont;
use crate::text::system::{RunBinding, TextRunSlot, TextSystem};
use crate::text::wrap::{LineFit, TextWrap, WrapFloor};
use criterion::{Criterion, Throughput};
use std::hint::black_box;

const TEXT: &str = "A long property label used to exercise character-precise truncation across many previously unseen widths.";

/// Distinct committed widths a drag frame cycles through; well past
/// [`crate::text::RENDERED_RUN_KEEP_FRAMES`], so a recycled width is a real miss.
const DRAG_WIDTHS: u32 = 256;

/// Drag frames run before the measured section, so residency does not depend on criterion's
/// iteration count. Past [`crate::text::RENDERED_RUN_KEEP_FRAMES`], under [`DRAG_WIDTHS`].
const DRAG_PRIME_FRAMES: u32 = 192;

/// Shaped buffers a superseding drag may hold: the live width, the unbounded root and the
/// probation window, with room to spare. The failure guarded against retains
/// [`crate::text::RENDERED_RUN_KEEP_FRAMES`] of them.
const DRAG_RESIDENCY_LIMIT: usize = PROBATION_KEEP_FRAMES as usize * 2 + 4;

/// Distinct labels per frame in the reuse-layer A/B benches: a mid-size UI's text runs.
const REUSE_LAYER_LABELS: usize = 64;

/// Leading as a multiple of the font size, shared by [`UI_FACE`] and [`TruncatedRun::new`].
const LEADING_RATIO: f32 = 1.2;

/// Body text size; every arm but `two_faces`' heading shapes at it.
const BODY_PX: f32 = 14.0;

const WRAP_W: f32 = 150.0;

const SINGLE_LINE: RunBinding = RunBinding {
    wrap: TextWrap::SingleLine,
    halign: HAlign::Left,
    available_width: None,
};

const WRAPPED: RunBinding = RunBinding {
    wrap: TextWrap::Wrap,
    halign: HAlign::Left,
    available_width: Some(WRAP_W),
};

const UI_FACE: GlyphFont = GlyphFont {
    font_size: BODY_PX,
    line_height: BODY_PX * LEADING_RATIO,
    family: FontFamily::SANS,
    weight: FontWeight::REGULAR,
    slant: FontSlant::Normal,
};

/// `font` keyed once, outside the measured loop. Keyed in a table of its own: `font` is in
/// [`FontFamily::SANS`], which every table keys first, so the key names it in any shaper.
fn keyed(font: GlyphFont) -> ShapingFont {
    debug_assert_eq!(font.family, FontFamily::SANS);
    ShapingFont::new(font, &FamilyKeys::default())
}

fn unbounded(text: &str, font: ShapingFont) -> TextShapeRequest<'_> {
    TextShapeRequest::unbounded(text, font).expect("a bench run has text and a usable face")
}

/// [`TEXT`] as one ellipsized label: the reuse slot it is measured through and its face.
#[derive(Clone, Copy, Debug)]
struct TruncatedRun {
    slot: TextRunSlot,
    font: ShapingFont,
}

impl TruncatedRun {
    /// The label at `slot` in [`UI_FACE`] resized to `font_size` and `weight`.
    fn new(slot: &str, font_size: f32, weight: FontWeight) -> Self {
        Self {
            slot: TextRunSlot {
                widget_id: WidgetId::from_hash(slot),
                ordinal: 0,
            },
            font: keyed(GlyphFont {
                font_size,
                line_height: font_size * LEADING_RATIO,
                weight,
                ..UI_FACE
            }),
        }
    }

    fn measure(self, text_system: &mut TextSystem, width: f32) -> ShapedText {
        let binding = RunBinding {
            wrap: TextWrap::Ellipsis,
            halign: HAlign::Left,
            available_width: Some(width),
        };
        text_system
            .measure(self.slot, unbounded(TEXT, self.font), binding)
            .shaped
    }

    /// One drag frame: layout commits a fresh width, the encoder restores the buffer it
    /// replays, the frame boundary ages the cache. Dropping the render leaves everything
    /// probationary; dropping the boundary makes the drag an unbounded fill.
    fn drag_frame(self, text: &mut TextSystem, shaper: &TextShaper, step: u32) -> ShapedText {
        let measured = self.measure(text, drag_width(step));
        shaper.render_ensure(
            TextShapeRequest::for_key(TEXT, measured.key.expect("the bench shapes through cosmic"))
                .expect("the bench fixture has text"),
        );
        frame_end(text, shaper);
        measured
    }
}

/// The committed width of drag step `step`: a pixel apart, as an offer floors to whole ones,
/// cycling every [`DRAG_WIDTHS`].
const fn drag_width(step: u32) -> f32 {
    (40 + step % DRAG_WIDTHS) as f32
}

/// Check that `run` is a new key at every step of a drag, so no step is a hit on the last's.
fn assert_each_step_misses(run: TruncatedRun) {
    let mut text = TextSystem::new(TextShaper::new());
    let keys: Vec<_> = (0..=DRAG_WIDTHS)
        .map(|step| run.measure(&mut text, drag_width(step)).key)
        .collect();
    for pair in keys.windows(2) {
        assert_ne!(pair[0], pair[1], "a step kept the last one's width");
    }
}

/// One frame boundary as `WindowFrames::record` drives it: the reuse-row sweep, then the clock
/// tick. Leaving the tick out measures a cache nothing can expire from.
fn frame_end(text: &mut TextSystem, shaper: &TextShaper) {
    text.end_frame(&WidgetIdSet::default());
    shaper.tick_frame();
}

/// A/B for the `TextSystem` reuse-slot layer: steady-state `TextSystem::measure` hits vs the raw
/// shaper dispatches the layer-less design would issue per frame (one unbounded probe for
/// single-line runs; unbounded root plus bounded resolve for wrapped runs). Each iteration
/// measures all [`REUSE_LAYER_LABELS`] once and ends the frame; request construction, including
/// the text hash, is inside the loop on both sides.
///
/// The frame boundary is split as each design pays it: `TextSystem::end_frame` retains every
/// row, so it is the layer's alone; the clock tick ages the shaped-buffer cache in both.
fn bench_reuse_layer(group: &mut CaseGroup<'_>) {
    let face = keyed(UI_FACE);
    let request_for = |text| unbounded(text, face);

    group.throughput(Throughput::Elements(REUSE_LAYER_LABELS as u64));
    bench_shared_content(group);

    let labels: Vec<String> = (0..REUSE_LAYER_LABELS)
        .map(|i| format!("Reuse layer probe label number {i}"))
        .collect();
    let slots: Vec<TextRunSlot> = (0..REUSE_LAYER_LABELS)
        .map(|i| TextRunSlot {
            widget_id: WidgetId::from_hash("reuse-layer-bench"),
            ordinal: i as u16,
        })
        .collect();

    group.bench_function(Backend::Cpu.case("reuse_layer/single_line_hit"), |b| {
        let shaper = TextShaper::new();
        let mut text_system = TextSystem::new(shaper.clone());
        for (slot, text) in slots.iter().zip(&labels) {
            text_system.measure(*slot, request_for(text), SINGLE_LINE);
        }
        b.iter(|| {
            for (slot, text) in slots.iter().zip(&labels) {
                black_box(text_system.measure(*slot, request_for(text), SINGLE_LINE));
            }
            frame_end(&mut text_system, &shaper);
        });
    });

    group.bench_function(Backend::Cpu.case("reuse_layer/single_line_dispatch"), |b| {
        let shaper = TextShaper::new();
        for text in &labels {
            shaper.root(request_for(text), WrapFloor::Skip);
        }
        b.iter(|| {
            for text in &labels {
                black_box(shaper.root(request_for(text), WrapFloor::Skip));
            }
            shaper.tick_frame();
        });
    });

    group.bench_function(Backend::Cpu.case("reuse_layer/wrap_hit"), |b| {
        let shaper = TextShaper::new();
        let mut text_system = TextSystem::new(shaper.clone());
        for (slot, text) in slots.iter().zip(&labels) {
            text_system.measure(*slot, request_for(text), WRAPPED);
        }
        b.iter(|| {
            for (slot, text) in slots.iter().zip(&labels) {
                black_box(text_system.measure(*slot, request_for(text), WRAPPED));
            }
            frame_end(&mut text_system, &shaper);
        });
    });

    group.bench_function(Backend::Cpu.case("reuse_layer/wrap_dispatch"), |b| {
        let shaper = TextShaper::new();
        for text in &labels {
            let request = request_for(text);
            shaper.root(request, WrapFloor::Skip);
            shaper.resolve(request.with_bound(WrapBound::new(WRAP_W, HAlign::Left, LineFit::Wrap)));
        }
        b.iter(|| {
            for text in &labels {
                let request = request_for(text);
                black_box(shaper.root(request, WrapFloor::Skip));
                black_box(shaper.resolve(request.with_bound(WrapBound::new(
                    WRAP_W,
                    HAlign::Left,
                    LineFit::Wrap,
                ))));
            }
            shaper.tick_frame();
        });
    });
}

/// The two workloads that separate a per-widget reuse address from a content-addressed one,
/// the evidence for keying the reuse map on `(WidgetId, ordinal)` rather than `TextShapeKey`.
///
/// `shared_content` draws one repeated label across many widgets, where content addressing
/// would collapse 64 rows into one. `contended_width` measures it at two widths, which
/// per-widget rows hold in separate wrap slots and a shared row cannot. Content-keying
/// prototyped at 46% and 170% slower on these and 37-43% on the plain hit paths, since a
/// 24-byte `TextShapeKey` hash costs more than the dedup saves.
fn bench_shared_content(group: &mut CaseGroup<'_>) {
    const REPEATED: &str = "Enabled";
    let face = keyed(UI_FACE);
    let request = || unbounded(REPEATED, face);
    let slots: Vec<TextRunSlot> = (0..REUSE_LAYER_LABELS)
        .map(|i| TextRunSlot {
            widget_id: WidgetId::from_hash("shared-content-bench"),
            ordinal: i as u16,
        })
        .collect();

    group.bench_function(Backend::Cpu.case("reuse_layer/shared_content"), |b| {
        let shaper = TextShaper::new();
        let mut text_system = TextSystem::new(shaper.clone());
        for slot in &slots {
            text_system.measure(*slot, request(), WRAPPED);
        }
        b.iter(|| {
            for slot in &slots {
                black_box(text_system.measure(*slot, request(), WRAPPED));
            }
            frame_end(&mut text_system, &shaper);
        });
    });

    group.bench_function(Backend::Cpu.case("reuse_layer/contended_width"), |b| {
        let shaper = TextShaper::new();
        let mut text_system = TextSystem::new(shaper.clone());
        let widths = [WRAP_W, WRAP_W - 40.0];
        for (i, slot) in slots.iter().enumerate() {
            let binding = RunBinding {
                available_width: Some(widths[i % 2]),
                ..WRAPPED
            };
            text_system.measure(*slot, request(), binding);
        }
        b.iter(|| {
            for (i, slot) in slots.iter().enumerate() {
                let binding = RunBinding {
                    available_width: Some(widths[i % 2]),
                    ..WRAPPED
                };
                black_box(text_system.measure(*slot, request(), binding));
            }
            frame_end(&mut text_system, &shaper);
        });
    });
}

/// One frame of a resize drag, the workload the shaped-buffer cache's retention policy exists
/// for and the only arm that reaches probation, protection, supersession and expiry.
///
/// Each frame commits a new whole-pixel width, minting a bounded key nothing asks for again, so
/// one long-lived `TextSystem` is the honest fixture; rebuilding it per batch would measure a
/// cold cache. Both layout's measure and the encoder's restore are modeled, since the restore
/// promotes a buffer onto the long window; a layout-only fixture looks bounded regardless.
///
/// The residency assertion is the guard: with supersession the drag holds a handful of
/// buffers; without it every rendered frame is promoted to the 120-frame window.
fn bench_resize_drag(group: &mut CaseGroup<'_>) {
    group.throughput(Throughput::Elements(1));
    group.bench_function(Backend::Cpu.case("resize_drag/frame"), |b| {
        let run = TruncatedRun::new("text-shape-resize-drag", BODY_PX, FontWeight::REGULAR);
        assert_each_step_misses(run);
        let shaper = TextShaper::new();
        let mut text = TextSystem::new(shaper.clone());

        // Prime a fixed-length drag and judge residency on that, not on criterion's
        // iteration count.
        for step in 0..DRAG_PRIME_FRAMES {
            black_box(run.drag_frame(&mut text, &shaper, step));
        }
        let resident = shaper.cosmic_cache_len();
        assert!(
            resident <= DRAG_RESIDENCY_LIMIT,
            "a {DRAG_PRIME_FRAMES}-frame drag settled at {resident} shaped \
             buffers, over the {DRAG_RESIDENCY_LIMIT} the probation window \
             allows — supersession is not reaching the bounded keys it mints, \
             so retention is tracking the protected window",
        );

        let mut step = DRAG_PRIME_FRAMES;
        b.iter(|| {
            let measured = run.drag_frame(&mut text, &shaper, step);
            step = step.wrapping_add(1);
            black_box(measured.extent.size)
        });
    });
}

/// The truncation miss path, where the ellipsis-advance memo is consulted: every frame commits
/// a fresh width, so the cut and the "…" reservation are redone.
///
/// `two_faces` alternates a body style with a heavier heading, the order record traversal
/// produces, which a single-slot memo misses on every call. The label is long enough that the
/// cut keeps a short prefix: the string is shaped once into the cached unbounded probe and only
/// the prefix is reshaped per width.
fn bench_ellipsis_churn(group: &mut CaseGroup<'_>) {
    const HEADING_PX: f32 = 20.0;
    group.throughput(Throughput::Elements(1));

    group.bench_function(Backend::Cpu.case("ellipsis_width_churn/one_face"), |b| {
        let shaper = TextShaper::new();
        let mut text = TextSystem::new(shaper.clone());
        let run = TruncatedRun::new("text-shape-ellipsis-churn", BODY_PX, FontWeight::REGULAR);
        assert_each_step_misses(run);
        let mut step = 0u32;
        b.iter(|| {
            let width = drag_width(step);
            step = step.wrapping_add(1);
            let measured = run.measure(&mut text, width);
            frame_end(&mut text, &shaper);
            black_box(measured.extent.size)
        });
    });

    group.bench_function(Backend::Cpu.case("ellipsis_width_churn/two_faces"), |b| {
        let shaper = TextShaper::new();
        let mut text = TextSystem::new(shaper.clone());
        let body_run = TruncatedRun::new(
            "text-shape-ellipsis-churn-body",
            BODY_PX,
            FontWeight::REGULAR,
        );
        let head_run = TruncatedRun::new(
            "text-shape-ellipsis-churn-head",
            HEADING_PX,
            FontWeight::BOLD,
        );
        let mut step = 0u32;
        b.iter(|| {
            let width = drag_width(step);
            step = step.wrapping_add(1);
            // Body then heading, as a row records: one memo slot evicts the other's face.
            let body = body_run.measure(&mut text, width);
            let head = head_run.measure(&mut text, width);
            frame_end(&mut text, &shaper);
            black_box((body.extent.size, head.extent.size))
        });
    });
}

/// What a frame of a focused multi-line field asks of the shaper: its layout, a hit in the cache,
/// the caret at the end of the text, and the whole text selected, over 2,000 lines of 50 bytes,
/// none of which wraps.
fn bench_probe(group: &mut CaseGroup<'_>) {
    const PROBE_LINES: usize = 2_000;
    const PROBE_LINE_LEN: usize = 50;

    group.throughput(Throughput::Elements(1));
    group.bench_function(Backend::Cpu.case("probe/long_field"), |b| {
        let line = &TEXT[..PROBE_LINE_LEN - 1];
        let text = vec![line; PROBE_LINES].join("\n");
        let run = TextRun {
            text: &text,
            font: UI_FACE,
            wrap: TextWrap::Wrap,
            align: Align::new(HAlign::Left, VAlign::Auto),
            max_width: Some(800.0),
        };
        let shaper = TextShaper::new();
        let mut rects = Vec::new();
        let mut frame = || {
            let probe = shaper.layout(&run);
            let caret = probe.caret_at(text.len());
            probe.selection_rects(0..text.len(), &mut rects);
            (caret, rects.len())
        };
        assert_eq!(frame().1, PROBE_LINES, "a line wrapped or has no rect");
        b.iter(|| black_box(frame()));
    });
}

/// `atomic/text_shape/cpu/<case>`: the reuse-slot layer against raw shaper dispatches, one
/// resize-drag frame, the truncation miss path, and a caret and a selection probed in a long
/// field. Per label, or per frame.
pub(crate) fn atomic(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "text_shape", Scale::Sample);
    bench_reuse_layer(&mut group);
    bench_resize_drag(&mut group);
    bench_ellipsis_churn(&mut group);
    bench_probe(&mut group);
    group.finish();
}
