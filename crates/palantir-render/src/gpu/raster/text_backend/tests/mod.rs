//! Text-backend tests: GPU regression coverage for the encoded-glyph cache (liveness, clipping) and
//! the atlas empty-entry sweep. GPU-wire layout pins live in
//! `gpu::pipeline::raster_pipeline`.

use crate::gpu::atlas::AtlasPool;
use crate::gpu::atlas::atlas_format::AtlasFormat;
use crate::gpu::atlas::tenant::Tenant;
use crate::gpu::pipeline::raster_pipeline::raster_quad::RasterQuad;
use crate::gpu::raster::raster_atlas::test_internals::unplaced_dies_at;
use crate::gpu::raster::raster_pass::RasterDraw;
use crate::gpu::raster::text_backend::TextBackend;
use crate::gpu::raster::text_backend::encode::cache::{ENCODED_CACHE_KEEP_FRAMES, EncodedGlyph};
use crate::gpu::raster::text_backend::tests::text_rig::{PHYSICAL, TextRig};
use crate::renderer::render_buffer::clip_chain::ClipChain;
use crate::renderer::render_buffer::row_spin::RowSpin;
use crate::renderer::render_buffer::text_draw_row::{TextClip, TextDrawRow};
use glam::{IVec2, UVec2, Vec2};
use palantir_core::internals::{TextRunSlot, TextSystem};
use palantir_core::parts::{
    LibmVec2, RENDERED_RUN_KEEP_FRAMES, RENDERED_RUN_KEEP_SPREAD_MASK, RgbaF16, ShaperParts, URect,
};
use palantir_core::suite_internals::TestShape;
use palantir_core::{ContentType, GlyphFont, Span, TextWrap, WidgetId};
use std::slice;

mod text_rig;

/// A run that hits the encoded cache must still stamp every raster it draws in the pool;
/// otherwise a steadily-cached run's rasters age out and an eviction under zoom's atlas pressure
/// takes one it draws.
#[test]
fn cached_run_keeps_its_rasters_live() {
    let mut rig = TextRig::new();

    let runs = [rig.row("File", 14.0 * 1.2, Vec2::new(20.0, 20.0))];
    rig.shaper.drop_cosmic_buffers();
    assert!(
        !rig.shaper.has_cosmic_buffer(runs[0].text.key),
        "fixture must start with an evicted shaped buffer",
    );

    // Frame 1: both caches miss, so the backend rebuilds the shaped buffer, rasterizes and caches.
    rig.frame(2.0, &[&runs]);
    assert!(
        rig.shaper.has_cosmic_buffer(runs[0].text.key),
        "an encoded-cache miss must restore its shaped buffer",
    );
    let arena_after_warmup = rig.backend.encoder.cache().arena_len();
    rig.tick();
    assert!(
        rig.backend.pass.atlas.cached_len() > 0,
        "warmup should have rasterized at least one glyph",
    );

    // Frame 2: same run, encoded-cache hit that must still stamp every glyph in the pool. A clone
    // shares the shaper's cache, so holding a borrow makes any cosmic walk on the hit path panic.
    let shaper = rig.shaper.clone();
    let shaper_borrow = shaper.hold_borrow();
    rig.frame(2.0, &[&runs]);
    drop(shaper_borrow);

    // The pool ages a raster: its stamp is the display frame of the hit.
    let display_frame = rig.pool.frame();
    for (_, span) in rig.backend.encoder.cache().resident_rows() {
        for glyph in rig.backend.encoder.cache().templates(span) {
            let handle = glyph.handle;
            assert_eq!(
                rig.pool.list(handle.format).last_use(handle),
                Some(display_frame),
                "recorded raster {handle:?} not refreshed on hit",
            );
        }
    }
    assert_eq!(
        rig.backend.encoder.cache().arena_len(),
        arena_after_warmup,
        "a pure cache-hit frame must not append a replacement span",
    );
}

