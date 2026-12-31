use crate::layouts::track::Track;
use glam::{UVec2, Vec2};

use crate::theme::widgets_theme::WidgetsTheme;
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
use palantir_core::internals::{Ui, Waterfall, domain};
use palantir_core::parts::NodeId;
use palantir_core::suite_internals::panic_probe;
use palantir_core::{
    Align, Anchor, Chrome, ClipMode, Configure, HAlign, Layer, Rect, RgbaF32, Sizing, VAlign,
    WidgetId,
};
use palantir_host::Harness;

/// `Panel::show` writes the clip bit and records chrome in `Recorded::chrome`. One fixture
/// sweeps: no surface, paint-only `From<Chrome>`, `scissor`, `clipped`, `rounded` with radius,
/// `rounded` with zero-radius downgrade.
#[test]
fn surface_apply_to_sets_clip_bit_and_chrome() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    let mut cases: Vec<(&str, NodeId, ClipMode, bool)> = Vec::new();
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let n = Panel::zstack()
                .id(WidgetId::from_hash("none"))
                .size(50.0)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("none", n, ClipMode::None, false));

            let n = Panel::zstack()
                .id(WidgetId::from_hash("paint-only"))
                .size(50.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.5, 0.5, 0.5)))
                .show(ui, |_| {})
                .node(ui);
            cases.push(("paint-only", n, ClipMode::None, true));

            // Chrome is dropped at install (`Tree::open_node` filters invisible paint); only the
            // clip flag survives.
            let n = Panel::zstack()
                .id(WidgetId::from_hash("scissor"))
                .size(50.0)
                .clip(ClipMode::Rect)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("scissor", n, ClipMode::Rect, false));

            let n = Panel::zstack()
                .id(WidgetId::from_hash("clipped"))
                .size(50.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.2, 0.2)))
                .clip(ClipMode::Rect)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("clipped", n, ClipMode::Rect, true));

            let n = Panel::zstack()
                .id(WidgetId::from_hash("rounded"))
                .size(50.0)
                .chrome(
                    Chrome::NONE
                        .with_corners(4.0)
                        .with_fill(RgbaF32::srgb(0.2, 0.2, 0.2)),
                )
                .clip(ClipMode::Rounded)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("rounded", n, ClipMode::Rounded, true));

            // Zero radius: open_node downgrades.
            let n = Panel::zstack()
                .id(WidgetId::from_hash("rounded-zero"))
                .size(50.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.2, 0.2)))
                .clip(ClipMode::Rounded)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("rounded-zero", n, ClipMode::Rect, true));
        });
    });
    for (name, id, expected_clip, expects_chrome) in &cases {
        let clip = h.ui().tree(Layer::Main).cur.nodes.attrs()[id.idx()].clip_mode();
        assert_eq!(clip, *expected_clip, "[{name}] clip mode");
        let chrome = h.ui().tree(Layer::Main).chrome(*id);
        assert_eq!(
            chrome.is_some(),
            *expects_chrome,
            "[{name}] chrome stamping"
        );
    }
}

/// A layout of the app's own places the children, under the theme's chrome and clip as a built-in
/// one. Two columns 50 wide, 10 apart, in 110: the third child goes under the first, at 20 + 10, as
/// the second ends at 40.
#[test]
fn a_panel_takes_a_layout_of_its_own() {
    let mut h = Harness::mono(UVec2::new(200, 120));
    h.ui_mut().theme_part_mut::<WidgetsTheme>().panel_chrome = Some(Chrome::new(RgbaF32::WHITE));
    h.ui_mut().theme_part_mut::<WidgetsTheme>().panel_clip = ClipMode::Rect;
    let own = WidgetId::named("own");
    let columns = Waterfall {
        columns: 2,
        gap: 10.0,
    };
    let panel = h.frame_value(|ui| {
        Panel::new(columns)
            .id(own)
            .size((110.0, 100.0))
            .show(ui, |ui| {
                for (idx, height) in [20.0, 40.0, 15.0].into_iter().enumerate() {
                    let block = Block::new().id(own.with(idx));
                    block.size((Sizing::FILL, height)).show(ui);
                }
            })
            .node(ui)
    });
    let rects = [0_usize, 1, 2].map(|idx| h.rect(own.with(idx)).unwrap());
    assert_eq!(
        rects,
        [
            Rect::new(0.0, 0.0, 50.0, 20.0),
            Rect::new(60.0, 0.0, 50.0, 40.0),
            Rect::new(0.0, 30.0, 50.0, 15.0),
        ]
    );
    let tree = h.ui().tree(Layer::Main);
    assert_eq!(
        tree.cur.nodes.attrs()[panel.idx()].clip_mode(),
        ClipMode::Rect
    );
    assert!(tree.chrome(panel).is_some());
}

