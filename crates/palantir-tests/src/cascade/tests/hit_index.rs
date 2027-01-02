//! Which rows reach the hit index, in what order, carrying which rect.

use glam::{UVec2, Vec2};

use palantir_core::internals::ScrollTargets;
use palantir_core::parts::{Plane, sense};
use palantir_core::{Configure, Layer, Recording, Rect, Sense, Sizing, Visibility, WidgetId};
use palantir_host::Harness;
use palantir_widgets::Panel;

/// Focus rows: a focusable node that is neither disabled nor hidden, in record order with its root,
/// its index and whether it is a Tab stop; plus one root row per tree root, the popup's included.
#[test]
fn focus_rows_are_live_focusable_nodes_in_record_order() {
    use palantir_core::internals::FocusRow;
    use palantir_widgets::Block;

    let first = WidgetId::from_hash("first");
    let aside = WidgetId::from_hash("aside");
    let indexed = WidgetId::from_hash("indexed");
    let in_popup = WidgetId::from_hash("in-popup");
    let mut h = Harness::mono(UVec2::splat(100));
    h.frame(|ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Block::new().auto_id().show(ui);
            Block::new().id(first).focusable(true).show(ui);
            Block::new()
                .id(aside)
                .focusable(true)
                .tab_stop(false)
                .show(ui);
            Block::new()
                .auto_id()
                .focusable(true)
                .disabled(true)
                .show(ui);
            Block::new()
                .auto_id()
                .focusable(true)
                .visibility(Visibility::Hidden)
                .show(ui);
            Block::new()
                .id(indexed)
                .focusable(true)
                .tab_idx(-3)
                .show(ui);
        });
        ui.layer(Layer::Popup).show(|ui| {
            Block::new().id(in_popup).focusable(true).show(ui);
        });
    });

    // The frame records under the host's own `Main` root, so root ids are read back: one root per
    // tree in record order, rows naming their own.
    let cascade = h.ui().cascade();
    let layers: Vec<Layer> = cascade.roots.iter().map(|row| row.plane.layer).collect();
    assert_eq!(layers, [Layer::Main, Layer::Popup]);
    let [main_root, popup_root] = [0, 1].map(|i| cascade.roots[i].id);
    assert_eq!(
        cascade.focus_rows,
        [
            FocusRow {
                plane: Plane::from(Layer::Main),
                root: main_root,
                id: first,
                idx: 0,
                stop: true,
            },
            FocusRow {
                plane: Plane::from(Layer::Main),
                root: main_root,
                id: aside,
                idx: 0,
                stop: false,
            },
            FocusRow {
                plane: Plane::from(Layer::Main),
                root: main_root,
                id: indexed,
                idx: -3,
                stop: true,
            },
            FocusRow {
                plane: Plane::from(Layer::Popup),
                root: popup_root,
                id: in_popup,
                idx: 0,
                stop: true,
            },
        ],
    );
}

#[test]
fn hits_track_only_sensing_or_focusable_rows_in_paint_order() {
    use palantir_core::Sense;
    use palantir_widgets::Block;

    let inert = WidgetId::from_hash("inert");
    let hover = WidgetId::from_hash("hover");
    let focus = WidgetId::from_hash("focus");
    let disabled = WidgetId::from_hash("disabled");
    let popup_scroll = WidgetId::from_hash("popup-scroll");
    let mut h = Harness::mono(UVec2::splat(100));
    h.frame(|ui| {
        Panel::zstack().auto_id().size(100.0).show(ui, |ui| {
            Block::new().id(inert).size(Sizing::FILL).show(ui);
            Block::new()
                .id(hover)
                .size(Sizing::FILL)
                .sense(Sense::HOVER)
                .show(ui);
            Block::new()
                .id(focus)
                .size(Sizing::FILL)
                .focusable(true)
                .show(ui);
            Block::new()
                .id(disabled)
                .size(Sizing::FILL)
                .sense(Sense::CLICK)
                .focusable(true)
                .disabled(true)
                .show(ui);
        });
        ui.layer(Layer::Popup).show(|ui| {
            Block::new()
                .id(popup_scroll)
                .size(Sizing::FILL)
                .sense(Sense::SCROLL)
                .show(ui);
        });
    });

    // `hits` is interactive rows only, in paint order, with its own geometry. The disabled row is
    // in it: disabling removes what a widget may do, not that the pointer rests on it.
    assert_eq!(
        h.ui()
            .cascade()
            .hits
            .iter()
            .map(|r| r.widget_id)
            .collect::<Vec<_>>(),
        [hover, focus, disabled, popup_scroll],
    );
    let pos = Vec2::splat(50.0);
    // Painted last of the four in `Main`, the disabled one takes the hover and press, keeps its
    // declared sense and answers neither.
    assert_eq!(
        h.ui().cascade().hit_test(pos, sense::hovers),
        Some(disabled)
    );
    assert_eq!(
        h.ui().cascade().hit_test(pos, sense::clicks),
        Some(disabled)
    );
    // The row says what its id does not, and the filter picks it: a scroll passes the disabled row
    // to the popup's. A filter nothing passes, or a point over no row, finds none.
    let row = |pos, filter: fn(Sense) -> bool| h.ui().cascade().hit_row(pos, filter).copied();
    let clicked = row(pos, sense::clicks).unwrap();
    assert_eq!(clicked.widget_id, disabled);
    assert!(clicked.disabled);
    let scrolled = row(pos, |sense| sense.contains(Sense::SCROLL_Y)).unwrap();
    assert_eq!(scrolled.widget_id, popup_scroll);
    assert!(!scrolled.disabled);
    assert_eq!(row(pos, |_| false), None);
    assert_eq!(row(Vec2::splat(500.0), |_| true), None);
    // One walk must agree with the two separate filters (the press path resolves both from one
    // scan). `focus` is empty: the press stopped at the disabled row.
    let press = h.ui().cascade().hit_test_press(pos);
    assert_eq!(press.click.map(|target| target.id), Some(disabled));
    assert_eq!(
        press.focus, None,
        "a disabled press focuses nothing under it"
    );
    let targets = h.ui().cascade().hit_test_targets(pos);
    assert_eq!(targets.hover, Some(disabled));
    assert_eq!(targets.scroll, ScrollTargets::both(popup_scroll));
    assert_eq!(targets.pinch, None);

    h.frame(|ui| {
        Block::new().id(inert).size(Sizing::FILL).show(ui);
    });
    assert_eq!(h.ui().cascade().hits.len(), 0);
    assert_eq!(
        h.ui().response_for(inert).layout_rect,
        Some(Rect::new(0.0, 0.0, 100.0, 100.0)),
        "inert widgets remain addressable through the all-widget by-id snapshot",
    );
}

