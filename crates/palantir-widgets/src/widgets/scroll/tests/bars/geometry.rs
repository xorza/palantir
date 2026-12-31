//! Thumb size and offset against hand-computed cases, and what a traveling
//! thumb keeps.

use glam::UVec2;
use glam::Vec2;

use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::bars::BarMode;
use crate::widgets::scroll::pan_axes::PanAxes;
use crate::widgets::scroll::scrollbars_def::{BarGeometry, ScrollbarsDef};
use crate::widgets::scroll::tests::bars::support::{boxed, theme, thumb_rects};
use crate::widgets::scroll::zoom_config::ZoomConfig;
use palantir_core::internals::Ui;
use palantir_core::{Axis, Configure, Rect, Size, SizeSpec, Sizing, Spacing, WheelDelta, WidgetId};
use palantir_host::Harness;

fn vertical_def(offset: f32) -> ScrollbarsDef {
    ScrollbarsDef {
        offset: Vec2::new(0.0, offset),
        zoom: 1.0,
        axes: PanAxes::Vertical,
        reserve: Spacing::ZERO,
        padding: Spacing::ZERO,
        inset: Spacing::ZERO,
        bar_thickness: 8.0,
        min_thumb: theme().min_thumb,
    }
}

/// `ScrollbarsDef::thumb` is `None` when content fits or the viewport is zero; sizes quantize
/// against the integer track `max(floor(viewport), 1)`:
/// `thumb_size = clamp(round(max(viewport² / content, min_thumb)), 1, track)`,
/// `thumb_offset = round(clamp(offset / (content - viewport), 0, 1) * (track - thumb_size))`.
#[test]
fn thumb_size_and_offset_cases() {
    #[derive(Debug)]
    struct Want {
        thumb_size: Option<f32>,
        thumb_offset: Option<f32>,
    }
    type Case = (&'static str, f32, f32, f32, Option<Want>);
    let cases: &[Case] = &[
        (
            // 200² / 800 = 50: above the 24 px floor, under the viewport.
            "ratio_above_floor",
            200.0,
            800.0,
            0.0,
            Some(Want {
                thumb_size: Some(50.0),
                thumb_offset: Some(0.0),
            }),
        ),
        (
            "midpoint_offset_rides_linearly",
            200.0,
            800.0,
            300.0,
            Some(Want {
                thumb_size: Some(50.0),
                thumb_offset: Some(75.0),
            }),
        ),
        (
            "max_offset_sits_at_track_end",
            200.0,
            800.0,
            600.0,
            Some(Want {
                thumb_size: Some(50.0),
                thumb_offset: Some(200.0 - 50.0),
            }),
        ),
        (
            // 100² / 10000 = 1 px, floored up to the theme minimum.
            "clamped_up_to_min_thumb",
            100.0,
            10_000.0,
            0.0,
            Some(Want {
                thumb_size: Some(24.0),
                thumb_offset: None,
            }),
        ),
        (
            // A viewport shorter than `min_thumb`: the viewport cap wins.
            "clamped_down_to_viewport_when_min_exceeds_it",
            10.0,
            200.0,
            0.0,
            Some(Want {
                thumb_size: Some(10.0),
                thumb_offset: None,
            }),
        ),
        (
            // A track under one logical pixel draws a 1 px thumb with no travel.
            "sub_pixel_track_pins_the_thumb_at_zero",
            0.5,
            800.0,
            0.0,
            Some(Want {
                thumb_size: Some(1.0),
                thumb_offset: Some(0.0),
            }),
        ),
        (
            // Far end of the 799.5 px range: zero travel gives offset zero, not negative.
            "sub_pixel_track_holds_at_zero_at_full_offset",
            0.5,
            800.0,
            799.5,
            Some(Want {
                thumb_size: Some(1.0),
                thumb_offset: Some(0.0),
            }),
        ),
        ("none_when_content_equals_viewport", 200.0, 200.0, 0.0, None),
        (
            "none_when_content_smaller_than_viewport",
            200.0,
            100.0,
            0.0,
            None,
        ),
        ("none_when_viewport_zero", 0.0, 800.0, 0.0, None),
    ];
    for (label, viewport, content, offset, want) in cases {
        let got = vertical_def(*offset).thumb(
            Axis::Y,
            Size::new(100.0, *viewport),
            Size::new(0.0, *content),
        );
        match (want, got) {
            (None, None) => {}
            (Some(want), Some(g)) => {
                assert_eq!((g.view, g.length), (*viewport, *viewport), "case: {label}");
                assert_eq!(g.max_offset, content - viewport, "case: {label} max_offset");
                if let Some(s) = want.thumb_size {
                    assert_eq!(g.thumb_size, s, "case: {label} thumb_size");
                }
                if let Some(o) = want.thumb_offset {
                    assert_eq!(g.thumb_offset, o, "case: {label} thumb_offset");
                }
            }
            (want, got) => panic!(
                "case: {label} mismatch: want={:?}, got={:?}",
                want.is_some(),
                got.is_some()
            ),
        }
    }
}

/// The def adds gutter and padding (deflating the viewport), zoom, and no bar on an unpanned axis.
#[test]
fn the_def_deflates_scales_and_skips_axes_it_does_not_pan() {
    let outer = Size::new(300.0, 200.0);
    let def = ScrollbarsDef {
        reserve: Spacing::new(0.0, 0.0, 10.0, 12.0),
        padding: Spacing::new(4.0, 6.0, 8.0, 2.0),
        ..vertical_def(0.0)
    };
    // Across: 300 - (0 + 10) - (4 + 8) = 278. Down: 200 - (0 + 12) - (6 + 2) = 180.
    assert_eq!(def.viewport(outer), Size::new(278.0, 180.0));
    assert_eq!(def.viewport(Size::new(10.0, 10.0)), Size::ZERO);

    // A 180 track over 720 of content: 180² / 720 = 45, over a 540 range.
    let content = Size::new(1000.0, 720.0);
    let thumb = def
        .thumb(Axis::Y, outer, content)
        .expect("720 overflows 180");
    assert_eq!(
        (
            thumb.start,
            thumb.length,
            thumb.thumb_size,
            thumb.max_offset
        ),
        (6.0, 180.0, 45.0, 540.0)
    );
    // Zoom 0.5 halves the content to 360: 180² / 360 = 90, over a 180 range.
    let zoomed = ScrollbarsDef { zoom: 0.5, ..def }
        .thumb(Axis::Y, outer, content)
        .expect("360 overflows 180");
    assert_eq!((zoomed.thumb_size, zoomed.max_offset), (90.0, 180.0));
    assert_ne!(zoomed, thumb);

    // 1000 overflows the 278 across, but a vertical viewport has no horizontal bar; panning
    // both: 278² / 1000 = 77.28 → 77.
    assert_eq!(def.thumb(Axis::X, outer, content), None);
    let both = ScrollbarsDef {
        axes: PanAxes::Both,
        ..def
    };
    let across = both
        .thumb(Axis::X, outer, content)
        .expect("1000 overflows 278");
    assert_eq!(
        (across.start, across.length, across.thumb_size),
        (4.0, 278.0, 77.0)
    );
}

/// Where both bars show, each track ends where the other bar begins; what the gutter and the far
/// padding already keep clear of it is not taken twice. An 8 px bar over a 200 px box of 800 px
/// content: with nothing kept clear the track is 200 − 8 = 192 and its thumb 200 / 800 · 192 = 48;
/// a far padding of 5 leaves 3 to give, 195 − 3 = 192; a gutter of 12 none, 188. The other bar gone,
/// as content fits across, the track takes the view back.
#[test]
fn two_overlay_bars_leave_the_corner_between_them() {
    let content = Size::new(800.0, 800.0);
    let outer = Size::new(200.0, 200.0);
    let both = ScrollbarsDef {
        axes: PanAxes::Both,
        ..vertical_def(0.0)
    };
    let far = |edge| Spacing::new(0.0, 0.0, edge, edge);
    let cases = [
        ("bare", both, content, (200.0, 192.0)),
        (
            "padded",
            ScrollbarsDef {
                padding: far(5.0),
                ..both
            },
            content,
            (195.0, 192.0),
        ),
        (
            "gutter",
            ScrollbarsDef {
                reserve: far(12.0),
                ..both
            },
            content,
            (188.0, 188.0),
        ),
        ("one bar", both, Size::new(200.0, 800.0), (200.0, 200.0)),
    ];
    for (label, def, content, want) in cases {
        let bar = def.thumb(Axis::Y, outer, content).expect(label);
        assert_eq!((bar.view, bar.length), want, "{label}");
        assert_eq!(bar.start, 0.0, "{label}");
    }
    for axis in [Axis::X, Axis::Y] {
        let bar = both.thumb(axis, outer, content).unwrap();
        assert_eq!((bar.thumb_size, bar.travel), (48.0, 144.0), "{axis:?}");
        assert_eq!(
            bar.max_offset, 600.0,
            "{axis:?}: the view's, not the track's"
        );
    }
}

/// What floats over the scroll shortens the track and moves it clear, and changes nothing the bar is
/// a share of. A 200 px box under a 60 px bar, over 60 of its room and 540 of content: the track
/// runs from 60 for 140, its thumb is 140 / 540 · 140 = 36.3 → 36, and the offset still ends at
/// 600 − 200 = 400, as it would in a box of 140 over the 540 alone. A covered view has no bar.
#[test]
fn a_track_keeps_clear_of_the_inset() {
    let content = Size::new(200.0, 600.0);
    let outer = Size::new(200.0, 200.0);
    let under = |top| ScrollbarsDef {
        inset: Spacing::new(0.0, top, 0.0, 0.0),
        ..vertical_def(0.0)
    };
    let bar = under(60.0).thumb(Axis::Y, outer, content).unwrap();
    assert_eq!((bar.start, bar.length, bar.view), (60.0, 140.0, 140.0));
    assert_eq!((bar.thumb_size, bar.max_offset), (36.0, 400.0));
    let alone = vertical_def(0.0)
        .thumb(Axis::Y, Size::new(200.0, 140.0), Size::new(200.0, 540.0))
        .unwrap();
    assert_eq!(
        (alone.start, bar),
        (
            0.0,
            BarGeometry {
                start: 60.0,
                ..alone
            }
        )
    );
    assert_eq!(under(200.0).thumb(Axis::Y, outer, content), None);
}

/// A track runs along the viewport, inside the scroll's padding: 16 px around in a 200 px box
/// gives one from 16, 168 long. At the far corner the two thumbs of overlay bars do not meet, with
/// padding or without.
#[test]
fn overlay_tracks_start_at_the_padding_and_never_cross() {
    let scroll = WidgetId::from_hash("scroll");
    for (padding, start, length) in [(16.0, 16.0, 168.0), (0.0, 0.0, 200.0 - theme().thickness)] {
        let build = |ui: &mut Ui| {
            let scroll = Scroll::both().bar_mode(BarMode::Overlay).padding(padding);
            boxed(ui, scroll, Size::new(800.0, 800.0));
        };
        let mut h = Harness::mono(UVec2::new(400, 400));
        h.prime(2, build);
        let outer = h.layout_rect(scroll).unwrap();
        let track = |tag| {
            let rect = h.layout_rect(scroll.with("viewport").with(tag)).unwrap();
            (rect.min - outer.min, rect.size)
        };
        let (vertical, v_size) = track("vtrack");
        let (horizontal, h_size) = track("htrack");
        assert_eq!((vertical.y, v_size.h), (start, length), "padding {padding}");
        assert_eq!(
            (horizontal.x, h_size.w),
            (start, length),
            "padding {padding}"
        );

        h.command(|commands| Scroll::set_offset(commands, scroll, Vec2::splat(10_000.0)));
        h.prime(2, build);
        let thumbs = thumb_rects(h.ui(), "scroll");
        assert_eq!(thumbs.len(), 2, "padding {padding}");
        assert_eq!(thumbs[0].max().y, start + length, "at the track's end");
        assert_eq!(thumbs[1].max().x, start + length, "at the track's end");
        assert!(
            !thumbs[0].intersects(thumbs[1]),
            "padding {padding}: {thumbs:?}"
        );
    }
}

/// A traveling thumb must not change length on screen: physical snapping rounds min and max
/// independently. This asserts the snapped extent.
#[test]
fn a_traveling_thumb_keeps_its_snapped_length() {
    let build = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .size((400.0, 300.0))
            .show(ui, |ui| {
                Scroll::vertical()
                    .id(WidgetId::from_hash("scroll"))
                    .size(SizeSpec::FILL)
                    .bar_mode(BarMode::Overlay)
                    .gap(12.0)
                    .show(ui, |ui| {
                        for i in 0..8 {
                            Block::new()
                                .id(WidgetId::from_hash(format!("row{i}")))
                                .size((Sizing::FILL, 90.0))
                                .show(ui);
                        }
                    });
            });
    };
    let surface = UVec2::new(400, 300);
    let mut h = Harness::mono(surface);
    h.prime(2, build);

    let snapped = |r: Rect, scale: f32| (r.max().y * scale).round() - (r.min.y * scale).round();
    let first = thumb_rects(h.ui(), "scroll")[0];
    let expected: Vec<f32> = [1.0, 2.0, 3.0].iter().map(|s| snapped(first, *s)).collect();

    let mut traveled = Vec::new();
    for _ in 0..8 {
        h.scroll(
            Vec2::new(100.0, 100.0),
            WheelDelta::pixels(Vec2::new(0.0, 37.0)),
        );
        h.frame(build);
        let r = thumb_rects(h.ui(), "scroll")[0];
        traveled.push(r.min.y);
        for (i, scale) in [1.0f32, 2.0, 3.0].iter().enumerate() {
            assert_eq!(
                snapped(r, *scale),
                expected[i],
                "thumb length changed at DPR {scale} once it moved to y={}",
                r.min.y,
            );
        }
    }
    assert!(
        traveled.windows(2).any(|w| w[0] != w[1]),
        "the thumb must actually travel for this to mean anything: {traveled:?}",
    );
}

