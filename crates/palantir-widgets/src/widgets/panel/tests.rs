use crate::domain;
use crate::layouts::track::Track;
use crate::tests_kit::face::Face;
use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::tests_kit::panics;
use crate::widgets::{
    block::Block,
    button::Button,
    canvas::Canvas,
    grid::{Grid, GridScope},
    modal::Modal,
    panel::Panel,
    popup::Popup,
    popup::popup_trigger::PopupTrigger,
    scroll::Scroll,
};
use glam::{UVec2, Vec2};
use palantir_core::{
    Align, Anchor, Border, Chrome, ClipMode, Configure, Corners, HAlign, Rect, RgbaF32, Sizing,
    VAlign, WidgetId,
};

/// The theme's white chrome and clip reach a panel that says nothing of its own, whose 50 px child
/// shows 30 of it, and neither reaches one that asks for none.
#[test]
fn explicit_no_chrome_and_no_clip_override_panel_theme() {
    let mut theme = harness_kit::theme();
    theme.widgets.panel_chrome = Some(Chrome::new(RgbaF32::WHITE));
    theme.widgets.panel_clip = ClipMode::Rect;
    let mut h = harness_kit::themed(UVec2::new(200, 120), theme);
    let [explicit, inherited] = ["explicit", "inherited"].map(WidgetId::from_hash);
    let wide = |id: WidgetId| {
        move |ui: &mut Ui| {
            Block::new().id(id.with("wide")).size((50.0, 10.0)).show(ui);
        }
    };
    h.frame(|ui| {
        Panel::vstack()
            .id(explicit)
            .size(30.0)
            .chrome(Chrome::NONE)
            .clip(ClipMode::None)
            .show(ui, wide(explicit));
        let panel = Panel::vstack().id(inherited).size(30.0);
        panel.show(ui, wide(inherited));
    });

    let white = Face::new(Corners::default(), RgbaF32::WHITE, Border::NONE);
    for (id, face, shown) in [(explicit, None, 50.0), (inherited, Some(white), 30.0)] {
        assert_eq!(h.face(id), face);
        assert_eq!(h.rect(id.with("wide")).unwrap().size.w, shown);
    }
}

#[test]
fn panel_hugs_largest_child_and_layers_them() {
    let mut h = harness_kit::mono(UVec2::new(400, 200));
    let [card, a, b] = ["card", "a", "b"].map(WidgetId::from_hash);
    let fill = RgbaF32::hex(0x1a1a26);
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::zstack()
                .id(card)
                .padding(10.0)
                .chrome(Chrome::NONE.with_corners(8.0).with_fill(fill))
                .show(ui, |ui| {
                    Button::unlabeled().id(a).size((80.0, 30.0)).show(ui);
                    Button::unlabeled().id(b).size((60.0, 50.0)).show(ui);
                });
        });
    });
    // Panel hugs to (max(80, 60) + 2*10, max(30, 50) + 2*10) = (100, 70).
    assert_eq!(
        [card, a, b].map(|id| h.layout_rect(id).unwrap()),
        [
            Rect::new(0.0, 0.0, 100.0, 70.0),
            Rect::new(10.0, 10.0, 80.0, 30.0),
            Rect::new(10.0, 10.0, 60.0, 50.0),
        ]
    );
    assert_eq!(h.drawn_by(card).len(), 1, "the chrome alone");
    let chrome = Face::new(Corners::all(8.0), fill, Border::NONE);
    assert_eq!(h.face(card), Some(chrome));
}

#[test]
fn panel_with_fill_child_grows_to_panel_inner() {
    let mut h = harness_kit::mono(UVec2::new(400, 400));
    let filler = WidgetId::from_hash("filler");
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::zstack()
                .id(WidgetId::from_hash("p"))
                .size((200.0, 100.0))
                .padding(10.0)
                .show(ui, |ui| {
                    let block = Block::new().id(filler).size(Sizing::FILL);
                    block
                        .chrome(Chrome::new(RgbaF32::srgb(0.5, 0.5, 0.5)))
                        .show(ui);
                });
        });
    });
    // Panel = 200×100; inner (after padding 10) = 180×80, child fills it at (10, 10).
    let inner = Rect::new(10.0, 10.0, 180.0, 80.0);
    assert_eq!(h.layout_rect(filler), Some(inner));
}

