//! What a scroll records while it lives, and what is swept when it goes.

use glam::{UVec2, Vec2};

use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::{BarDomain, ScrollState, ThumbTravel};
use crate::widgets::scroll::tests::support::{
    SURFACE, build, read_state, scroll_content, scroll_viewport,
};
use crate::widgets::scroll::zoom_config::ZoomConfig;
use palantir_core::internals::Ui;
use palantir_core::suite_internals::widget_id;
use palantir_core::{
    Axis, ClipMode, Configure, Drag, DragPhase, Layer, Modifiers, Recording, Size, SizeSpec,
    TranslateScale, WheelDelta, WidgetId,
};
use palantir_host::Harness;

/// The arranged scale of a drag that sees no other.
const SCALE: Option<f32> = Some(1.0);

#[test]
fn scroll_layout_records_viewport_and_content_after_arrange() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| build(ui, 200.0, 800.0));
    let id = WidgetId::from_hash("scroll");
    assert_eq!(scroll_viewport(h.ui(), id).h, 200.0);
    assert_eq!(scroll_content(h.ui(), id).h, 800.0);
    assert_eq!(
        read_state(&h).offset(),
        Vec2::ZERO,
        "no wheel input → offset stays at 0"
    );
}

#[test]
fn explicit_no_clip_overrides_scroll_default() {
    let mut h = Harness::mono(UVec2::new(400, 300));
    let unclipped_id = WidgetId::from_hash("unclipped-scroll");
    let clipped_id = WidgetId::from_hash("default-scroll");
    h.frame(|ui| {
        Scroll::vertical()
            .id(unclipped_id)
            .clip(ClipMode::None)
            .size((100.0, 80.0))
            .show(ui, |_| {});
        Scroll::vertical()
            .id(clipped_id)
            .size((100.0, 80.0))
            .show(ui, |_| {});
    });

    let clip_for = |id: WidgetId| {
        let viewport = h
            .node_of(id.with("viewport"))
            .expect("scroll viewport node");
        h.ui().tree(viewport.plane.layer).records.attrs()[viewport.node.idx()].clip_mode()
    };
    assert_eq!(clip_for(unclipped_id), ClipMode::None);
    assert_eq!(clip_for(clipped_id), ClipMode::Rect);
}

#[test]
fn state_is_swept_when_scroll_disappears() {
    let mut h = Harness::mono(SURFACE);
    let id = WidgetId::from_hash("scroll");
    let build = |ui: &mut Ui| {
        Scroll::both()
            .id(id)
            .zoom_config(ZoomConfig::default())
            .size(100.0)
            .show(ui, |_| {});
    };

    h.frame(build);
    assert!(
        h.ui().state::<ScrollState>(id).is_some(),
        "the scroll stored its row"
    );
    h.ui_mut().with_state::<ScrollState, _>(id, |_, state| {
        state.set_zoom(2.0);
        state.set_offset(Vec2::new(12.0, 34.0));
    });

    h.frame(|_| {});
    assert!(h.ui().state::<ScrollState>(id).is_none());

    h.frame(build);
    let state = h.ui().state::<ScrollState>(id).unwrap();
    assert_eq!(state.offset(), Vec2::ZERO);
    assert_eq!(state.zoom(), 1.0);
    assert!(state.drag_anchor_is_none());
}

/// A step of a drag `travel` px down.
fn step(phase: DragPhase, travel: f32) -> Drag {
    Drag {
        phase,
        travel: Vec2::new(0.0, travel),
        at: Vec2::ZERO,
        local: Vec2::ZERO,
        over: None,
        mods: Modifiers::default(),
    }
}

