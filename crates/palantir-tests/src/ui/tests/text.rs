//! What a frame reshapes, what it reuses, and what the shared caches keep.

use std::cell::Cell;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Duration;

use glam::UVec2;

use crate::ui::tests::support::{self, SURFACE};
use palantir_core::internals::{INTER, MONO, Ui, domain, panic_probe};
use palantir_core::parts::{
    Clipboard, EffectRegistry, FrameProcessing, ImageRegistry, ImageStore, Plane,
    RENDERED_RUN_KEEP_FRAMES, ShapeRecord, ShaperParts, TextureId, UiResources,
};
use palantir_core::widget::{Leaf, Widget};
use palantir_core::{
    Align, ColorScheme, Configure, FontFamily, FontSlant, FontWeight, FramePaint, GlyphFont, Image,
    ImageSizeError, ImageState, InternedStr, Layer, PaintAnimation, PaintCurve, PaintRepeat,
    RgbaF32, Shape, Size, TextRun, TextShaper, TextStyle, TextWrap, WidgetId,
};
use palantir_host::Harness;
use palantir_render::parts::{FrameScene, Frontend};
use palantir_widgets::{Grid, Panel, Text, Track};

/// An unchanged Text hits the per-`WidgetId` reuse cache and skips shaping (single-line, wrapped,
/// grid-intrinsic paths).
#[test]
fn text_reshape_skipped_when_unchanged() {
    type Build = fn(&mut Ui);

    // A run fitting its slot resolves once, unbounded; a wider one resolves again, bounded at its
    // wrap width. The grid label fits (1); its fill-column sentence is wider than what the label
    // leaves of 200 px (2).

    let single: Build = |ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Text::new("the quick brown fox")
                .id(WidgetId::from_hash("hello"))
                .show(ui);
        });
    };
    let wrapped: Build = |ui| {
        Panel::vstack().auto_id().width(60.0).show(ui, |ui| {
            Text::new("the quick brown fox jumps over the lazy dog")
                .id(WidgetId::from_hash("wrapped"))
                .font_size(16.0)
                .text_wrap(TextWrap::WrapWithOverflow)
                .show(ui);
        });
    };
    let grid_intrinsic: Build = |ui| {
        Grid::new()
            .id(WidgetId::from_hash("g"))
            .width(200.0)
            .cols(&[Track::HUG, Track::FILL])
            .show(ui, |grid| {
                grid.cell((0, 0), |ui| {
                    Text::new("label")
                        .id(WidgetId::from_hash("hug-col-text"))
                        .show(ui)
                });
                grid.cell((0, 1), |ui| {
                    Text::new("the quick brown fox jumps over the lazy dog")
                        .id(WidgetId::from_hash("fill-col-text"))
                        .text_wrap(TextWrap::WrapWithOverflow)
                        .show(ui)
                });
            });
    };

    for (label, build, first_frame) in [
        ("single-line", single, 1),
        ("wrapped", wrapped, 2),
        ("grid-intrinsic", grid_intrinsic, 3),
    ] {
        let mut h = Harness::mono(UVec2::new(400, 200));
        h.frame(build);
        let after_first = h.ui().shaper().measure_calls();
        assert_eq!(after_first, first_frame, "{label}: first-frame dispatches");
        h.frame(build);
        let after_second = h.ui().shaper().measure_calls();
        assert_eq!(
            after_second,
            after_first,
            "{label}: second identical frame must reuse cached TextMeasurement \
             (extra calls: {})",
            after_second - after_first,
        );
    }
}

#[test]
fn text_reshape_runs_when_content_changes() {
    let render = |content: &'static str| {
        move |ui: &mut Ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                Text::new(content)
                    .id(WidgetId::from_hash("changing"))
                    .show(ui);
            });
        }
    };
    let mut h = Harness::mono(UVec2::new(400, 200));
    h.frame(render("first"));
    let before = h.ui().shaper().measure_calls();
    h.frame(render("second"));
    let after = h.ui().shaper().measure_calls();
    assert_eq!(
        after - before,
        1,
        "content change must trigger exactly one fresh unbounded measure",
    );
}