/// A raster gone from the pool invalidates the runs that drew it and no other.
#[test]
fn an_evicted_raster_invalidates_only_its_runs() {
    let mut rig = TextRig::new();

    let runs = [
        rig.row("AB", 14.0 * 1.2, Vec2::new(20.0, 20.0)),
        rig.row("ZZZZ", 14.0 * 1.2, Vec2::new(20.0, 60.0)),
    ];

    rig.frame(2.0, &[&runs]);
    assert_eq!(rig.backend.encoder.cache().rows(), 2);
    rig.tick();

    let entries: Vec<_> = rig.backend.encoder.cache().resident_rows().collect();
    // Invalidate the "AB" run through its *second* glyph: the replay emits "A" before the
    // mismatch, pinning the partial-output rollback rather than a first-glyph bail.
    let (invalidated_key, invalidated_span) = entries
        .iter()
        .copied()
        .find(|(_, span)| span.len == 2)
        .expect("the two-glyph run must have a cached span");
    let invalidated = rig.backend.encoder.cache().templates(invalidated_span)[1].handle;
    let (stable_key, stable_span) = entries
        .iter()
        .copied()
        .find(|(_, span)| {
            rig.backend
                .encoder
                .cache()
                .templates(*span)
                .iter()
                .all(|glyph| glyph.handle != invalidated)
        })
        .expect("test runs must use disjoint rasters");
    let arena_before = rig.backend.encoder.cache().arena_len();

    // As an eviction would: the pool takes the raster back, so its handle reads as stale.
    rig.pool.release(invalidated);
    rig.frame(2.0, &[&runs]);

    assert_eq!(
        rig.backend.pass.instances().len(),
        6,
        "the rolled-back hit must not leak its partially emitted glyphs",
    );
    assert_eq!(
        rig.backend.encoder.cache().span_of(&stable_key),
        Some(stable_span),
        "a disjoint run must retain its encoded span",
    );
    // The rebuild is proven by the handle below, not the row's landing: the same-length re-encode
    // reclaims the dropped row's block, so invalidation costs no arena growth.
    let replacement = rig
        .backend
        .encoder
        .cache()
        .span_of(&invalidated_key)
        .expect("the invalidated run must be re-encoded");
    assert_eq!(
        replacement, invalidated_span,
        "the rebuilt run must reclaim the block its stale template freed",
    );
    assert_eq!(
        rig.backend.encoder.cache().arena_len(),
        arena_before,
        "a slot invalidation must not grow the arena",
    );
    let rebuilt = rig.backend.encoder.cache().templates(replacement)[1].handle;
    assert_ne!(
        rebuilt, invalidated,
        "the replacement must record the raster filed again"
    );
    assert!(
        rig.pool.placement(rebuilt).is_some(),
        "and that raster is live"
    );
}

/// A cached run whose glyphs a drain moved replays at their new places, with no re-encode: on
/// pages of 64², the run's glyphs sit on the first page; 32² icons fill the rest of it and open a
/// second, and those on the first go, which leaves it the emptiest, its glyphs fitting the
/// second's free texels twice. The decay drains them there and closes the first page, and the
/// next frame's replay packs each glyph's `uv` from its moved placement, on page 1, as a mask.
#[test]
fn a_cached_run_replays_its_moved_glyphs_where_they_moved() {
    let mut rig = TextRig::new();
    rig.pool = AtlasPool::uniform(64, 64, 1 << 20);
    let runs = [rig.row("File", 14.0 * 1.2, Vec2::new(20.0, 20.0))];
    rig.frame(1.0, &[&runs]);
    let templates: Vec<EncodedGlyph> = rig
        .backend
        .encoder
        .cache()
        .resident_rows()
        .flat_map(|(_, span)| rig.backend.encoder.cache().templates(span).to_vec())
        .collect();
    assert!(
        templates
            .iter()
            .all(|g| rig.pool.placement(g.handle).unwrap().page == 0)
    );
    let mut icons = Vec::new();
    for _ in 0..16 {
        let icon = rig
            .pool
            .allocate(AtlasFormat::R8, Tenant::Icons.owner(), UVec2::splat(32))
            .unwrap()
            .handle;
        icons.push(icon);
        if rig.pool.placement(icon).unwrap().page == 1 {
            break;
        }
    }
    for &icon in &icons {
        if rig.pool.placement(icon).unwrap().page == 0 {
            rig.pool.release(icon);
        }
    }
    rig.tick();
    rig.tick();
    assert!(rig.pool.list(AtlasFormat::R8).page(0).is_none(), "drained");
    let arena = rig.backend.encoder.cache().arena_len();
    rig.frame(1.0, &[&runs]);
    assert_eq!(rig.backend.encoder.cache().arena_len(), arena, "replayed");
    let quads = rig.backend.pass.instances();
    assert_eq!(quads.len(), templates.len());
    for (quad, glyph) in quads.iter().zip(&templates) {
        let placement = rig.pool.placement(glyph.handle).unwrap();
        assert_eq!(placement.page, 1);
        assert_eq!(
            quad.uv_and_kind,
            RasterQuad::pack_uv(placement.origin.x, placement.origin.y, 1, ContentType::Mask)
        );
    }
}

