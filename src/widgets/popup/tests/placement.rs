//! Where the body lands: sizing, the upward flip near an edge, and cross-frame stability.

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::paint::chrome::Chrome;
use crate::scene::layer::Layer;
use crate::ui::frame_report::FrameProcessing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use crate::widgets::popup::tests::support::SURFACE;
use crate::widgets::scroll::Scroll;

/// Lower than [`SURFACE`], so a popup runs out of room below its anchor.
const LOW_SURFACE: UVec2 = UVec2::new(400, 300);

/// Popup-body sizing and anchor placement per `Sizing` mode. `Popup::show` measures against the
/// room its roomier side leaves before the shared edge-aware position. `Hug`/`Fixed` fit at the
/// raw anchor; `FILL` fills the surface across and the `400 - 30 = 370` below the anchor down,
/// so the clamp shifts it to `x = 0` and it starts at the anchor's `y`.
#[test]
fn popup_body_sizing_matches_sizing_mode() {
    let anchor = Vec2::new(20.0, 30.0);
    let cases: &[(Sizing, Sizing, Size, Vec2)] = &[
        (Sizing::HUG, Sizing::HUG, Size::new(100.0, 60.0), anchor),
        (
            Sizing::FILL,
            Sizing::FILL,
            Size::new(SURFACE.x as f32, SURFACE.y as f32 - anchor.y),
            Vec2::new(0.0, anchor.y),
        ),
        (
            Sizing::fixed(80.0),
            Sizing::fixed(40.0),
            Size::new(80.0, 40.0),
            anchor,
        ),
    ];
    for &(sw, sh, expected_size, expected_min) in cases {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("main-bg"))
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Popup::new()
                        .anchor(Anchor::at_point(anchor))
                        .id(WidgetId::from_hash("sized-popup"))
                        .padding(0.0)
                        .chrome(Chrome::NONE)
                        .size((sw, sh))
                        .show(ui, |ui| {
                            Panel::vstack()
                                .id(WidgetId::from_hash("popup-content"))
                                .size((Sizing::fixed(100.0), Sizing::fixed(60.0)))
                                .show(ui, |_| {});
                        });
                });
        });
        let body_rect = body_rect(&h, WidgetId::from_hash("sized-popup"));
        assert_eq!(
            body_rect.size, expected_size,
            "size=({:?},{:?}) → expected {:?}, got {:?}",
            sw, sh, expected_size, body_rect.size,
        );
        assert_eq!(
            body_rect.min, expected_min,
            "size=({:?},{:?}) → expected anchor {:?}, got {:?}",
            sw, sh, expected_min, body_rect.min,
        );
    }
}

/// A popup near the bottom keeps its natural 120 × 200 and flips above its anchor, to y
/// 280 − 200 = 80, in the layout and in the cascade the encoder paints from alike, and stays
/// there through input and another frame.
#[test]
fn popup_near_bottom_flips_upward_and_stays() {
    let anchor = Vec2::new(20.0, 280.0); // 20 px of room below.
    let content = Size::new(120.0, 200.0); // Body wants ~200 tall.
    let mut h = Harness::mono(LOW_SURFACE);
    let scene = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("main-bg"))
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Popup::new()
                    .anchor(Anchor::at_point(anchor))
                    .id(WidgetId::from_hash("flip-popup"))
                    .padding(0.0)
                    .chrome(Chrome::NONE)
                    .size(SizeSpec::HUG)
                    .show(ui, |ui| {
                        Panel::vstack()
                            .id(WidgetId::from_hash("flip-content"))
                            .size((Sizing::fixed(content.w), Sizing::fixed(content.h)))
                            .show(ui, |_| {});
                    });
            });
    };
    let body_id = WidgetId::from_hash("flip-popup");
    let flipped = Rect::new(20.0, 80.0, 120.0, 200.0);
    h.frame(scene);
    assert_eq!(body_rect(&h, body_id), flipped, "laid out");
    assert_eq!(h.rect(body_id).map(|r| r.min), Some(flipped.min), "painted");
    h.hover(Vec2::new(50.0, 100.0));
    h.frame(scene);
    assert_eq!(body_rect(&h, body_id), flipped, "after input");
}