/// Regression: a child in a `.disabled(true)` panel must see `state.disabled = true` while
/// recording on its first frame. Cascade lags a frame, so without `Forest::ancestor_disabled` the
/// animation cache snapped to the alive look and flashed it.
#[test]
fn child_inside_disabled_panel_sees_disabled_at_record_time() {
    use palantir_core::WidgetId;
    let mut h = harness_kit::mono(UVec2::new(200, 200));
    let child_id = WidgetId::from_hash("child");
    let observed = h.record_value(|ui| {
        Panel::vstack()
            .auto_id()
            .disabled(true)
            .show(ui, |ui| {
                let observed = ui.response_for(child_id);
                Block::new().id(child_id).size(10.0).show(ui);
                observed
            })
            .inner
    });
    assert!(
        observed.disabled,
        "child inside disabled panel must see disabled at record time",
    );
}

/// The enabled row is the control: the same click lands there, so the disabled row can't pass by
/// missing.
#[test]
fn disabled_panel_suppresses_clicks_on_descendants() {
    use glam::Vec2;

    for (disabled, clicks) in [(true, &[][..]), (false, &[()])] {
        let mut h = harness_kit::acting(UVec2::new(400, 200));
        let body = |ui: &mut palantir_core::Ui<()>| {
            Panel::hstack().auto_id().show(ui, |ui| {
                Panel::zstack()
                    .id(WidgetId::from_hash("locked"))
                    .size((200.0, 80.0))
                    .padding(20.0)
                    .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.2, 0.2)))
                    .disabled(disabled)
                    .show(ui, |ui| {
                        Button::unlabeled()
                            .id(WidgetId::from_hash("inside"))
                            .size((100.0, 40.0))
                            .show(ui)
                            .on_click(ui, |_| ());
                    });
            });
        };
        h.frame(body);
        h.click(Vec2::new(40.0, 40.0));
        assert_eq!(h.frame_actions(body), clicks, "disabled = {disabled}");
    }
}

/// A canvas refuses a position that is no offset, on either axis.
#[test]
fn a_canvas_refuses_a_position_that_is_not_finite() {
    for pos in [Vec2::new(f32::NAN, 0.0), Vec2::new(0.0, f32::INFINITY)] {
        let mut h = harness_kit::mono(UVec2::new(40, 40));
        panics::assert_with(domain::OFFSET_RULE, move || {
            h.frame(|ui| {
                Canvas::new().auto_id().show(ui, |canvas| {
                    canvas.at(pos, |ui| Block::new().auto_id().show(ui))
                });
            });
        });
    }
}

#[test]
fn canvas_places_children_at_absolute_positions_and_hugs_bbox() {
    let mut h = harness_kit::mono(UVec2::new(400, 400));
    let [c, a, b] = ["c", "a", "b"].map(WidgetId::from_hash);
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Canvas::new().id(c).show(ui, |canvas| {
                for (id, pos, size) in [
                    (a, (10.0, 5.0), (40.0, 20.0)),
                    (b, (80.0, 40.0), (30.0, 60.0)),
                ] {
                    canvas.at(pos, |ui| {
                        Block::new().id(id).size(size).show(ui);
                    });
                }
            });
        });
    });
    // Hugs bbox: max(10+40, 80+30)=110, max(5+20, 40+60)=100.
    assert_eq!(
        [c, a, b].map(|id| h.layout_rect(id).unwrap()),
        [
            Rect::new(0.0, 0.0, 110.0, 100.0),
            Rect::new(10.0, 5.0, 40.0, 20.0),
            Rect::new(80.0, 40.0, 30.0, 60.0),
        ]
    );
}

#[test]
fn zstack_layers_children_without_painting_chrome() {
    // In an HStack so the ZStack's Hug size is honored (a root would expand to the surface).
    let mut h = harness_kit::mono(UVec2::new(400, 200));
    let [layered, bg, fg] = ["layered", "bg", "fg"].map(WidgetId::from_hash);
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::zstack().id(layered).show(ui, |ui| {
                Block::new()
                    .id(bg)
                    .size((120.0, 80.0))
                    .chrome(Chrome::new(RgbaF32::srgb(0.1, 0.1, 0.2)))
                    .show(ui);
                Button::unlabeled().id(fg).size((60.0, 30.0)).show(ui);
            });
        });
    });
    assert_eq!(h.drawn_by(layered), []);
    assert_eq!(h.drawn_by(bg).len(), 1, "control: a chrome draws");
    assert_eq!(
        [layered, bg, fg].map(|id| h.layout_rect(id).unwrap()),
        [
            Rect::new(0.0, 0.0, 120.0, 80.0),
            Rect::new(0.0, 0.0, 120.0, 80.0),
            Rect::new(0.0, 0.0, 60.0, 30.0),
        ]
    );
}