/// A replayed run's quads are the miss's to the byte: the first frame of a run lays it out and
/// files its glyphs, the second replays its template through the same [`RasterQuad::placed`], at
/// the same places, in the same color, with no re-encode.
#[test]
fn a_replayed_run_draws_the_quads_its_miss_drew() {
    let mut rig = TextRig::new();
    let runs = [TextDrawRow {
        color: RgbaF16::new(0.78, 0.39, 0.2, 1.0),
        ..rig.row("File", 14.0 * 1.2, Vec2::new(20.0, 20.0))
    }];
    rig.frame(1.0, &[&runs]);
    let missed = rig.backend.pass.instances().to_vec();
    let arena = rig.backend.encoder.cache().arena_len();
    rig.tick();
    rig.frame(1.0, &[&runs]);
    assert_eq!(rig.backend.encoder.cache().arena_len(), arena, "replayed");
    assert!(!missed.is_empty());
    assert_eq!(
        bytemuck::cast_slice::<RasterQuad, u8>(rig.backend.pass.instances()),
        bytemuck::cast_slice::<RasterQuad, u8>(&missed),
    );
}

/// Two batches prepared in one frame ride a single deferred vertex buffer write
/// (`TextBackend::flush` after all `prepare_batch` calls). The per-batch `starts` must partition
/// the shared instance vec and each batch's glyphs keep their own color/placement: same atlas uv +
/// dim and x, y shifted by the 40 px origin delta (an integer so subpixel bins match), distinct
/// colors, and each run's own clip chain, which the cached template of the first run does not carry
/// into the second.
#[test]
fn deferred_upload_keeps_batches_distinct() {
    let mut rig = TextRig::new();

    let color_a = RgbaF16::new(0.94, 0.94, 0.94, 1.0);
    let color_b = RgbaF16::new(0.78, 0.39, 0.2, 1.0);
    let run_a = TextDrawRow {
        color: color_a,
        ..rig.row("File", 16.8, Vec2::new(20.0, 20.0))
    };
    let chain_b = ClipChain::new(Span::new(3, 2));
    let run_b = TextDrawRow {
        color: color_b,
        clip: chain_b,
        ..rig.row("File", 16.8, Vec2::new(20.0, 60.0))
    };

    rig.frame(1.0, &[slice::from_ref(&run_a), slice::from_ref(&run_b)]);

    let n = rig.backend.pass.instances().len() / 2;
    assert_eq!(n, 4, "'File' shapes to one glyph per character");
    assert_eq!(rig.backend.pass.batch_span(0), Span::new(0, n as u32));
    assert_eq!(
        rig.backend.pass.batch_span(1),
        Span::new(n as u32, n as u32)
    );

    for (ga, gb) in rig.backend.pass.instances()[..n]
        .iter()
        .zip(&rig.backend.pass.instances()[n..2 * n])
    {
        assert_eq!(ga.color, color_a);
        assert_eq!(gb.color, color_b);
        assert_eq!(ga.clip, ClipChain::NONE);
        assert_eq!(gb.clip, chain_b);
        assert_eq!(gb.uv_and_kind, ga.uv_and_kind);
        assert_eq!(gb.dim, ga.dim);
        assert_eq!(gb.pos, ga.pos + IVec2::new(0, 40));
    }
    rig.tick();
}