/// A filling, scrolling body measures to the roomier side and lands there, clear of its anchor:
/// at y 100 of a 300 tall surface, 200 is left below and 100 above, so the body takes the 200
/// below, from the anchor down, and its 500 of content scrolls.
#[test]
fn popup_too_tall_for_both_sides_takes_the_roomier_one() {
    let anchor = Vec2::new(20.0, 100.0);
    let mut h = Harness::mono(LOW_SURFACE);
    h.frame(|ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("main-bg"))
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Popup::new()
                    .anchor(Anchor::at_point(anchor))
                    .id(WidgetId::from_hash("tall-popup"))
                    .padding(0.0)
                    .chrome(Chrome::NONE)
                    .size(SizeSpec::FILL_H)
                    .show(ui, |ui| {
                        Scroll::vertical()
                            .id(WidgetId::from_hash("tall-scroll"))
                            .size((Sizing::HUG, Sizing::fill(1.0)))
                            .show(ui, |ui| {
                                Panel::vstack()
                                    .id(WidgetId::from_hash("tall-content"))
                                    .size((Sizing::fixed(120.0), Sizing::fixed(500.0)))
                                    .show(ui, |_| {});
                            });
                    });
            });
    });
    let body_rect = body_rect(&h, WidgetId::from_hash("tall-popup"));
    // 120 of content and the vertical bar's 12 px gutter across.
    assert_eq!(body_rect, Rect::new(anchor.x, anchor.y, 132.0, 200.0));
}

/// A popup containing [`crate::Scroll`] resolves at an edge in one frame.
#[test]
fn popup_with_scroll_settles_in_one_frame() {
    // Anchor near the right edge so any body-width change between passes would drift.
    let anchor = Vec2::new(380.0, 20.0);
    let mut h = Harness::mono(SURFACE);
    let scene = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("main-bg"))
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Popup::new()
                    .anchor(Anchor::at_point(anchor))
                    .id(WidgetId::from_hash("scroll-popup"))
                    .padding(0.0)
                    .chrome(Chrome::NONE)
                    .size(SizeSpec::HUG)
                    .max_size((f32::INFINITY, 100.0))
                    .show(ui, |ui| {
                        Scroll::vertical()
                            .id(WidgetId::from_hash("popup-scroll"))
                            .size((Sizing::HUG, Sizing::fill(1.0)))
                            .show(ui, |ui| {
                                Panel::vstack()
                                    .id(WidgetId::from_hash("scroll-content"))
                                    .size((Sizing::fixed(80.0), Sizing::fixed(300.0)))
                                    .show(ui, |_| {});
                            });
                    });
            });
    };
    let body_id = WidgetId::from_hash("scroll-popup");
    let body_rect = |ui: &Ui| {
        ui.response_for(body_id)
            .rect
            .expect("popup body has a rect")
    };
    h.frame(scene);
    let first = body_rect(h.ui());
    let viewport_id = WidgetId::from_hash("popup-scroll").with("viewport");
    let viewport = h
        .ui()
        .cascade()
        .endpoint(viewport_id)
        .expect("popup scroll viewport endpoint");
    assert_eq!(viewport.plane.layer, Layer::Popup);
    assert_eq!(h.ui().scroll_content(viewport_id), Size::new(80.0, 300.0));
    // Later input frames must hit the same rect.
    for _ in 0..3 {
        h.hover(Vec2::new(50.0, 50.0));
        h.frame(scene);
        assert_eq!(
            body_rect(h.ui()),
            first,
            "popup must hold its settled position from the opening frame on",
        );
    }
}