#[test]
fn text_reuse_evicts_disappeared_widgets() {
    let mut h = Harness::mono(UVec2::new(400, 200));
    h.frame(|ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Text::new("hello")
                .id(WidgetId::from_hash("transient"))
                .show(ui);
        });
    });
    let widget_id = WidgetId::from_hash("transient");
    assert!(
        h.frames().layout().has_text_entry(widget_id, 0),
        "text widget should populate text_reuse on first render",
    );

    h.frame(|ui| {
        Panel::vstack().auto_id().show(ui, |_| {});
    });
    assert!(
        !h.frames().layout().has_text_entry(widget_id, 0),
        "removed widget's reuse entry must be swept",
    );
}

/// A widget that records fewer runs than last frame loses the rows above its new count on that
/// measure pass; `end_frame` only sweeps whole widgets. Driven through the harness because the
/// count comes from `LayoutPass::shape_text_runs`.
#[test]
fn a_widget_recording_fewer_runs_loses_the_rows_above_its_count() {
    let widget_id = WidgetId::from_hash("multi-run");
    let build = move |runs: usize| {
        move |ui: &mut Ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                Widget::new().id(widget_id).record(ui, None, Leaf, |ui| {
                    for i in 0..runs {
                        ui.add_shape(
                            Shape::text(format!("run {i}"), GlyphFont::new(14.0)),
                            RgbaF32::WHITE,
                        );
                    }
                });
            });
        }
    };

    let mut h = Harness::mono(UVec2::new(400, 200));
    h.frame(build(3));
    for ordinal in 0..3 {
        assert!(
            h.frames().layout().has_text_entry(widget_id, ordinal),
            "premise: run {ordinal} took a row",
        );
    }

    h.frame(build(1));
    assert!(
        h.frames().layout().has_text_entry(widget_id, 0),
        "the run it kept"
    );
    assert!(!h.frames().layout().has_text_entry(widget_id, 1));
    assert!(!h.frames().layout().has_text_entry(widget_id, 2));

    // A panel shapes its runs after arrange, where one that has none is not visited.
    let mut h = Harness::mono(UVec2::new(400, 200));
    for (frame, runs) in [2, 1, 0, 1, 0].into_iter().enumerate() {
        h.frame(|ui| {
            Panel::zstack().id(widget_id).size(100.0).show(ui, |ui| {
                Text::new("a child's own").auto_id().show(ui);
                for i in 0..runs {
                    let run = Shape::text(format!("run {i}"), GlyphFont::new(14.0));
                    ui.add_shape(run, RgbaF32::WHITE);
                }
            });
        });
        let held = [0, 1].map(|at| h.frames().layout().has_text_entry(widget_id, at));
        assert_eq!(
            held,
            [runs > 0, runs > 1],
            "frame {frame}: a panel of {runs} runs"
        );
    }
}

#[test]
fn text_reuse_is_window_local_while_cosmic_buffers_are_shared() {
    fn text_window(ui: &mut Ui, content: &'static str, width: f32) {
        Panel::vstack()
            .id(WidgetId::from_hash("shared-root"))
            .width(width)
            .show(ui, |ui| {
                Text::new(content)
                    .id(WidgetId::from_hash("shared-text"))
                    .show(ui);
            });
    }

    let shared = UiResources::isolated_text();
    let mut a = support::ui_with_shared(&shared);
    let mut b = support::ui_with_shared(&shared);
    let text_id = WidgetId::from_hash("shared-text");

    a.frame(|ui| text_window(ui, "window A", 120.0));
    let a_key = a.ui().plane_layout(Plane::MAIN).runs[0].unwrap().key;
    b.frame(|ui| text_window(ui, "window B", 120.0));
    let b_key = b.ui().plane_layout(Plane::MAIN).runs[0].unwrap().key;

    assert_ne!(a_key, b_key, "different window text needs distinct keys");
    for (label, shaper) in [("A", a.ui().shaper()), ("B", b.ui().shaper())] {
        assert!(
            shaper.has_cosmic_buffer(a_key),
            "window {label} shares the buffer cache, so it sees A's key",
        );
        assert!(
            shaper.has_cosmic_buffer(b_key),
            "window {label} shares the buffer cache, so it sees B's key",
        );
    }
    assert!(a.frames().layout().has_text_entry(text_id, 0));
    assert!(b.frames().layout().has_text_entry(text_id, 0));

    let after_b = a.ui().shaper().measure_calls();
    a.frame(|ui| text_window(ui, "window A", 140.0));
    assert_eq!(
        a.ui().shaper().measure_calls(),
        after_b,
        "window B must not overwrite window A's reuse row",
    );

    b.frame(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("shared-root"))
            .width(120.0)
            .show(ui, |_| {});
    });
    assert!(!b.frames().layout().has_text_entry(text_id, 0));
    assert!(a.frames().layout().has_text_entry(text_id, 0));

    let after_b_removal = a.ui().shaper().measure_calls();
    a.frame(|ui| text_window(ui, "window A", 160.0));
    assert_eq!(
        a.ui().shaper().measure_calls(),
        after_b_removal,
        "window B removal must not evict window A's reuse row",
    );
}

