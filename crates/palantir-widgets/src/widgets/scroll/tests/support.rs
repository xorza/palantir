//! The scroll panel a test drives, and what its offsets are read back through.

use crate::tests_kit::harness_kit::Ui;
use glam::{UVec2, Vec2};

use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::{Asked, ScrollState};
use crate::widgets::scroll::zoom_config::ZoomConfig;
use palantir_core::{Configure, Recording, Size, WidgetId, ZoomFactor};
use palantir_host::Harness;

pub(super) const SURFACE: UVec2 = UVec2::new(400, 600);

pub(super) fn fixed_block(ui: &mut Ui, id: WidgetId, w: f32, h: f32) {
    Block::new().id(id).size((w, h)).show(ui);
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
                .size((200.0, viewport_h))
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
        ask(ui, |asked| asked.zoom = asked.zoom.compose(factor));
    }
    Scroll::both()
        .id(WidgetId::from_hash("scroll"))
        .zoom_config(ZoomConfig::default())
        .size(200.0)
        .show(ui, |ui| {
            fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
        });
}

fn ask(ui: &mut Ui, change: impl FnOnce(&mut Asked)) {
    let id = WidgetId::from_hash("scroll");
    ui.with_state::<ScrollState, _>(id, |_, state| change(&mut state.asked));
}

pub(super) fn read_state(h: &Harness) -> ScrollState {
    h.state::<ScrollState>(WidgetId::from_hash("scroll"))
        .copied()
        .unwrap_or_default()
}

pub(super) fn scroll_content(h: &Harness, outer_id: WidgetId) -> Size {
    h.window()
        .scroll_content(outer_id.with("viewport"))
        .expect("the scroll is laid out")
}

/// The size of the viewport's box, the scroll's own padding included.
pub(super) fn scroll_viewport(h: &Harness, outer_id: WidgetId) -> Size {
    h.layout_rect(outer_id.with("viewport"))
        .expect("the scroll is laid out")
        .size
}