#[test]
fn dynamic_body_size_repositions_at_every_viewport_edge_without_settling() {
    #[derive(Clone, Copy, Debug)]
    enum Edge {
        Top,
        Right,
        Bottom,
        Left,
    }

    let cases = [
        (
            Edge::Top,
            Rect::new(150.0, 70.0, 100.0, 30.0),
            Vec2::new(150.0, 30.0),
            Vec2::new(150.0, 100.0),
        ),
        (
            Edge::Right,
            Rect::new(270.0, 130.0, 30.0, 40.0),
            Vec2::new(300.0, 130.0),
            Vec2::new(110.0, 130.0),
        ),
        (
            Edge::Bottom,
            Rect::new(150.0, 230.0, 100.0, 30.0),
            Vec2::new(150.0, 260.0),
            Vec2::new(150.0, 130.0),
        ),
        (
            Edge::Left,
            Rect::new(100.0, 130.0, 30.0, 40.0),
            Vec2::new(20.0, 130.0),
            Vec2::new(130.0, 130.0),
        ),
    ];

    for (edge, anchor, small_min, large_min) in cases {
        let mut h = Harness::mono(LOW_SURFACE);
        let body_id = WidgetId::from_hash("dynamic-popup");
        let frame = |h: &mut Harness, size: Size| {
            let report = h.frame_recorded(|ui| {
                let popup = match edge {
                    Edge::Top => Popup::new().anchor(Anchor::above(anchor)),
                    Edge::Right => Popup::new().anchor(Anchor::right_of(anchor)),
                    Edge::Bottom => Popup::new().anchor(Anchor::below(anchor)),
                    Edge::Left => Popup::new().anchor(Anchor::left_of(anchor)),
                };
                popup
                    .id(body_id)
                    .padding(0.0)
                    .chrome(Chrome::default())
                    .show(ui, |ui| {
                        Panel::vstack()
                            .id(WidgetId::from_hash("dynamic-content"))
                            .size((Sizing::fixed(size.w), Sizing::fixed(size.h)))
                            .show(ui, |_| {});
                    });
            });
            assert_eq!(
                report.processing,
                FrameProcessing::SingleLayout,
                "{edge:?} must converge in one pass"
            );
            h.rect(body_id).expect("popup body arranged")
        };

        let small = frame(&mut h, Size::new(80.0, 40.0));
        assert_eq!(
            small,
            Rect {
                min: small_min,
                size: Size::new(80.0, 40.0),
            },
        );

        let large = frame(&mut h, Size::new(160.0, 100.0));
        assert_eq!(
            large,
            Rect {
                min: large_min,
                size: Size::new(160.0, 100.0),
            },
        );

        let shrunk = frame(&mut h, Size::new(80.0, 40.0));
        assert_eq!(shrunk, small, "{edge:?} shrink must reposition immediately");
    }
}

/// The arranged rect of the popup body recorded under `id`.
fn body_rect(h: &Harness, id: WidgetId) -> Rect {
    let body = h.node_of(id).expect("popup body recorded");
    assert_eq!(body.plane.layer, Layer::Popup);
    h.ui().plane_layout(Layer::Popup).rect[body.node.idx()]
}

/// An open popup stays where its first frame landed it: near the bottom edge a 200 px body in a
/// 6 px margin flips above the anchor, its margin box at `280 − (200 + 2 × 6) = 68` and its body
/// at `68 + 6 = 74`, and when it shrinks to 40 px it stays at 74 rather than dropping below the
/// anchor. Asked to sit at (50, 100), it lands again, its body at (56, 106).
#[test]
fn an_open_popup_stays_where_it_landed() {
    let id = WidgetId::from_hash("landed-popup");
    let scene = |anchor: Vec2, height: f32| {
        move |ui: &mut Ui| {
            Popup::new()
                .anchor(Anchor::at_point(anchor))
                .id(id)
                .padding(0.0)
                .chrome(Chrome::NONE)
                .margin(6.0)
                .show(ui, |ui| {
                    Panel::vstack()
                        .id(WidgetId::from_hash("landed-content"))
                        .size((Sizing::fixed(120.0), Sizing::fixed(height)))
                        .show(ui, |_| {});
                });
        }
    };
    let mut h = Harness::mono(LOW_SURFACE);
    let anchor = Vec2::new(20.0, 280.0);
    h.frame(scene(anchor, 200.0));
    assert_eq!(
        body_rect(&h, id).min,
        Vec2::new(26.0, 74.0),
        "flipped above"
    );
    for _ in 0..2 {
        h.frame(scene(anchor, 40.0));
        assert_eq!(body_rect(&h, id).min, Vec2::new(26.0, 74.0), "held");
    }
    h.frame(scene(Vec2::new(50.0, 100.0), 40.0));
    assert_eq!(
        body_rect(&h, id).min,
        Vec2::new(56.0, 106.0),
        "asked elsewhere"
    );
}