const HALF: Duration = Duration::from_millis(500);

/// A leaf of `text` that blinks on a square wave, one step per [`HALF`]; its timer repaint yields
/// paint-only frames.
fn blinking_text(ui: &mut Ui, text: &str) {
    let widget = Widget::new().size((160.0, 30.0));
    widget.record(ui, None, Leaf, |ui| {
        let text = ui.intern(text);
        ui.add_shape(
            Shape::text(
                text,
                GlyphFont {
                    line_height: 19.2,
                    ..GlyphFont::new(16.0)
                },
            )
            .wrap(TextWrap::SingleLine)
            .align(Align::default()),
            RgbaF32::WHITE,
        )
        .animate(
            PaintAnimation::alpha(0.0, 1.0)
                .with_period(HALF * 2)
                .with_steps(NonZeroU32::new(2).unwrap())
                .with_repeat(PaintRepeat::Settle {
                    started_at: HALF,
                    after: Duration::MAX,
                })
                .with_curve(PaintCurve::SQUARE),
        );
    });
}

/// Every frame that reaches the screen advances the shared text clock, `PaintOnly` ones included.
///
/// A stalled clock makes nothing atlas-evictable (`last_use < cur_frame`), so a full atlas
/// starves inserts and can't recover.
#[test]
fn paint_only_frames_advance_the_shared_text_clock() {
    let shared = UiResources::isolated_text();
    let mut ui = Harness::from_resources(shared, SURFACE);
    let shaper = ui.ui().shaper().clone();

    let first = ui.frame(|ui| blinking_text(ui, "paint-only clock"));
    assert_eq!(first.repaint_at, Some(HALF));
    let recorded = ShaperParts::of(&shaper).frame();

    let mut at = HALF;
    for step in 1..=3u32 {
        let report = ui
            .set_time(at)
            .frame_recorded(|_| panic!("PaintOnly must not re-record the tree"));
        assert_eq!(
            report.processing,
            FrameProcessing::PaintOnly,
            "step {step}: fixture must produce a paint-only frame",
        );
        assert_eq!(
            ShaperParts::of(&shaper).frame(),
            recorded + u64::from(step),
            "step {step}: a painted frame must advance the shared text clock",
        );
        at += HALF;
    }

    // Ageing too: entries no longer asked for must expire on paint-only frames alone.
    let before = shaper.cache_counts();
    for step in 0..=RENDERED_RUN_KEEP_FRAMES {
        let report = ui
            .set_time(at)
            .frame_recorded(|_| panic!("PaintOnly must not re-record the tree"));
        assert_eq!(
            report.processing,
            FrameProcessing::PaintOnly,
            "streak step {step}: fixture must keep producing paint-only frames",
        );
        at += HALF;
    }
    let over_the_streak = shaper.cache_counts() - before;
    assert_eq!(
        over_the_streak.expiries, 1,
        "a paint-only streak past the protected window must age the one \
         shaped buffer out; counts over the streak = {over_the_streak:?}",
    );
    assert_eq!(
        over_the_streak.shapes, 0,
        "and must do it without reshaping anything — paint-only records \
         nothing, so there is nothing to shape",
    );
}