/// A turned run emits the quads its unturned twin does, from the same encoded template, into the
/// turned buffer, each carrying the run's physical pivot, `(cos, sin)` and clip chain; the unturned
/// buffer gets none of them, a batch mixing both draws them in emission order, and a later
/// unturned frame emits flat again.
#[test]
fn a_turned_run_emits_its_unturned_quads_into_the_turned_buffer() {
    let mut rig = TextRig::new();
    let flat = rig.row("File", 16.8, Vec2::new(20.0, 20.0));
    let spin = RowSpin {
        pivot: Vec2::new(30.0, 25.0),
        angle: 0.5,
    };
    let chain = ClipChain::new(Span::new(0, 1));
    let turned = TextDrawRow {
        spin: Some(spin),
        clip: chain,
        ..flat
    };

    rig.frame(1.0, &[slice::from_ref(&flat)]);
    let unturned = rig.backend.pass.instances().to_vec();
    assert_eq!(
        unturned.len(),
        4,
        "'File' shapes to one glyph per character"
    );
    assert!(rig.backend.pass.spun.is_empty());
    rig.tick();

    rig.frame(1.0, &[slice::from_ref(&turned)]);
    assert!(
        rig.backend.pass.instances().is_empty(),
        "nothing stays flat"
    );
    let rotor = Vec2::libm_from_angle(0.5);
    assert_eq!(rig.backend.pass.spun.len(), unturned.len());
    for (spun, quad) in rig.backend.pass.spun.iter().zip(&unturned) {
        assert_eq!(spun.quad.pos, quad.pos);
        assert_eq!(spun.quad.uv_and_kind, quad.uv_and_kind);
        assert_eq!((spun.pivot, spun.rotor), (spin.pivot, rotor));
        assert_eq!(spun.quad.clip, chain);
    }
    rig.tick();

    // A batch draws in emission order, back-to-back turned runs as one draw; a turned run that
    // opens the next batch stays that batch's own. An empty batch draws nothing, and the last one
    // starts past the quads of those before it and ends on a turned run.
    let flat_low = rig.row("File", 16.8, Vec2::new(20.0, 60.0));
    let turned_low = TextDrawRow {
        spin: Some(spin),
        ..flat_low
    };
    rig.frame(
        1.0,
        &[
            &[flat, turned, turned_low, flat_low],
            slice::from_ref(&turned),
            &[],
            &[flat, turned, flat_low, turned_low],
        ],
    );
    let draws = |batch_idx| rig.backend.pass.draws(batch_idx).collect::<Vec<_>>();
    assert_eq!(
        draws(0),
        [
            RasterDraw::Flat(Span::new(0, 4)),
            RasterDraw::Spun(Span::new(0, 8)),
            RasterDraw::Flat(Span::new(4, 4)),
        ]
    );
    assert_eq!(draws(1), [RasterDraw::Spun(Span::new(8, 4))]);
    assert_eq!(draws(2), []);
    assert_eq!(
        draws(3),
        [
            RasterDraw::Flat(Span::new(8, 4)),
            RasterDraw::Spun(Span::new(12, 4)),
            RasterDraw::Flat(Span::new(12, 4)),
            RasterDraw::Spun(Span::new(16, 4)),
        ]
    );
    rig.tick();

    rig.frame(1.0, &[slice::from_ref(&flat)]);
    assert_eq!(rig.backend.pass.instances().len(), unturned.len());
    assert!(rig.backend.pass.spun.is_empty());
    rig.tick();
}

/// A run whose lines are partially y-culled by its bounds must not populate the encoded cache:
/// `EncodedKey` omits bounds, so after integer-pixel scrolling the key would replay the truncated
/// template and revealed lines would stay blank.
#[test]
fn partially_culled_run_is_not_cached() {
    let mut rig = TextRig::new();

    let mut run = rig.row("abc\ndef\nxyz", 16.0, Vec2::ZERO);
    // Clip to the first line: the pre-cull keeps lines with line_top <= bounds_bot, so h = 10 keeps
    // line 0.
    run.bounds = URect::new(0, 0, PHYSICAL.x, 10);
    run.reach = TextClip::Cut;

    // Frame 1: clipped encode gives 3 instances and no cache entry.
    rig.frame(1.0, &[slice::from_ref(&run)]);
    assert_eq!(
        rig.backend.pass.instances().len(),
        3,
        "only line 0's 3 glyphs survive the cull"
    );
    assert_eq!(
        rig.backend.encoder.cache().rows(),
        0,
        "a culled encode must not become a cache template",
    );
    rig.tick();

    rig.frame(1.0, &[slice::from_ref(&run)]);
    assert_eq!(rig.backend.pass.instances().len(), 3);
    assert_eq!(rig.backend.encoder.cache().rows(), 0);
    rig.tick();

    // Frame 3, unclipped: 9 instances, cached under the same key as the clipped frames.
    run.bounds = URect::new(0, 0, PHYSICAL.x, PHYSICAL.y);
    run.reach = TextClip::Whole;
    rig.frame(1.0, &[slice::from_ref(&run)]);
    assert_eq!(rig.backend.pass.instances().len(), 9);
    assert_eq!(rig.backend.encoder.cache().rows(), 1);
    let (_, cached) = rig
        .backend
        .encoder
        .cache()
        .resident_rows()
        .next()
        .expect("the run is cached");
    assert_eq!(
        cached.len, 9,
        "the whole run is cached, not a culled prefix"
    );
    assert_eq!(rig.backend.encoder.cache().arena_len(), 12);
    rig.tick();

    rig.frame(1.0, &[slice::from_ref(&run)]);
    assert_eq!(rig.backend.pass.instances().len(), 9);
    assert_eq!(rig.backend.encoder.cache().rows(), 1);
    assert_eq!(
        rig.backend.encoder.cache().arena_len(),
        12,
        "a hit must not re-encode"
    );
}

