//! Recording a scroll twice and reading its bar rects back.

use glam::UVec2;

use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::Sizing;
use crate::scene::layer::Layer;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::scrollbar::ScrollbarTheme;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::tests::support::fixed_block;

pub(super) fn theme() -> ScrollbarTheme {
    Theme::stock(ColorScheme::Dark).scrollbar
}

/// `scroll` under the id `"scroll"`, 200 × 200 and alone in a column, around one leaf of `content`.
pub(super) fn boxed(ui: &mut Ui, scroll: Scroll<'_>, content: Size) {
    Panel::vstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |ui| {
            scroll
                .id(WidgetId::from_hash("scroll"))
                .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
                .show(ui, |ui| {
                    fixed_block(ui, WidgetId::from_hash("content"), content.w, content.h);
                });
        });
}

pub(super) fn record_two_frames<F: Fn(&mut Ui) + Copy>(surface: UVec2, build: F) -> Harness {
    let mut h = Harness::mono(surface);
    h.prime(2, build);
    h
}

/// Thumb rects (outer-local) for `scroll_key`: `Sense::DRAG` leaves under an overlay Canvas; 0–2
/// rects, vertical then horizontal.
pub(super) fn thumb_rects(ui: &Ui, scroll_key: &str) -> Vec<Rect> {
    let layout = ui.plane_layout(Layer::Main);
    let outer_id = WidgetId::from_hash(scroll_key);
    let scroll_id = outer_id.with("viewport");
    let node = |id: WidgetId| ui.cascade().endpoint(id).map(|at| at.node);
    let outer = node(outer_id).expect("scroll outer recorded");
    let outer_origin = layout.rect[outer.idx()].min;
    let mut out = Vec::new();
    for tag in ["vthumb", "hthumb"] {
        if let Some(thumb) = node(scroll_id.with(tag)) {
            let r = layout.rect[thumb.idx()];
            // Both thumbs are recorded every frame; collapsed ones (zero extent) mustn't reach a placement assertion.
            if r.size.w <= 0.0 || r.size.h <= 0.0 {
                continue;
            }
            out.push(Rect {
                min: r.min - outer_origin,
                size: r.size,
            });
        }
    }
    out
}