/// A thumb drag composes cumulative delta against the offset the press captured;
/// `ScrollbarsDef::thumb` goes `None` if content fits or the track collapses mid-press, and the
/// anchor must not outlive it.
#[test]
fn thumb_drag_anchor_dies_with_its_geometry() {
    let geometry = Some(ThumbTravel {
        factor: 2.0,
        domain: BarDomain::new(100.0),
    });
    let mut state = ScrollState::default();
    state.set_offset(Vec2::new(0.0, 10.0));

    state.apply_thumb_drag(Axis::Y, step(DragPhase::Started, 0.0), geometry, SCALE);
    state.apply_thumb_drag(Axis::Y, step(DragPhase::Moved, 5.0), geometry, SCALE);
    assert_eq!(state.offset().y, 20.0);
    assert!(!state.drag_anchor_is_none(), "the press is still held");

    state.apply_thumb_drag(Axis::Y, step(DragPhase::Moved, 40.0), None, SCALE);
    assert_eq!(state.offset().y, 20.0, "no geometry, no movement");
    assert!(
        state.drag_anchor_is_none(),
        "the anchor must not outlive the geometry it composes against",
    );

    // Geometry returns under the same press: a surviving anchor would jump 10 + 60 * 2 = 130, clamped to 100.
    state.apply_thumb_drag(Axis::Y, step(DragPhase::Moved, 60.0), geometry, SCALE);
    assert_eq!(state.offset().y, 20.0, "a dead anchor must not resume");

    // A fresh press re-anchors against the current offset: 20 + 3 * 2 = 26.
    state.apply_thumb_drag(Axis::Y, step(DragPhase::Started, 0.0), geometry, SCALE);
    state.apply_thumb_drag(Axis::Y, step(DragPhase::Moved, 3.0), geometry, SCALE);
    assert_eq!(state.offset().y, 26.0);

    // The release is a step of its own, and lets go: 20 + 4 * 2 = 28.
    state.apply_thumb_drag(Axis::Y, step(DragPhase::Stopped, 4.0), geometry, SCALE);
    assert_eq!(state.offset().y, 28.0);
    assert!(state.drag_anchor_is_none());
}

/// `PlaneLayout::scroll_content`: V/H scrolls sum along the panned axis and max across, XY maxes
/// per axis; an empty scroll records zero.
#[test]
fn scroll_records_content_extent() {
    #[derive(Debug)]
    enum Axis {
        V,
        H,
        XY,
        Empty,
    }
    let cases: &[(&str, Axis, &str, Size)] = &[
        (
            "v_axis_sum_main_max_cross",
            Axis::V,
            "scroll",
            Size::new(180.0, 92.0),
        ),
        (
            "h_axis_sum_main_max_cross",
            Axis::H,
            "scroll",
            Size::new(128.0, 40.0),
        ),
        (
            "xy_max_per_axis",
            Axis::XY,
            "scroll",
            Size::new(300.0, 250.0),
        ),
        ("empty_records_zero", Axis::Empty, "empty", Size::ZERO),
    ];
    for (label, axis, scroll_key, expected) in cases {
        let surface = match axis {
            Axis::V | Axis::Empty => UVec2::new(400, 600),
            Axis::H => UVec2::new(800, 200),
            Axis::XY => UVec2::new(400, 400),
        };
        let mut h = Harness::mono(surface);
        let scroll_node = h.frame_value(|ui| {
            Panel::hstack()
                .auto_id()
                .size(SizeSpec::FILL)
                .show(ui, |ui| match axis {
                    Axis::V => Scroll::vertical()
                        .id(WidgetId::from_hash("scroll"))
                        .size(200.0)
                        .gap(4.0)
                        .show(ui, |ui| {
                            for i in 0..3u32 {
                                Block::new()
                                    .id(WidgetId::from_hash(("row", i)))
                                    .size((180.0, 28.0))
                                    .show(ui);
                            }
                        })
                        .response
                        .node(ui),
                    Axis::H => Scroll::horizontal()
                        .id(WidgetId::from_hash("scroll"))
                        .size((200.0, 60.0))
                        .gap(8.0)
                        .show(ui, |ui| {
                            for i in 0..2u32 {
                                Block::new()
                                    .id(WidgetId::from_hash(("col", i)))
                                    .size((60.0, 40.0))
                                    .show(ui);
                            }
                        })
                        .response
                        .node(ui),
                    Axis::XY => Scroll::both()
                        .id(WidgetId::from_hash("scroll"))
                        .size(100.0)
                        .show(ui, |ui| {
                            Block::new()
                                .id(WidgetId::from_hash("wide"))
                                .size((300.0, 60.0))
                                .show(ui);
                            Block::new()
                                .id(WidgetId::from_hash("tall"))
                                .size((80.0, 250.0))
                                .show(ui);
                        })
                        .response
                        .node(ui),
                    Axis::Empty => Scroll::vertical()
                        .id(WidgetId::from_hash("empty"))
                        .size(100.0)
                        .show(ui, |_| {})
                        .response
                        .node(ui),
                })
                .inner
        });
        let scroll_id = WidgetId::from_hash(scroll_key);
        assert_eq!(
            scroll_content(h.ui(), scroll_id),
            *expected,
            "case: {label} content"
        );
        let rect = h.ui().arranged_rect(Layer::Main, scroll_node);
        let want_view = match axis {
            Axis::V => (200.0, 200.0),
            Axis::H => (200.0, 60.0),
            Axis::XY | Axis::Empty => (100.0, 100.0),
        };
        assert_eq!(
            (rect.size.w, rect.size.h),
            want_view,
            "case: {label} viewport"
        );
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
                    .id(WidgetId::from_hash("scroll"))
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
    let scroll_id = WidgetId::from_hash("scroll");
    let after_first = scroll_content(h.ui(), scroll_id);
    let viewport_first = scroll_viewport(h.ui(), scroll_id);
    assert_eq!(after_first.h, 92.0);

    h.frames_mut().layout_mut().forget_last_run();
    h.frame(build);
    let after_second = scroll_content(h.ui(), scroll_id);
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
    assert_eq!(scroll_viewport(h.ui(), scroll_id), viewport_first);
}

/// A scroll-offset change must bust the cascade skip through the subtree hash.
#[test]
fn cascade_skip_busts_on_scroll_offset_change() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| build(ui, 200.0, 800.0));
    assert!(
        h.frames().cascade().counters.ran(),
        "first frame runs the cascade"
    );

    h.frame(|ui| build(ui, 200.0, 800.0));
    assert!(
        !h.frames().cascade().counters.ran(),
        "unchanged scroll frame skips the cascade"
    );

    h.scroll(
        Vec2::new(50.0, 50.0),
        WheelDelta::pixels(Vec2::new(0.0, 50.0)),
    );
    h.frame(|ui| build(ui, 200.0, 800.0));
    assert_eq!(read_state(&h).offset().y, 50.0, "offset advanced");
    assert!(
        h.frames().cascade().counters.ran(),
        "scroll offset change must re-run the cascade (it moves the arranged rects)",
    );
}