/// Thumb extent has no offset term: scrolling moves the thumb, never resizes it. A 200² / 800 =
/// 50 px thumb travels 150 px over the 600 px range, a quarter of the offset rounded to a whole
/// pixel, half away from zero: 50, 100, 150 and 200 px give 12.5, 25, 37.5 and 50.
#[test]
fn scrolling_moves_the_thumb_without_resizing_it() {
    let build = |ui: &mut Ui| {
        boxed(ui, Scroll::vertical(), Size::new(180.0, 800.0));
    };
    let surface = UVec2::new(400, 600);
    let mut h = Harness::mono(surface);
    h.prime(2, build);
    let mut seen = Vec::new();
    for _ in 0..4 {
        h.scroll(
            Vec2::new(100.0, 100.0),
            WheelDelta::pixels(Vec2::new(0.0, 50.0)),
        );
        h.frame(build);
        let now = thumb_rects(h.ui(), "scroll");
        assert_eq!(now.len(), 1, "thumb must not vanish mid-scroll");
        seen.push((now[0].min.y, now[0].size.h));
    }
    assert_eq!(
        seen,
        [(13.0, 50.0), (25.0, 50.0), (38.0, 50.0), (50.0, 50.0)]
    );
}

/// Zooming a `Scroll::both` shrinks the thumb in proportion to the content growth.
#[test]
fn zoomed_content_shrinks_thumb_proportionally() {
    let surface = UVec2::new(400, 400);
    let mut h = Harness::mono(surface);
    let build = |ui: &mut Ui| {
        boxed(
            ui,
            Scroll::both().zoom_config(ZoomConfig::default()),
            Size::new(400.0, 400.0),
        );
    };
    h.prime(2, build);
    let scroll_id = WidgetId::from_hash("scroll");
    let z1_thumbs = thumb_rects(h.ui(), "scroll");
    assert_eq!(z1_thumbs.len(), 2, "z=1: V + H thumbs");
    let v1 = z1_thumbs
        .iter()
        .find(|r| r.size.h > r.size.w)
        .unwrap()
        .size
        .h;

    h.command(|commands| Scroll::set_zoom(commands, scroll_id, 2.0));
    h.prime(2, build);
    let z2_thumbs = thumb_rects(h.ui(), "scroll");
    assert_eq!(z2_thumbs.len(), 2, "z=2: V + H thumbs");
    let v2 = z2_thumbs
        .iter()
        .find(|r| r.size.h > r.size.w)
        .unwrap()
        .size
        .h;
    // The 200 px viewport shows half the 400 px content at zoom 1, a quarter
    // of the 800 px it zooms to at 2: the thumb halves.
    assert_eq!(v1, 88.0);
    assert_eq!(v2, v1 / 2.0, "thumb shrink under zoom");
}

/// Content that fits but for a rounding step has no bar: 3000 zoomed by 200 / 3000 is an `f32` step
/// past the view of 200. At 0.067 it is 201, with a bar that covers the 1 px.
#[test]
fn a_zoom_to_fit_leaves_no_bar() {
    let thumb = |zoom: f32| {
        let def = ScrollbarsDef {
            zoom,
            ..vertical_def(0.0)
        };
        let content = Size::new(200.0, 3000.0);
        def.thumb(Axis::Y, Size::new(200.0, 200.0), content)
    };
    assert_eq!(thumb(200.0 / 3000.0), None);
    let bar = thumb(0.067).expect("201 px over 200");
    assert_eq!(bar.max_offset, 3000.0_f32 * 0.067 - 200.0);
    assert_eq!(bar.max_offset.round(), 1.0);
}
