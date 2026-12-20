//! When a bar exists at all, and what retires it.

use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::scene::layer::Layer;
use crate::ui::Ui;
use crate::ui::frame_report::FrameProcessing;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::scroll::tests::bars::support::{record_two_frames, theme, thumb_rects};
use crate::widgets::scroll::tests::support::{fixed_block, scroll_viewport};
use glam::UVec2;
use glam::Vec2;

#[test]
fn hidden_scroll_skips_bar_ids_and_cold_relayout_but_keeps_pan_and_zoom() {
    let surface = UVec2::new(400, 400);
    let outer_id = WidgetId::from_hash("hidden-scroll");
    let scroll_id = outer_id.with("viewport");
    let build = |ui: &mut Ui| {
        Scroll::both()
            .id(outer_id)
            .hidden_bars()
            .zoomable()
            .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
            .show(ui, |ui| {
                fixed_block(ui, WidgetId::from_hash("hidden-content"), 400.0, 400.0);
            });
    };

    let mut h = Harness::mono(surface);
    assert_eq!(
        h.frame_recorded(build).processing,
        FrameProcessing::SingleLayout,
        "hidden cold mount must not settle bar visibility"
    );

    let tree = h.ui().tree(Layer::Main);
    for tag in ["bars", "vtrack", "htrack", "vthumb", "hthumb"] {
        assert!(
            !tree
                .records
                .widget_id()
                .iter()
                .any(|widget_id| *widget_id == scroll_id.with(tag)),
            "hidden scroll recorded bar id {tag}",
        );
    }

    h.scroll_pixels(Vec2::new(50.0, 50.0), Vec2::new(40.0, 60.0));
    h.on_input(InputEvent::Pinch(ZoomFactor::new(1.5).unwrap()));
    h.frame(build);
    let state = *h.state::<ScrollState>(outer_id).unwrap();
    assert_eq!(scroll_viewport(h.ui(), outer_id), Size::new(200.0, 200.0));
    assert_eq!(state.zoom(), 1.5);
    assert_eq!(
        state.offset(),
        Vec2::new(65.0, 85.0),
        "pivot adds (25, 25), then wheel pan adds (40, 60)",
    );
}

#[test]
fn vertical_overflow_emits_thumb_shape_after_settle() {
    let ui = record_two_frames(UVec2::new(400, 600), |ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::vertical()
                    .id(WidgetId::from_hash("scroll"))
                    .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("tall"), 180.0, 800.0);
                    });
            });
    });
    assert_eq!(
        thumb_rects(ui.ui(), "scroll"),
        [Rect::new(
            200.0 - theme().thickness,
            0.0,
            theme().thickness,
            50.0
        )],
    );
}

/// Content that stops overflowing retires its bar though the overlay's hash and slot are
/// unchanged (showcase symptom: a scrollbar surviving a page switch). Raw rects expose a stale
/// bar; `thumb_rects` filters collapsed ones.
#[test]
fn content_that_stops_overflowing_retires_its_bar() {
    let build = |tall: bool| {
        move |ui: &mut Ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .size((Sizing::fixed(400.0), Sizing::fixed(300.0)))
                .show(ui, |ui| {
                    Scroll::vertical()
                        .id(WidgetId::from_hash("scroll"))
                        .size(SizeSpec::FILL)
                        .overlay_bars()
                        .show(ui, |ui| {
                            Block::new()
                                .id(WidgetId::from_hash("body"))
                                .size((
                                    Sizing::FILL,
                                    Sizing::fixed(if tall { 900.0 } else { 50.0 }),
                                ))
                                .show(ui);
                        });
                });
        }
    };
    let surface = UVec2::new(400, 300);
    let mut h = Harness::mono(surface);
    h.prime(2, build(true));
    assert_eq!(
        thumb_rects(h.ui(), "scroll").len(),
        1,
        "900px of content in a 300px viewport must show a thumb",
    );

    h.frame(build(false));
    for (tag, rect) in raw_bar_rects(h.ui(), "scroll") {
        assert_eq!(
            rect.size,
            Size::ZERO,
            "{tag} must collapse once the content fits, got {rect:?}",
        );
    }

    h.frame(build(true));
    assert_eq!(
        thumb_rects(h.ui(), "scroll").len(),
        1,
        "the thumb must return when the content overflows again",
    );
}

#[test]
fn no_bar_when_content_fits_viewport() {
    let ui = record_two_frames(UVec2::new(400, 400), |ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::vertical()
                    .id(WidgetId::from_hash("scroll"))
                    .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("short"), 180.0, 50.0);
                    });
            });
    });
    assert!(
        thumb_rects(ui.ui(), "scroll").is_empty(),
        "non-overflowing content should show no thumb"
    );
}

#[test]
fn both_axes_overflow_emits_two_thumbs() {
    let ui = record_two_frames(UVec2::new(400, 400), |ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::both()
                    .id(WidgetId::from_hash("scroll"))
                    .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("big"), 800.0, 800.0);
                    });
            });
    });
    assert_eq!(
        thumb_rects(ui.ui(), "scroll").len(),
        2,
        "ScrollXY with overflow on both axes should emit two thumbs"
    );
}

/// `Scroll::both` with both axes overflowing must not overlap its bars at the bottom-right corner.
#[test]
fn both_axes_bars_dont_overlap_at_corner() {
    let ui = record_two_frames(UVec2::new(400, 400), |ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::both()
                    .id(WidgetId::from_hash("scroll"))
                    .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("big"), 800.0, 800.0);
                    });
            });
    });
    let theme = theme();
    let inner = 200.0 - theme.thickness - theme.gap;
    let outer_far = 200.0 - theme.thickness;
    let overlays = thumb_rects(ui.ui(), "scroll");
    assert_eq!(overlays.len(), 2, "expected V + H thumbs");
    let v = overlays
        .iter()
        .find(|r| r.min.x == outer_far)
        .expect("V bar at right edge");
    let h = overlays
        .iter()
        .find(|r| r.min.y == outer_far)
        .expect("H bar at bottom edge");
    assert_eq!(inner, 188.0);
    assert_eq!(*v, Rect::new(outer_far, 0.0, theme.thickness, 44.0));
    assert_eq!(*h, Rect::new(0.0, outer_far, 44.0, theme.thickness));
}

fn raw_bar_rects(ui: &Ui, scroll_key: &str) -> Vec<(&'static str, Rect)> {
    let layout = ui.plane_layout(Layer::Main);
    let scroll_id = WidgetId::from_hash(scroll_key).with("viewport");
    let mut out = Vec::new();
    for tag in ["vtrack", "vthumb", "htrack", "hthumb"] {
        if let Some(bar) = ui.cascade().endpoint(scroll_id.with(tag)) {
            out.push((tag, layout.rect[bar.node.idx()]));
        }
    }
    out
}