#[test]
fn shared_cache_eviction_preserves_idle_windows_paint_only_text_source() {
    let shared = UiResources::isolated_text();
    let mut idle = Harness::from_resources(shared.clone(), SURFACE);
    let mut active = Harness::from_resources(shared, SURFACE);

    let idle_first = idle.frame(|ui| blinking_text(ui, "idle interned window text"));
    assert_eq!(idle_first.repaint_at, Some(HALF));
    let idle_key = idle.ui().plane_layout(Plane::MAIN).runs[0].unwrap().key;

    active.frame(|ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Text::new("active window one").auto_id().show(ui);
            Text::new("active window two").auto_id().show(ui);
        });
    });
    // The blink hides the text, so the frame that shows it again paints it.
    idle.set_time(HALF * 2)
        .frame(|_| panic!("PaintOnly must retain the idle window's prior tree"));
    idle.ui().shaper().drop_cosmic_buffers();
    assert!(
        !idle.ui().shaper().has_cosmic_buffer(idle_key),
        "the idle window's shaped buffer must be gone before the paint",
    );

    let idle_paint = idle
        .set_time(HALF * 3)
        .frame_recorded(|_| panic!("PaintOnly must retain the idle window's prior tree"));
    assert_eq!(idle_paint.processing, FrameProcessing::PaintOnly);
    let damage = idle_paint
        .damage
        .expect("the animated text boundary must repaint");
    assert!(!idle.ui().shaper().has_cosmic_buffer(idle_key));

    let mut frontend = Frontend::for_test();
    frontend.build_alone(FrameScene::of(idle.frames().ui()), damage);
    let run = frontend
        .buffer()
        .texts
        .iter()
        .find(|run| run.text.key == idle_key)
        .copied()
        .expect("PaintOnly must emit the retained text run");
    let scene = FrameScene::of(idle.frames().ui());
    let interned_text = scene.forest.record_store.text.interned();
    assert_eq!(
        interned_text.resolve(run.text.span),
        "idle interned window text",
        "PaintOnly must retain the source needed for backend reconstruction",
    );
    assert!(
        !idle.ui().shaper().has_cosmic_buffer(idle_key),
        "frontend composition must not reconstruct an evicted text buffer",
    );
}

/// Changing only the wrap target keeps the cached unbounded shape; only the wrap reshape reruns.
#[test]
fn wrap_target_change_preserves_unbounded_cache() {
    let render = |slot_w: f32| {
        move |ui: &mut Ui| {
            Panel::vstack().auto_id().width(slot_w).show(ui, |ui| {
                Text::new("the quick brown fox jumps over the lazy dog")
                    .id(WidgetId::from_hash("p"))
                    .font_size(16.0)
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
            });
        }
    };

    let mut h = Harness::mono(UVec2::new(400, 200));
    h.frame(render(60.0));
    let after_first = h.ui().shaper().measure_calls();
    assert_eq!(
        after_first, 2,
        "first frame measures unbounded, then wraps at the 60 px slot",
    );
    h.frame(render(80.0));
    let after_second = h.ui().shaper().measure_calls();
    let delta = after_second - after_first;
    assert_eq!(
        delta, 1,
        "wrap-target change must reshape only the wrap path, not unbounded \
         (extra calls: {delta})",
    );
}

/// `.bold().italic()` reach the record independently; both default to the theme's.
#[test]
fn text_face_hatches_compose_on_the_lowered_record() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        Text::new("plain").id(WidgetId::from_hash("plain")).show(ui);
        Text::new("bold")
            .id(WidgetId::from_hash("bold"))
            .bold()
            .show(ui);
        Text::new("italic")
            .id(WidgetId::from_hash("italic"))
            .italic()
            .show(ui);
        Text::new("both")
            .id(WidgetId::from_hash("both"))
            .bold()
            .italic()
            .show(ui);
    });

    let faces: Vec<(FontWeight, FontSlant)> = h.ui().forest().trees[Plane::MAIN]
        .shapes
        .iter()
        .map(|record| match record {
            ShapeRecord::Text { font, .. } => (font.weight, font.slant),
            shape => panic!("expected text shape, got {shape:?}"),
        })
        .collect();
    assert_eq!(
        faces,
        vec![
            (FontWeight::REGULAR, FontSlant::Normal),
            (FontWeight::BOLD, FontSlant::Normal),
            (FontWeight::REGULAR, FontSlant::Italic),
            (FontWeight::BOLD, FontSlant::Italic),
        ],
    );
}

