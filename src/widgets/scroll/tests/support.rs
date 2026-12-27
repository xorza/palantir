//! The scroll panel a test drives, and what its offsets are read back through.

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::sizing::Sizing;
use crate::scene::endpoint::Endpoint;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::{Asked, ScrollState};
use crate::widgets::scroll::zoom_config::ZoomConfig;

pub(super) const SURFACE: UVec2 = UVec2::new(400, 600);

pub(super) fn fixed_block(ui: &mut Ui, id: WidgetId, w: f32, h: f32) {
    Block::new()
        .id(id)
        .size((Sizing::fixed(w), Sizing::fixed(h)))
        .show(ui);
}

pub(super) fn build(ui: &mut Ui, viewport_h: f32, content_h: f32) {
    driven(ui, viewport_h, content_h, Vec2::ZERO);
}

/// [`build`] with a pan asked ahead of it, as [`Scroll::pan_by`] asks: driven by the app, not a
/// pointer.
pub(super) fn driven(ui: &mut Ui, viewport_h: f32, content_h: f32, pan: Vec2) {
    ask(ui, |asked| asked.pan += pan);
    Panel::vstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |ui| {
            Scroll::vertical()
                .id(WidgetId::from_hash("scroll"))
                .size((Sizing::fixed(200.0), Sizing::fixed(viewport_h)))
                .show(ui, |ui| {
                    fixed_block(ui, WidgetId::from_hash("content"), 200.0, content_h);
                });
        });
}

/// A zoomable viewport taking one [`Scroll::zoom_by`] per entry of `factors`; read with
/// [`read_state`].
pub(super) fn zoom_driven(ui: &mut Ui, factors: &[f32]) {
    for factor in factors {
        let factor = ZoomFactor::new(*factor).expect("a test factor is a zoom factor");
        ask(ui, |asked| asked.zoom = asked.zoom.combine(factor));
    }
    Scroll::both()
        .id(WidgetId::from_hash("scroll"))
        .zoom_config(ZoomConfig::default())
        .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
        .show(ui, |ui| {
            fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
        });
}

fn ask(ui: &mut Ui, change: impl FnOnce(&mut Asked)) {
    let id = WidgetId::from_hash("scroll");
    ui.with_state::<ScrollState, _>(id, |_, state| change(&mut state.asked));
}

pub(super) fn read_state(h: &Harness) -> ScrollState {
    h.ui()
        .state::<ScrollState>(WidgetId::from_hash("scroll"))
        .copied()
        .unwrap_or_default()
}

fn scroll_viewport_endpoint(ui: &Ui, outer_id: WidgetId) -> Endpoint {
    ui.cascade()
        .endpoint(outer_id.with("viewport"))
        .expect("scroll viewport endpoint")
}

pub(super) fn scroll_content(ui: &Ui, outer_id: WidgetId) -> Size {
    ui.scroll_content(outer_id.with("viewport"))
}

pub(super) fn scroll_viewport(ui: &Ui, outer_id: WidgetId) -> Size {
    let endpoint = scroll_viewport_endpoint(ui, outer_id);
    let tree = ui.tree(endpoint.plane.layer);
    ui.arranged_rect(endpoint.plane.layer, endpoint.node)
        .deflated_by(tree.records.layout()[endpoint.node.idx()].padding)
        .size
}
