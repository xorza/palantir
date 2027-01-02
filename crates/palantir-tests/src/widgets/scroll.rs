//! What a scroll keeps in the engine's caches: its measured content, its cascade and its draw list.

use glam::{UVec2, Vec2};
use palantir_core::internals::{Ui, widget_id};
use palantir_core::{
    Chrome, ClipMode, Configure, RgbaF32, Size, Sizing, TextShaper, WheelDelta, WidgetId,
};
use palantir_host::{Harness, HarnessDepth};
use palantir_widgets::{Block, Panel, Scroll};

const SURFACE: UVec2 = UVec2::new(400, 600);

const SCROLL: WidgetId = WidgetId::named("scroll");

/// A vertical scroll 200 high over 800 of content.
fn build(ui: &mut Ui) {
    Panel::vstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |ui| {
            Scroll::vertical().id(SCROLL).size(200.0).show(ui, |ui| {
                let content = Block::new().id(WidgetId::from_hash("content"));
                content.size((200.0, 800.0)).show(ui);
            });
        });
}

fn content(h: &Harness) -> Size {
    h.ui()
        .scroll_content(SCROLL.with("viewport"))
        .expect("the scroll is laid out")
}

fn viewport(h: &Harness) -> Size {
    h.layout_rect(SCROLL.with("viewport"))
        .expect("the scroll is laid out")
        .size
}

/// A scroll with rounded chrome clips to its rect where its caller names no clip, and to nothing or
/// to the corners where its caller says so.
#[test]
fn a_scroll_clips_to_its_rect_unless_told() {
    let viewport = SCROLL.with("viewport");
    for (authored, want) in [
        (None, ClipMode::Rect),
        (Some(ClipMode::None), ClipMode::None),
        (Some(ClipMode::Rounded), ClipMode::Rounded),
    ] {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            let chrome = Chrome::rounded(RgbaF32::WHITE, 6.0);
            let mut scroll = Scroll::vertical().id(SCROLL).size(100.0).chrome(chrome);
            if let Some(clip) = authored {
                scroll = scroll.clip(clip);
            }
            scroll.show(ui, |_| {});
        });
        let at = h.node_of(viewport).expect("recorded");
        let tree = h.ui().tree(at.plane.layer);
        let clip = tree.cur.nodes.attrs()[at.node.idx()].clip_mode();
        assert_eq!(clip, want, "{authored:?}");
    }
}

#[test]
fn scroll_content_is_restored_on_measure_cache_hit() {
    let surface = UVec2::new(400, 600);
    let build = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::vertical()
                    .id(SCROLL)
                    .size(200.0)
                    .gap(4.0)
                    .show(ui, |ui| {
                        for i in 0..3u32 {
                            Block::new()
                                .id(WidgetId::from_hash(("row", i)))
                                .size((180.0, 28.0))
                                .show(ui);
                        }
                    });
            });
    };

    let mut h = Harness::mono(surface);
    // Two frames: the first has no box to read overflow from so the viewport claims its wheel
    // axis; the second drops it, which misses the measure cache.
    h.frame(build);
    h.frame(build);
    let after_first = content(&h);
    let viewport_first = viewport(&h);
    assert_eq!(after_first.h, 92.0);

    h.frames_mut().layout_mut().forget_last_run();
    h.frame(build);
    let after_second = content(&h);
    assert!(
        h.frames()
            .layout()
            .cache_hits()
            .contains(&widget_id::VIEWPORT),
        "warm frame must restore scroll content from an ancestor cache hit"
    );
    assert_eq!(
        after_second, after_first,
        "scroll content survives a measure-cache hit",
    );
    assert_eq!(viewport(&h), viewport_first);
}

/// A scroll-offset change must bust the cascade skip through the subtree hash.
#[test]
fn cascade_skip_busts_on_scroll_offset_change() {
    let mut h = Harness::mono(SURFACE);
    h.frame(build);
    assert!(
        h.frames().cascade().counters.ran(),
        "first frame runs the cascade"
    );

    h.frame(build);
    assert!(
        !h.frames().cascade().counters.ran(),
        "unchanged scroll frame skips the cascade"
    );

    h.scroll(
        Vec2::new(50.0, 50.0),
        WheelDelta::pixels(Vec2::new(0.0, 50.0)),
    );
    h.frame(build);
    assert_eq!(Scroll::offset(h.ui(), SCROLL).y, 50.0, "offset advanced");
    assert!(
        h.frames().cascade().counters.ran(),
        "scroll offset change must re-run the cascade (it moves the arranged rects)",
    );
}

/// Compose `build`'s first frame, then a still second one through the caches the first filled: both
/// draw lists hold quads and clips, and are one.
fn assert_composes_alike(surface: UVec2, build: impl Fn(&mut Ui)) {
    let mut h = Harness::builder(surface)
        .shaper(TextShaper::mono())
        .depth(HarnessDepth::Compose)
        .build();
    let drawn = |h: &Harness| {
        let buffer = h.render_buffer();
        assert!(!buffer.quads.instance().is_empty(), "a scroll draws quads");
        format!("{:?} {:?}", buffer.quads, buffer.runs)
    };
    h.frame(&build);
    let first = drawn(&h);
    h.frame(&build);
    // A still frame builds nothing of its own.
    h.paint_full();
    assert_eq!(drawn(&h), first);
}

/// Repro for the "PopClip without matching PushClip" panic: encode + compose twice (cold, warm
/// caches) with a Scroll emitting bar shapes.
#[test]
fn scroll_with_bars_composes_through_warm_cache() {
    let surface = UVec2::new(400, 300);
    let build = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::vertical().id(SCROLL).size(200.0).show(ui, |ui| {
                    for i in 0..30u32 {
                        Block::new()
                            .id(WidgetId::from_hash(("row", i)))
                            .size((180.0, 28.0))
                            .show(ui);
                    }
                });
            });
    };
    assert_composes_alike(surface, build);
}

/// Showcase-style nested scroll cards: the deeper clip-stack walk with warm caches keeps the
/// paint stream balanced.
#[test]
fn nested_clipped_scrolls_compose_through_warm_cache() {
    let surface = UVec2::new(800, 600);
    let build = |ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .gap(12.0)
            .size(Sizing::FILL)
            .show(ui, |ui| {
                for tag in ["v", "h", "xy"] {
                    Panel::vstack()
                        .id(WidgetId::from_hash(("card", tag)))
                        .padding(8.0)
                        .size(Sizing::FILL)
                        .chrome(Chrome::new(RgbaF32::srgb(0.16, 0.20, 0.28)))
                        .clip(ClipMode::Rect)
                        .show(ui, |ui| {
                            let id = WidgetId::from_hash(("scroll", tag));
                            let items = |ui: &mut Ui| {
                                for i in 0..40u32 {
                                    Block::new()
                                        .id(WidgetId::from_hash((tag, "item", i)))
                                        .size((120.0, 28.0))
                                        .show(ui);
                                }
                            };
                            match tag {
                                "v" => Scroll::vertical().id(id).size(Sizing::FILL).show(ui, items),
                                "h" => Scroll::horizontal()
                                    .id(id)
                                    .size(Sizing::FILL)
                                    .show(ui, items),
                                _ => Scroll::both().id(id).size(Sizing::FILL).show(ui, items),
                            };
                        });
                }
            });
    };
    assert_composes_alike(surface, build);
}