#[test]
fn widget_text_inputs_lower_exact_bytes() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        let borrowed = String::from("borrowed");
        Text::new(borrowed.as_str())
            .id(WidgetId::from_hash("borrowed"))
            .show(ui);
        Text::new(String::from("owned"))
            .id(WidgetId::from_hash("owned"))
            .show(ui);
        let owned_interned = ui.intern(String::from("owned interned"));
        Text::new(owned_interned)
            .id(WidgetId::from_hash("owned-interned"))
            .show(ui);
        let interned = ui.intern("interned");
        let interned = ui.intern(interned);
        Text::new(interned)
            .id(WidgetId::from_hash("interned"))
            .show(ui);
        let formatted = ui.intern_fmt(format_args!("formatted {}", 7));
        Text::new(formatted)
            .id(WidgetId::from_hash("formatted"))
            .show(ui);
    });

    let store = &h.ui().forest().record_store;
    let interned_text = store.text.interned();
    assert_eq!(
        interned_text.all(),
        "borrowedownedowned internedinternedformatted 7"
    );
    let records = &h.ui().forest().trees[Plane::MAIN].shapes;
    assert_eq!(records.len(), 5);
    for (record, expected) in records.iter().zip([
        "borrowed",
        "owned",
        "owned interned",
        "interned",
        "formatted 7",
    ]) {
        match record {
            ShapeRecord::Text { text, .. } => {
                assert_eq!(interned_text.resolve(text.span), expected);
            }
            shape => panic!("expected text shape, got {shape:?}"),
        }
    }
}

/// `InternedStr` is valid only for the record pass that minted it. Three cases: a later frame,
/// the second pass of a double-layout frame, and another window.
#[test]
fn interned_handles_do_not_outlive_their_record_pass() {
    fn intern_in_own_pass(h: &mut Harness) -> InternedStr {
        let mut escaped = None;
        h.frame(|ui| escaped = Some(ui.intern("escapee")));
        escaped.expect("the pass ran")
    }

    let mut h = Harness::mono(SURFACE);
    let stale = intern_in_own_pass(&mut h);
    panic_probe::assert_panics_with(
        "InternedStr outlived the record pass that minted it",
        || {
            h.frame(|ui| {
                Text::new(stale).id(WidgetId::from_hash("stale")).show(ui);
            });
        },
    );

    // Pass A interns and asks for a relayout; pass B records its handle.
    let mut h = Harness::mono(SURFACE);
    let mut held = None;
    panic_probe::assert_panics_with(
        "InternedStr outlived the record pass that minted it",
        || {
            h.frame(|ui| match held {
                None => {
                    held = Some(ui.intern("escapee"));
                    ui.request_relayout();
                }
                Some(stale) => {
                    Text::new(stale).id(WidgetId::from_hash("pass-b")).show(ui);
                }
            });
        },
    );

    let mut source = Harness::mono(SURFACE);
    let foreign = intern_in_own_pass(&mut source);
    let mut destination = Harness::mono(SURFACE);
    panic_probe::assert_panics_with(
        "InternedStr outlived the record pass that minted it",
        || {
            destination.frame(|ui| {
                Text::new(foreign)
                    .id(WidgetId::from_hash("cross-window"))
                    .show(ui);
            });
        },
    );
}

/// Interning in the recording pass is the contract, including the second pass of a double-layout
/// frame, where each run mints its own handle.
#[test]
fn interning_per_pass_records_the_expected_bytes() {
    let mut h = Harness::cold(SURFACE);
    let mut passes = 0;
    h.frame(|ui| {
        passes += 1;
        let label = ui.intern(if passes == 1 {
            "first pass"
        } else {
            "second pass"
        });
        Text::new(label)
            .id(WidgetId::from_hash("per-pass"))
            .show(ui);
    });
    assert_eq!(passes, 2, "cold first frame must record exactly twice");

    let store = &h.ui().forest().record_store;
    let interned_text = store.text.interned();
    let records = &h.ui().forest().trees[Plane::MAIN].shapes;
    let [ShapeRecord::Text { text, .. }] = records.as_slice() else {
        panic!("expected one text shape, got {records:?}");
    };
    assert_eq!(
        interned_text.resolve(text.span),
        "second pass",
        "the recorded bytes come from the pass that survived",
    );
}

/// The shared text clock counts host frames, not window frames: a window's first frame opens a
/// round and ticks nothing; two windows painting in rounds tick once per round (3 rounds, 3
/// ticks, not 6); a window repainting alone ticks on each repeat (2 ticks), none for the sibling
/// after.
#[test]
fn the_text_clock_ticks_once_per_host_frame() {
    let shared = UiResources::isolated_mono();
    let clock = || ShaperParts::of(shared.text()).frame();
    let mut a = support::ui_with_shared(&shared);
    let mut b = support::ui_with_shared(&shared);
    let start = clock();

    a.frame(|_| {});
    b.frame(|_| {});
    assert_eq!(clock(), start, "first frames tick nothing");
    for round in 1..=3 {
        a.frame(|_| {});
        b.frame(|_| {});
        assert_eq!(clock(), start + round, "one tick per round of both windows");
    }

    a.prime(2, |_| {});
    b.frame(|_| {});
    assert_eq!(
        clock(),
        start + 5,
        "A's two repeats tick twice, and B's frame not at all"
    );
}