/// The interactive table is self-sufficient: every `HitRow` carries the same `rect` as the node's
/// `EntryRow`, so the hit scan never reaches into `entries`; disagreement would use stale
/// geometry.
#[test]
fn hit_rows_carry_the_entry_rect() {
    let mut h = Harness::mono(UVec2::splat(300));
    h.frame(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .size(200.0)
            .sense(Sense::HOVER)
            .show(ui, |ui| {
                Panel::vstack()
                    .id(WidgetId::from_hash("inner"))
                    .size(60.0)
                    .sense(Sense::CLICK)
                    .show(ui, |_| {});
            });
    });

    let cascade = h.ui().cascade();
    assert!(!cascade.hits.is_empty(), "expected interactive rows");
    for row in &cascade.hits {
        let entry = cascade.entry(
            cascade
                .endpoint(row.widget_id)
                .expect("hit row's widget must be locatable"),
        );
        assert_eq!(
            row.rect, entry.rect,
            "HitRow::rect must equal the node's EntryRow::rect for {:?}",
            row.widget_id,
        );
    }
}

/// The scroll keys of an axis go to the innermost widget at or around the focus that pans it and
/// senses the wheel along it: not to one that only pans, nor to one that only takes the wheel. Of a
/// widget split into a frame and a body it is the frame, which has the input. A disabled scroller
/// takes none, and neither does one on another layer than the focus.
#[test]
fn scroll_keys_go_to_the_innermost_widget_that_pans_and_has_room() {
    use glam::BVec2;
    use palantir_core::widget::Widget;
    use palantir_core::{Axis, Layers};
    use palantir_widgets::Block;

    let ids @ [outer, _, inner, view, leaf, shut, popped] =
        ["outer", "canvas", "inner", "view", "leaf", "shut", "popped"].map(WidgetId::from_hash);
    let scroller = |id: WidgetId, pans: BVec2, sense: Sense| {
        Widget::new().id(id).pans(pans).sense(sense).focusable(true)
    };
    let mut h = Harness::mono(UVec2::splat(100));
    h.frame(|ui| {
        let outer = scroller(ids[0], BVec2::new(false, true), Sense::SCROLL);
        outer.show(ui, None, Layers::new(), |ui| {
            let canvas = scroller(ids[1], BVec2::FALSE, Sense::SCROLL);
            canvas.show(ui, None, Layers::new(), |ui| {
                let mut inner = scroller(ids[2], BVec2::TRUE, Sense::SCROLL_X);
                let body = inner.split_body(view);
                inner.show(ui, None, Layers::new(), |ui| {
                    body.show(ui, None, Layers::new(), |ui| {
                        Block::new().id(leaf).focusable(true).show(ui);
                    });
                });
            });
        });
        let shut = scroller(shut, BVec2::TRUE, Sense::SCROLL).disabled(true);
        shut.show(ui, None, Layers::new(), |_| {});
        ui.layer(Layer::Popup).show(|ui| {
            Block::new().id(popped).focusable(true).show(ui);
        });
    });
    for (focused, want) in [
        (leaf, [Some(inner), Some(outer)]),
        (inner, [Some(inner), Some(outer)]),
        (ids[1], [None, Some(outer)]),
        (outer, [None, Some(outer)]),
        (popped, [None, None]),
    ] {
        h.ui_mut().focus(focused);
        let targets = [Axis::X, Axis::Y].map(|axis| h.window().scroll_key_target(axis));
        assert_eq!(targets, want, "{focused:?} holds the focus");
    }
    let cascade = h.ui().cascade();
    let row = cascade.hits.iter().find(|row| row.widget_id == shut);
    let row = row.expect("a disabled scroller still takes the wheel");
    assert_eq!((row.sense, row.key_scroll), (Sense::SCROLL, Sense::NONE));
}