/// ZStack inner = 200×100, child = 40×20. `align` resolves per axis: Center → (100-40)/2 leading;
/// End → inner - child; Start → 0.
#[test]
fn zstack_aligns_child_per_axis() {
    let child = WidgetId::from_hash("c");
    for (label, align, x, y) in [
        ("center", Align::CENTER, 80.0, 40.0),
        (
            "right_center_independent_axes",
            Align::new(HAlign::Right, VAlign::Center),
            160.0,
            40.0,
        ),
    ] {
        let mut h = harness_kit::mono(UVec2::new(400, 400));
        h.frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                let panel = Panel::zstack().auto_id().size((200.0, 100.0));
                panel.show(ui, |ui| {
                    let block = Block::new().id(child).size((40.0, 20.0));
                    block.align(align).show(ui);
                });
            });
        });
        let want = Rect::new(x, y, 40.0, 20.0);
        assert_eq!(h.layout_rect(child), Some(want), "{label}");
    }
}

/// Every widget that lays out its caller's children one after another stands them its `gap` apart,
/// none unless set: 20 px blocks, so the second starts `gap` past the end of the first.
#[test]
fn a_container_spaces_the_children_it_is_given() {
    const ROW: [&str; 2] = ["a", "b"];
    fn pair(ui: &mut Ui) {
        for id in ROW {
            Block::new().id(WidgetId::from_hash(id)).size(20.0).show(ui);
        }
    }
    fn diagonal(grid: &mut GridScope<'_, Ui>) {
        for (idx, id) in ROW.into_iter().enumerate() {
            grid.cell((idx as u16, idx as u16), |ui| {
                Block::new().id(WidgetId::from_hash(id)).size(20.0).show(ui)
            });
        }
    }
    type Show = fn(&mut Ui, f32);
    let containers: [(&str, Vec2, Show); 11] = [
        ("hstack", Vec2::X, |ui, gap| {
            Panel::hstack().auto_id().gap(gap).show(ui, pair);
        }),
        ("vstack", Vec2::Y, |ui, gap| {
            Panel::vstack().auto_id().gap(gap).show(ui, pair);
        }),
        ("wrap_hstack", Vec2::X, |ui, gap| {
            Panel::wrap_hstack().auto_id().gap(gap).show(ui, pair);
        }),
        ("wrap_hstack lines", Vec2::Y, |ui, gap| {
            let wraps = Panel::wrap_hstack().auto_id().size((30.0, 90.0));
            wraps.line_gap(gap).show(ui, pair);
        }),
        ("grid columns", Vec2::X, |ui, gap| {
            let grid = Grid::new().rows(&[Track::HUG; 2]).cols(&[Track::HUG; 2]);
            grid.gap(gap).show(ui, diagonal);
        }),
        ("grid rows", Vec2::Y, |ui, gap| {
            let grid = Grid::new().rows(&[Track::HUG; 2]).cols(&[Track::HUG; 2]);
            grid.line_gap(gap).show(ui, diagonal);
        }),
        ("horizontal scroll", Vec2::X, |ui, gap| {
            Scroll::horizontal().auto_id().gap(gap).show(ui, pair);
        }),
        ("vertical scroll", Vec2::Y, |ui, gap| {
            Scroll::vertical().auto_id().gap(gap).show(ui, pair);
        }),
        ("popup", Vec2::Y, |ui, gap| {
            let popup = Popup::new().anchor(Anchor::at_point(Vec2::splat(10.0)));
            popup.gap(gap).show(ui, pair);
        }),
        ("popup trigger", Vec2::Y, |ui, gap| {
            let trigger = Button::unlabeled()
                .id(WidgetId::from_hash("trigger"))
                .show(ui);
            PopupTrigger::on(&trigger).gap(gap).show(ui, pair);
        }),
        ("modal", Vec2::Y, |ui, gap| {
            Modal::new().gap(gap).show(ui, pair);
        }),
    ];
    for (container, along, show) in containers {
        for gap in [0.0, 7.0] {
            let mut h = harness_kit::mono(UVec2::new(200, 200));
            h.frame(|ui| show(ui, gap));
            h.command(|commands| PopupTrigger::open(commands, WidgetId::from_hash("trigger")));
            h.frame(|ui| show(ui, gap));
            let [a, b] = ROW.map(|id| h.rect(WidgetId::from_hash(id)).expect(container));
            assert_eq!(
                (b.min - a.max()).dot(along),
                gap,
                "{container}, {gap} apart"
            );
        }
    }
}