/// An image store that counts the host frames opened on it.
#[derive(Debug, Default)]
struct OpenedFrames(Cell<u32>);

impl ImageStore for OpenedFrames {
    fn write(&self, _: TextureId, _: &Image) -> Result<(), ImageSizeError> {
        Ok(())
    }

    fn stream(&self, _: TextureId, _: Image, _: Rc<Cell<u32>>) {}

    fn open_frame(&self) {
        self.0.set(self.0.get() + 1);
    }

    fn is_streaming(&self) -> bool {
        false
    }

    fn state(&self, _: TextureId, _: UVec2) -> ImageState {
        ImageState::Ready
    }

    fn free(&self, _: TextureId) {}
}

/// The images of a host move on once in each of its frames, and no frame of another host over the
/// same shaper counts: windows `a` and `b` frame once each around three frames of the other host's
/// window, which is one host frame here and three there. Another frame of `a` is the second, which
/// `b` joins; `b` alone then opens the third, and a window opened in it joins it.
#[test]
fn a_hosts_images_move_on_once_in_each_of_its_frames() {
    let shaper = TextShaper::mono();
    let host = || {
        let store = Rc::new(OpenedFrames::default());
        let resources = UiResources::new(
            shaper.clone(),
            Clipboard::memory(),
            ImageRegistry::new(Rc::clone(&store)),
            EffectRegistry::default(),
        );
        (store, resources)
    };
    let (here, resources) = host();
    let (there, other) = host();
    let opened = || here.0.get();
    let mut a = support::ui_with_shared(&resources);
    let mut b = support::ui_with_shared(&resources);
    let mut elsewhere = support::ui_with_shared(&other);

    a.frame(|_| {});
    elsewhere.prime(3, |_| {});
    b.frame(|_| {});
    assert_eq!((opened(), there.0.get()), (1, 3));
    a.frame(|_| {});
    b.frame(|_| {});
    assert_eq!(opened(), 2);
    b.frame(|_| {});
    assert_eq!(opened(), 3);
    support::ui_with_shared(&resources).frame(|_| {});
    assert_eq!(opened(), 3);
}

/// A load reaches the frame, not only the text caches. Two facts: `response_for`
/// takes the entry rect from the cascade and the arranged rect from `FrameLayout`,
/// assuming the cascade rebuilds whenever an arranged rect moves, so a load
/// that moves one must reach the cascade key; and a glyph redrawn in a new face
/// inside an unmoved rect is invisible to per-widget diffs, so the load frame
/// repaints in full.
#[test]
fn a_load_reaches_the_cascade_and_the_screen() {
    let shaper = TextShaper::with_no_fonts();
    let mut h = Harness::from_resources(
        UiResources::new(
            shaper,
            Clipboard::memory(),
            ImageRegistry::default(),
            EffectRegistry::default(),
        ),
        UVec2::new(400, 300),
    );
    h.assets()
        .load_font(INTER)
        .expect("the bundled Inter loads");
    // `i` is where a proportional and a fixed-advance face disagree most; monospace
    // resolves to Inter until the load below.
    let id = WidgetId::from_hash("label");
    let record = |ui: &mut Ui| {
        Text::new("iiiiiiii")
            .id(id)
            .style(&TextStyle {
                family: FontFamily::MONO,
                ..TextStyle::stock(ColorScheme::Dark).with_font_size(16.0)
            })
            .show(ui);
    };
    h.prime(2, record);
    let fallback = h.rect(id).expect("the label arranged");
    assert_eq!(
        h.layout_rect(id),
        Some(fallback),
        "premise: a warm frame's two rects describe one arrangement",
    );

    h.assets()
        .load_font(MONO)
        .expect("the bundled JetBrains Mono loads");
    let report = h.frame(record);
    let resolved = h.rect(id).expect("the label arranged");
    assert!(
        resolved.size.w > fallback.size.w,
        "the run must re-measure in the face that just arrived: \
         {} wide before, {} after",
        fallback.size.w,
        resolved.size.w,
    );
    assert_eq!(
        h.layout_rect(id),
        Some(resolved),
        "the cascade skipped a load that moved an arranged rect, so the \
         response geometry and the layout disagree",
    );
    assert_eq!(
        report.paint,
        FramePaint::Full,
        "a load repaints every glyph it may have changed",
    );
}