/// A thumb drag starting inside a `content_margin` leading band must move the thumb on the first
/// tracked pixel: the bar domain is `[0, max_off]` but the offset runs negative there, so anchor
/// in the bar domain.
#[test]
fn thumb_drag_anchors_in_the_bar_domain_not_the_offset_domain() {
    let geometry = Some(ThumbTravel {
        factor: 2.0,
        domain: BarDomain::new(100.0),
    });
    let mut state = ScrollState::default();
    state.set_offset(Vec2::new(0.0, -30.0));

    state.apply_thumb_drag(Axis::Y, step(DragPhase::Started, 0.0), geometry, SCALE);
    // One pixel of thumb travel buys `factor` px of offset from the clamped anchor 0, not from -30.
    state.apply_thumb_drag(Axis::Y, step(DragPhase::Moved, 1.0), geometry, SCALE);
    assert_eq!(
        state.offset().y,
        2.0,
        "the first tracked pixel must move the thumb, not repay the band",
    );
}

/// The pan is the transform of a scroll's descendants, so an authored one has no place.
#[test]
#[should_panic(expected = "a `Scroll` owns its descendants' transform")]
fn a_scroll_refuses_an_authored_transform() {
    Harness::mono(UVec2::new(100, 100)).frame(|ui| {
        Scroll::vertical()
            .transform(TranslateScale::from_scale(2.0))
            .show(ui, |_| {});
    });
}

/// The builder sets no clip the caller did not: `show` lays the rect clip under the caller's.
#[test]
fn a_new_scroll_has_no_authored_clip() {
    let mut scroll = Scroll::both();
    assert_eq!(scroll.configure().authored().clip(), None);
}