/// Every widget that lays out its caller's children stands one that aligns itself nowhere by its
/// `child_align`, at the start unless set: 20 px beside or over 40, so centered it starts 10 past
/// the start of the larger one and at the far edge 20.
#[test]
fn a_container_aligns_the_children_it_is_given() {
    const PAIR: [(&str, f32); 2] = [("large", 40.0), ("small", 20.0)];
    fn pair(ui: &mut Ui) {
        for (id, size) in PAIR {
            Block::new().id(WidgetId::from_hash(id)).size(size).show(ui);
        }
    }
    type Show = fn(&mut Ui, Align);
    let containers: [(&str, Vec2, Show); 11] = [
        ("hstack", Vec2::Y, |ui, align| {
            Panel::hstack().auto_id().child_align(align).show(ui, pair);
        }),
        ("vstack", Vec2::X, |ui, align| {
            Panel::vstack().auto_id().child_align(align).show(ui, pair);
        }),
        ("wrap_hstack", Vec2::Y, |ui, align| {
            let wraps = Panel::wrap_hstack().auto_id();
            wraps.child_align(align).show(ui, pair);
        }),
        ("zstack", Vec2::ONE, |ui, align| {
            Panel::zstack().auto_id().child_align(align).show(ui, pair);
        }),
        ("grid", Vec2::Y, |ui, align| {
            let grid = Grid::new().rows(&[Track::HUG]).cols(&[Track::HUG; 2]);
            grid.child_align(align).show(ui, |grid| {
                for (col, (id, size)) in (0..).zip(PAIR) {
                    grid.cell((0, col), |ui| {
                        Block::new().id(WidgetId::from_hash(id)).size(size).show(ui)
                    });
                }
            });
        }),
        ("horizontal scroll", Vec2::Y, |ui, align| {
            let scroll = Scroll::horizontal().auto_id();
            scroll.child_align(align).show(ui, pair);
        }),
        ("vertical scroll", Vec2::X, |ui, align| {
            let scroll = Scroll::vertical().auto_id();
            scroll.child_align(align).show(ui, pair);
        }),
        ("scroll of both axes", Vec2::ONE, |ui, align| {
            let scroll = Scroll::both().auto_id().size(40.0);
            scroll.child_align(align).show(ui, pair);
        }),
        ("popup", Vec2::X, |ui, align| {
            let popup = Popup::new().anchor(Anchor::at_point(Vec2::splat(10.0)));
            popup.child_align(align).show(ui, pair);
        }),
        ("popup trigger", Vec2::X, |ui, align| {
            let trigger = Button::unlabeled()
                .id(WidgetId::from_hash("trigger"))
                .show(ui);
            PopupTrigger::on(&trigger).child_align(align).show(ui, pair);
        }),
        ("modal", Vec2::X, |ui, align| {
            Modal::new()
                .size(Sizing::HUG)
                .child_align(align)
                .show(ui, pair);
        }),
    ];
    for (container, across, show) in containers {
        for (align, want) in [
            (Align::default(), 0.0),
            (Align::CENTER, 10.0),
            (Align::BOTTOM_RIGHT, 20.0),
        ] {
            let mut h = harness_kit::mono(UVec2::new(200, 200));
            h.frame(|ui| show(ui, align));
            h.command(|commands| PopupTrigger::open(commands, WidgetId::from_hash("trigger")));
            h.frame(|ui| show(ui, align));
            let [large, small] =
                PAIR.map(|(id, _)| h.rect(WidgetId::from_hash(id)).expect(container));
            assert_eq!(
                (small.min - large.min) * across,
                across * want,
                "{container}, {align:?}"
            );
        }
    }
}