/// An uncut run's quads land as encoded; a cut one's clip to its bounds. Cutting 2 px off the left
/// of the first glyph moves that quad's left edge to the cut and narrows it by 2, and leaves every
/// other quad, wholly inside, as it was.
#[test]
fn a_cut_run_clips_its_quads_to_its_bounds() {
    let mut rig = TextRig::new();
    let mut run = rig.row("abc", 16.0, Vec2::new(20.0, 20.0));
    rig.frame(1.0, &[slice::from_ref(&run)]);
    let whole = rig.backend.pass.instances().to_vec();
    assert_eq!(whole.len(), 3, "one quad per glyph");
    rig.tick();

    let first = whole[0];
    assert!(first.size.x > 2, "the first glyph is wider than the cut");
    let cut = first.pos.x + 2;
    let left = u32::try_from(cut).unwrap();
    run.bounds = URect::new(left, 0, PHYSICAL.x - left, PHYSICAL.y);
    run.reach = TextClip::Cut;
    rig.frame(1.0, &[slice::from_ref(&run)]);
    let clipped = rig.backend.pass.instances();
    assert_eq!(clipped.len(), 3);
    assert_eq!(clipped[0].pos, IVec2::new(cut, first.pos.y));
    assert_eq!(clipped[0].size, UVec2::new(first.size.x - 2, first.size.y));
    for (got, was) in clipped[1..].iter().zip(&whole[1..]) {
        assert_eq!((got.pos, got.size, got.dim), (was.pos, was.size, was.dim));
        assert_eq!(got.uv_and_kind, was.uv_and_kind);
    }
    rig.tick();
}

/// Both text caches age on one clock, so a frame drawing no text ages neither and one drawing text
/// ages both by the same step. A counter of this side's own, bumped in `end_frame`, would miss
/// every frame that prepared no text batch and leave `RENDERED_RUN_KEEP_FRAMES` spanning two
/// windows in different units. Only this cross-check catches it.
#[test]
fn both_caches_age_on_one_clock_including_text_free_frames() {
    let mut rig = TextRig::new();

    let runs = [rig.row("aged", 14.0 * 1.2, Vec2::new(20.0, 20.0))];
    rig.frame(1.0, &[&runs]);
    assert_eq!(rig.backend.encoder.cache().rows(), 1, "the run is cached");
    rig.tick();

    // Text-free frames never call `prepare_batch`, so `starts` stays empty; both clocks must still
    // move in lockstep.
    for _ in 0..8 {
        let before = ShaperParts::of(&rig.shaper).frame();
        rig.tick();
        assert_eq!(
            ShaperParts::of(&rig.shaper).frame(),
            before + 1,
            "a text-free frame must still advance the shared clock",
        );
    }

    // The encoded entry expires on the same clock: last used at frame 0, it dies one frame past
    // its window.
    assert_eq!(
        rig.backend.encoder.cache().rows(),
        1,
        "premise: still inside the keep window",
    );
    while ShaperParts::of(&rig.shaper).frame()
        <= RENDERED_RUN_KEEP_FRAMES + RENDERED_RUN_KEEP_SPREAD_MASK
    {
        rig.tick();
    }
    assert_eq!(
        rig.backend.encoder.cache().rows(),
        0,
        "text-free frames must age the encoded cache out",
    );
    assert!(
        !rig.shaper.has_cosmic_buffer(runs[0].text.key),
        "…and the shaped buffer with it, on the same clock — later, by \
         this run's share of `RENDERED_RUN_KEEP_SPREAD_MASK`, but on that clock",
    );
}