/// A menu a click opens low on the surface keeps to the 350 above it on every frame, clear of the
/// pointer: 600 of rows on a 400 tall surface, clicked at y 350, measure to 350 and start at 0.
#[test]
fn a_point_popup_that_opened_upward_keeps_its_height_limit() {
    let id = WidgetId::from_hash("tall-menu");
    let mut h = Harness::mono(SURFACE);
    for frame in 1..=3 {
        h.frame(|ui| {
            Popup::new()
                .anchor(Anchor::at_point(Vec2::new(20.0, 350.0)))
                .id(id)
                .padding(0.0)
                .chrome(Chrome::NONE)
                .show(ui, |ui| {
                    Scroll::vertical()
                        .id(WidgetId::from_hash("rows"))
                        .size((Sizing::HUG, Sizing::HUG))
                        .show(ui, |ui| {
                            Panel::vstack()
                                .id(WidgetId::from_hash("content"))
                                .size((Sizing::fixed(100.0), Sizing::fixed(600.0)))
                                .show(ui, |_| {});
                        });
                });
        });
        let body = body_rect(&h, id);
        assert_eq!((body.min.y, body.size.h), (0.0, 350.0), "frame {frame}");
    }
}

/// A popup at a rect the app read moves with the widget it names: a surface that narrows from 400 to
/// 300 moves the target 100 px, and the popup in the same frame, in a second pass; the target's first
/// frame shows it in place too. One that names no widget keeps to the rect the app read, a frame
/// behind.
#[test]
fn a_popup_follows_the_widget_it_names() {
    let (target, body) = (
        WidgetId::from_hash("popup-target"),
        WidgetId::from_hash("popup-follows"),
    );
    let frame = |h: &mut Harness, named: bool| {
        let mut passes = 0;
        let report = h.step(|ui| {
            passes += 1;
            Panel::hstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
                Block::new().auto_id().size((Sizing::FILL, 10.0)).show(ui);
                let target = Block::new().id(target).size((40.0, 20.0)).show(ui);
                let popup = Popup::new()
                    .id(body)
                    .padding(0.0)
                    .chrome(Chrome::NONE)
                    .size((30.0, 30.0));
                let popup = if named {
                    popup.beside(&target, Anchor::below)
                } else {
                    popup.anchor(Anchor::below(target.rect.unwrap_or_default()))
                };
                popup.show(ui, |_| ());
            });
        });
        assert!(!report.repaint_requested);
        (passes, h.rect(body).expect("the popup shows").min.x)
    };
    // The target's left edge is the surface's width less its own 40.
    for (named, opened, narrowed) in [
        (true, (2, 360.0), (2, 260.0)),
        (false, (1, 0.0), (1, 270.0)),
    ] {
        let mut h = Harness::mono(LOW_SURFACE);
        assert_eq!(frame(&mut h, named), opened, "named {named}: opened");
        assert_eq!(frame(&mut h, named), (1, 360.0), "named {named}: still");
        h.resize(UVec2::new(300, 300));
        assert_eq!(frame(&mut h, named), narrowed, "named {named}: narrowed");
        assert_eq!(frame(&mut h, named), (1, 260.0), "named {named}: settled");
    }
}
