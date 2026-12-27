//! Which rows reach the hit index, in what order, carrying which rect.

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::scroll_targets::ScrollTargets;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::visibility::Visibility;
use crate::scene::layer::Layer;
use crate::scene::plane::Plane;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;

/// Focus rows: a focusable node that is neither disabled nor hidden, in record order with its root,
/// its index and whether it is a Tab stop; plus one root row per tree root, the popup's included.
#[test]
fn focus_rows_are_live_focusable_nodes_in_record_order() {
    use crate::cascade::rows::focus_row::FocusRow;
    use crate::widgets::block::Block;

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
    use crate::primitives::input::sense::Sense;
    use crate::widgets::block::Block;

    let inert = WidgetId::from_hash("inert");
    let hover = WidgetId::from_hash("hover");
    let focus = WidgetId::from_hash("focus");
    let disabled = WidgetId::from_hash("disabled");
    let popup_scroll = WidgetId::from_hash("popup-scroll");
    let mut h = Harness::mono(UVec2::splat(100));
    h.frame(|ui| {
        Panel::zstack()
            .auto_id()
            .size(Sizing::fixed(100.0))
            .show(ui, |ui| {
                Block::new().id(inert).size(SizeSpec::FILL).show(ui);
                Block::new()
                    .id(hover)
                    .size(SizeSpec::FILL)
                    .sense(Sense::HOVER)
                    .show(ui);
                Block::new()
                    .id(focus)
                    .size(SizeSpec::FILL)
                    .focusable(true)
                    .show(ui);
                Block::new()
                    .id(disabled)
                    .size(SizeSpec::FILL)
                    .sense(Sense::CLICK)
                    .focusable(true)
                    .disabled(true)
                    .show(ui);
            });
        ui.layer(Layer::Popup).show(|ui| {
            Block::new()
                .id(popup_scroll)
                .size(SizeSpec::FILL)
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
        h.ui().cascade().hit_test(pos, Sense::hovers),
        Some(disabled)
    );
    assert_eq!(
        h.ui().cascade().hit_test(pos, Sense::clicks),
        Some(disabled)
    );
    // The row says what its id does not, and the filter picks it: a scroll passes the disabled row
    // to the popup's. A filter nothing passes, or a point over no row, finds none.
    let row = |pos, filter: fn(Sense) -> bool| h.ui().cascade().hit_row(pos, filter).copied();
    let clicked = row(pos, Sense::clicks).unwrap();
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
        Block::new().id(inert).size(SizeSpec::FILL).show(ui);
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
            .size(Sizing::fixed(200.0))
            .sense(Sense::HOVER)
            .show(ui, |ui| {
                Panel::vstack()
                    .id(WidgetId::from_hash("inner"))
                    .size(Sizing::fixed(60.0))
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