#[test]
fn explicit_no_chrome_and_no_clip_override_panel_theme() {
    let mut h = Harness::mono(UVec2::new(200, 120));
    h.ui_mut().theme_part_mut::<WidgetsTheme>().panel_chrome = Some(Chrome::new(RgbaF32::WHITE));
    h.ui_mut().theme_part_mut::<WidgetsTheme>().panel_clip = ClipMode::Rect;
    let [explicit, inherited] = h.frame_value(|ui| {
        [
            Panel::vstack()
                .chrome(Chrome::NONE)
                .clip(ClipMode::None)
                .show(ui, |_| {})
                .node(ui),
            Panel::vstack().show(ui, |_| {}).node(ui),
        ]
    });

    let tree = h.ui().tree(Layer::Main);
    assert_eq!(
        tree.cur.nodes.attrs()[explicit.idx()].clip_mode(),
        ClipMode::None,
    );
    assert!(tree.chrome(explicit).is_none());
    assert_eq!(
        tree.cur.nodes.attrs()[inherited.idx()].clip_mode(),
        ClipMode::Rect,
    );
    assert!(tree.chrome(inherited).is_some());
}

#[test]
fn panel_hugs_largest_child_and_layers_them() {
    let mut h = Harness::mono(UVec2::new(400, 200));
    let [panel_node, a_node, b_node] = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                let panel = Panel::zstack()
                    .id(WidgetId::from_hash("card"))
                    .padding(10.0)
                    .chrome(
                        Chrome::NONE
                            .with_corners(8.0)
                            .with_fill(RgbaF32::srgb(0.1, 0.1, 0.15)),
                    )
                    .show(ui, |ui| {
                        [
                            Button::unlabeled()
                                .id(WidgetId::from_hash("a"))
                                .size((80.0, 30.0))
                                .show(ui)
                                .node(ui),
                            Button::unlabeled()
                                .id(WidgetId::from_hash("b"))
                                .size((60.0, 50.0))
                                .show(ui)
                                .node(ui),
                        ]
                    });
                [panel.node(ui), panel.inner[0], panel.inner[1]]
            })
            .inner
    });
    // Panel hugs to (max(80, 60) + 2*10, max(30, 50) + 2*10) = (100, 70).
    let panel = h.ui().arranged_rect(Layer::Main, panel_node);
    assert_eq!(panel.size.w, 100.0);
    assert_eq!(panel.size.h, 70.0);

    let a = h.ui().arranged_rect(Layer::Main, a_node);
    let b = h.ui().arranged_rect(Layer::Main, b_node);
    assert_eq!((a.min.x, a.min.y), (10.0, 10.0));
    assert_eq!((b.min.x, b.min.y), (10.0, 10.0));
    assert_eq!((a.size.w, a.size.h), (80.0, 30.0));
    assert_eq!((b.size.w, b.size.h), (60.0, 50.0));

    assert!(
        h.ui()
            .tree(Layer::Main)
            .shapes_of(panel_node)
            .next()
            .is_none(),
        "panel chrome doesn't show up in the shape stream"
    );
    assert!(
        h.ui().tree(Layer::Main).chrome(panel_node).is_some(),
        "panel chrome recorded in chrome table",
    );
}

#[test]
fn panel_with_fill_child_grows_to_panel_inner() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    let child_node = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                Panel::zstack()
                    .id(WidgetId::from_hash("p"))
                    .size((200.0, 100.0))
                    .padding(10.0)
                    .show(ui, |ui| {
                        Block::new()
                            .id(WidgetId::from_hash("filler"))
                            .size(Sizing::FILL)
                            .chrome(Chrome::new(RgbaF32::srgb(0.5, 0.5, 0.5)))
                            .show(ui)
                            .node(ui)
                    })
                    .inner
            })
            .inner
    });
    let child = h.ui().arranged_rect(Layer::Main, child_node);
    // Panel = 200×100; inner (after padding 10) = 180×80, child fills it at (10, 10).
    assert_eq!(child.min.x, 10.0);
    assert_eq!(child.min.y, 10.0);
    assert_eq!(child.size.w, 180.0);
    assert_eq!(child.size.h, 80.0);
}