/// A label that shows "A", "B" for nine frames, and "A" again, which paints from its encoded
/// template: "A" lost its shape on probation and was shaped anew, so the replay marks the new
/// buffer painted, and the label's row holds it for as long as it shows.
#[test]
fn a_run_that_paints_from_its_template_keeps_its_shape() {
    let mut rig = TextRig::new();
    let mut text = TextSystem::new(rig.shaper.clone());
    let slot = TextRunSlot {
        widget_id: WidgetId::from_hash("label"),
        ordinal: 0,
    };
    let rows = ["A", "B"].map(|label| rig.row(label, 14.0, Vec2::splat(20.0)));
    rig.shaper.drop_cosmic_buffers();
    let mut key = None;
    for frame in 0..=10 {
        let shown = usize::from((1..=9).contains(&frame));
        let shape = TestShape::new(GlyphFont::new(14.0));
        key = text
            .shape_run(slot, ["A", "B"][shown], shape, TextWrap::SingleLine)
            .key;
        assert_eq!(key, Some(rows[shown].text.key));
        rig.frame(1.0, &[&rows[shown..=shown]]);
        rig.tick();
    }
    assert_eq!(rig.backend.encoder.cache().rows(), 2, "\"A\" replayed");
    for _ in 0..332 {
        rig.tick();
    }
    assert!(rig.shaper.has_cosmic_buffer(key.unwrap()));
}

/// A zero-area glyph entry (whitespace) swept by the empty-entry sweep must re-insert cleanly
/// through `insert_unplaced` on next use.
#[test]
fn swept_empty_glyph_reinserts() {
    let mut rig = TextRig::new();

    let runs = [rig.row(" ", 16.0, Vec2::new(2.0, 2.0))];
    let empties = |b: &TextBackend| b.pass.atlas.unplaced_len();

    rig.frame(1.0, &[&runs]);
    assert!(
        rig.backend.pass.instances().is_empty(),
        "whitespace prepares a text batch without drawable glyphs",
    );
    assert_eq!(
        empties(&rig.backend),
        1,
        "the space rasterizes to one zero-area entry"
    );
    rig.tick();

    // The space was rasterized on display frame 0, so its ticket falls due at
    // `unplaced_dies_at(0)`; advance one frame past it with text frames that never touch the
    // space.
    while rig.pool.frame() < unplaced_dies_at(0) + 1 {
        rig.frame(1.0, &[&[]]);
        rig.tick();
    }
    assert_eq!(
        empties(&rig.backend),
        0,
        "stale empty entry reclaimed once its own window lapsed",
    );

    // Re-encoding re-inserts the empty entry (the encoded cache was swept after
    // `ENCODED_CACHE_KEEP_FRAMES` idle frames).
    rig.frame(1.0, &[&runs]);
    assert_eq!(
        empties(&rig.backend),
        1,
        "swept empty glyph re-inserts on next use"
    );
    rig.tick();
}

/// An encoded run lives a whole keep window, and its key's spread, past the frame that last
/// replayed it, on the shaper's clock as that frame prepared: replayed at frame 5, it stays through
/// the sweep at `5 + ENCODED_CACHE_KEEP_FRAMES + spread` and goes at the one after. A stamp from
/// the clock of the last submit's end, a frame behind the record pass's tick, would take it a frame
/// early.
#[test]
fn a_replayed_run_keeps_a_whole_window_from_its_frame() {
    let mut rig = TextRig::new();
    let runs = [rig.row("File", 16.0, Vec2::new(2.0, 2.0))];
    rig.frame(1.0, &[&runs]);
    while ShaperParts::of(&rig.shaper).frame() < 5 {
        rig.tick();
    }
    rig.frame(1.0, &[&runs]);
    let window = ENCODED_CACHE_KEEP_FRAMES + runs[0].text.key.keep_spread();
    while ShaperParts::of(&rig.shaper).frame() <= 5 + window {
        rig.tick();
    }
    assert_eq!(
        rig.backend.encoder.cache().rows(),
        1,
        "kept through the sweep at the window's end"
    );
    rig.tick();
    assert_eq!(rig.backend.encoder.cache().rows(), 0, "gone at the next");
}

/// A glyph larger than a page draws nothing and is tried once: at 250 times 14 px an `H` is past
/// the 2048 px a mask page holds, so its key is cached as drawing nothing, counted once over two
/// frames, and no page opens.
#[test]
fn a_glyph_past_a_page_draws_nothing_and_is_tried_once() {
    let mut rig = TextRig::new();
    let runs = [rig.row("H", 14.0 * 1.2, Vec2::ZERO)];
    for frame in 0..2 {
        rig.frame(250.0, &[&runs]);
        assert_eq!(rig.backend.pass.instance_count(), 0, "frame {frame}");
        assert_eq!(rig.backend.pass.atlas.cached_len(), 1, "frame {frame}");
        assert_eq!(rig.backend.pass.atlas.counters.get().oversized, 1);
        rig.tick();
    }
    assert!(rig.pool.list(AtlasFormat::R8).page(0).is_none());
}