/// A recorded text shape keys its family in its shaper's table, so two windows over one shaper,
/// meeting two families in opposite orders, name each by the one key the shaper mints for it.
#[test]
fn every_window_keys_a_family_in_its_shapers_table() {
    let shaper = TextShaper::new();
    let window = || {
        Harness::from_resources(
            UiResources::new(
                shaper.clone(),
                Clipboard::memory(),
                ImageRegistry::default(),
                EffectRegistry::default(),
            ),
            SURFACE,
        )
    };
    let alpha = FontFamily::named("Palantir Alpha").unwrap();
    let beta = FontFamily::named("Palantir Beta").unwrap();
    let ids = [WidgetId::from_hash("first"), WidgetId::from_hash("second")];
    let record = |families: [FontFamily; 2]| {
        move |ui: &mut Ui| {
            for (id, family) in ids.into_iter().zip(families) {
                Text::new("a")
                    .id(id)
                    .style(&TextStyle {
                        family,
                        ..TextStyle::stock(ColorScheme::Dark)
                    })
                    .show(ui);
            }
        }
    };
    let mut first = window();
    first.frame(record([alpha, beta]));
    let mut second = window();
    second.frame(record([beta, alpha]));

    let keys = ShaperParts::of(&shaper).family_keys();
    let (alpha_key, beta_key) = (keys.key(alpha), keys.key(beta));
    assert_ne!(alpha_key, beta_key);
    for (h, want) in [
        (&first, [alpha_key, beta_key]),
        (&second, [beta_key, alpha_key]),
    ] {
        let recorded = ids.map(|id| {
            h.ui()
                .tree(Layer::Main)
                .shapes_of(h.node_for_widget_id(id))
                .find_map(|shape| match shape {
                    ShapeRecord::Text { font, .. } => Some(font.family),
                    _ => None,
                })
                .expect("a label records its text")
        });
        assert_eq!(recorded, want);
    }
}

/// A transparent label sizes its node as an opaque one does, so a fade through alpha 0 moves no
/// layout; only its ink goes.
#[test]
fn a_transparent_label_measures_as_an_opaque_one() {
    let id = WidgetId::from_hash("fading-label");
    let measure = |color| {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            Text::new("fade").id(id).color(color).show(ui);
        });
        h.layout_rect(id).unwrap().size
    };
    let opaque = measure(RgbaF32::WHITE);
    assert!(opaque.w > 0.0 && opaque.h > 0.0, "{opaque:?}");
    assert_eq!(measure(RgbaF32::TRANSPARENT), opaque);
}

/// A node's recorded text is the bytes of its own runs and its descendants': a panel holding
/// "ab" and "cde" holds 5, the run "cde" alone 3, and an id no node carries none.
#[test]
fn a_nodes_recorded_text_counts_its_subtrees_bytes() {
    let outer = WidgetId::from_hash("outer");
    let inner = WidgetId::from_hash("inner");
    let mut h = Harness::new(SURFACE);
    let _ = h.frame(|ui| {
        Panel::vstack().id(outer).show(ui, |ui| {
            Text::new("ab").show(ui);
            Text::new("cde").id(inner).show(ui);
        });
    });
    let forest = h.ui().forest();
    assert_eq!(forest.text_len_of(Plane::MAIN, outer), 5);
    assert_eq!(forest.text_len_of(Plane::MAIN, inner), 3);
    assert_eq!(
        forest.text_len_of(Plane::MAIN, WidgetId::from_hash("absent")),
        0
    );
}

/// A probe refuses a size or a leading that is no length, where a caller's arithmetic went wrong;
/// one of 0 is a length, and its run has no extent.
#[test]
fn a_probe_refuses_a_size_that_is_no_length() {
    let mut h = Harness::mono(SURFACE);
    let mut probe = |font: GlyphFont| h.ui_mut().probe_text(TextRun::new("text", font)).size();
    assert_eq!(probe(GlyphFont::new(0.0)), Size::ZERO);
    for bad in [f32::NAN, f32::INFINITY, -1.0] {
        for font in [
            GlyphFont::new(bad).with_line_height(16.0),
            GlyphFont::new(16.0).with_line_height(bad),
        ] {
            panic_probe::assert_panics_with(domain::LENGTH_RULE, || probe(font));
        }
    }
}