/// Regression: a child in a `.disabled(true)` panel must see `state.disabled = true` while
/// recording on its first frame. Cascade lags a frame, so without `Forest::ancestor_disabled` the
/// animation cache snapped to the alive look and flashed it.
#[test]
fn child_inside_disabled_panel_sees_disabled_at_record_time() {
    use palantir_core::WidgetId;
    let mut h = Harness::mono(UVec2::new(200, 200));
    let child_id = WidgetId::from_hash("child");
    let observed = h.frame_value(|ui| {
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
        let mut h = Harness::acting(UVec2::new(400, 200));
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
        assert_eq!(h.acts(body), clicks, "disabled = {disabled}");
    }
}

/// A canvas refuses a position that is no offset, on either axis.
#[test]
fn a_canvas_refuses_a_position_that_is_not_finite() {
    for pos in [Vec2::new(f32::NAN, 0.0), Vec2::new(0.0, f32::INFINITY)] {
        let mut h = Harness::mono(UVec2::new(40, 40));
        panic_probe::assert_panics_with(domain::OFFSET_RULE, move || {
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
    let mut h = Harness::mono(UVec2::new(400, 400));
    let [canvas_node, a_node, b_node] = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                let canvas = Canvas::new()
                    .id(WidgetId::from_hash("c"))
                    .show(ui, |canvas| {
                        let mut block = |id, pos: (f32, f32), size: (f32, f32)| {
                            canvas.at(pos, |ui| {
                                let block = Block::new().id(WidgetId::from_hash(id)).size(size);
                                block.show(ui).node(ui)
                            })
                        };
                        [
                            block("a", (10.0, 5.0), (40.0, 20.0)),
                            block("b", (80.0, 40.0), (30.0, 60.0)),
                        ]
                    });
                [canvas.node(ui), canvas.inner[0], canvas.inner[1]]
            })
            .inner
    });
    let c = h.ui().arranged_rect(Layer::Main, canvas_node);
    // Hugs bbox: max(10+40, 80+30)=110, max(5+20, 40+60)=100.
    assert_eq!(c.size.w, 110.0);
    assert_eq!(c.size.h, 100.0);

    let a = h.ui().arranged_rect(Layer::Main, a_node);
    let b = h.ui().arranged_rect(Layer::Main, b_node);
    assert_eq!((a.min.x, a.min.y), (10.0, 5.0));
    assert_eq!((a.size.w, a.size.h), (40.0, 20.0));
    assert_eq!((b.min.x, b.min.y), (80.0, 40.0));
    assert_eq!((b.size.w, b.size.h), (30.0, 60.0));
}

#[test]
fn zstack_layers_children_without_painting_chrome() {
    // In an HStack so the ZStack's Hug size is honored (a root would expand to the surface).
    let mut h = Harness::mono(UVec2::new(400, 200));
    let [z, bg_node, fg_node] = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                let zstack = Panel::zstack()
                    .id(WidgetId::from_hash("layered"))
                    .show(ui, |ui| {
                        [
                            Block::new()
                                .id(WidgetId::from_hash("bg"))
                                .size((120.0, 80.0))
                                .chrome(Chrome::new(RgbaF32::srgb(0.1, 0.1, 0.2)))
                                .show(ui)
                                .node(ui),
                            Button::unlabeled()
                                .id(WidgetId::from_hash("fg"))
                                .size((60.0, 30.0))
                                .show(ui)
                                .node(ui),
                        ]
                    });
                [zstack.node(ui), zstack.inner[0], zstack.inner[1]]
            })
            .inner
    });
    assert!(h.ui().tree(Layer::Main).shapes_of(z).next().is_none());

    let z_rect = h.ui().arranged_rect(Layer::Main, z);
    assert_eq!(z_rect.size.w, 120.0);
    assert_eq!(z_rect.size.h, 80.0);

    let bg = h.ui().arranged_rect(Layer::Main, bg_node);
    let fg = h.ui().arranged_rect(Layer::Main, fg_node);
    assert_eq!((bg.min.x, bg.min.y), (0.0, 0.0));
    assert_eq!((fg.min.x, fg.min.y), (0.0, 0.0));
    assert_eq!((bg.size.w, bg.size.h), (120.0, 80.0));
    assert_eq!((fg.size.w, fg.size.h), (60.0, 30.0));
}

/// ZStack inner = 200×100, child = 40×20. `align` resolves per axis: Center → (100-40)/2 leading;
/// End → inner - child; Start → 0.
#[test]
fn zstack_aligns_child_per_axis() {
    let cases: &[(&str, Align, (f32, f32))] = &[
        ("center", Align::CENTER, (80.0, 40.0)),
        (
            "right_center_independent_axes",
            Align::new(HAlign::Right, VAlign::Center),
            (160.0, 40.0),
        ),
    ];
    for (label, align, expected) in cases {
        let mut h = Harness::mono(UVec2::new(400, 400));
        let child_node = h.frame_value(|ui| {
            Panel::hstack()
                .auto_id()
                .show(ui, |ui| {
                    Panel::zstack()
                        .id(WidgetId::from_hash("box"))
                        .size((200.0, 100.0))
                        .show(ui, |ui| {
                            Block::new()
                                .id(WidgetId::from_hash("c"))
                                .size((40.0, 20.0))
                                .align(*align)
                                .chrome(Chrome::new(RgbaF32::srgb(0.5, 0.5, 0.5)))
                                .show(ui)
                                .node(ui)
                        })
                        .inner
                })
                .inner
        });
        let r = h.ui().arranged_rect(Layer::Main, child_node);
        assert_eq!((r.min.x, r.min.y), *expected, "case: {label}");
        assert_eq!(
            (r.size.w, r.size.h),
            (40.0, 20.0),
            "case: {label} Fixed size honored under align"
        );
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
            let mut h = Harness::mono(UVec2::new(200, 200));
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
            let mut h = Harness::mono(UVec2::new(200, 200));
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
