//! Recording a scroll twice and reading its bar rects back.

use crate::tests_kit::harness_kit::{self, Ui};
use glam::UVec2;
use palantir_core::widget::WidgetLayout;

use crate::theme::Theme;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scrollbar_theme::ScrollbarTheme;
use crate::widgets::scroll::tests::support::fixed_block;
use palantir_core::{ColorScheme, Configure, Rect, Size, WidgetId};
use palantir_host::Harness;

pub(super) fn theme() -> ScrollbarTheme {
    Theme::stock(ColorScheme::Dark).widgets.scrollbar
}

/// `scroll` under the id `"scroll"`, 200 × 200 and alone in a column, around one leaf of `content`.
pub(super) fn boxed<L: WidgetLayout>(ui: &mut Ui, scroll: Scroll<'_, L>, content: Size) {
    Panel::vstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |ui| {
            scroll
                .id(WidgetId::from_hash("scroll"))
                .size(200.0)
                .show(ui, |ui| {
                    fixed_block(ui, WidgetId::from_hash("content"), content.w, content.h);
                });
        });
}

pub(super) fn record_two_frames<F: Fn(&mut Ui) + Copy>(surface: UVec2, build: F) -> Harness {
    let mut h = harness_kit::mono(surface);
    h.prime(2, build);
    h
}

/// Thumb rects (outer-local) for `scroll_key`: `Sense::DRAG` leaves under an overlay Canvas; 0–2
/// rects, vertical then horizontal.
pub(super) fn thumb_rects(h: &Harness, scroll_key: &str) -> Vec<Rect> {
    let outer_id = WidgetId::from_hash(scroll_key);
    let scroll_id = outer_id.with("viewport");
    let outer = h.layout_rect(outer_id).expect("scroll outer recorded");
    let mut out = Vec::new();
    for tag in ["vthumb", "hthumb"] {
        if let Some(r) = h.layout_rect(scroll_id.with(tag)) {
            // Both thumbs are recorded every frame; collapsed ones (zero extent) mustn't reach a placement assertion.
            if r.size.w <= 0.0 || r.size.h <= 0.0 {
                continue;
            }
            out.push(Rect {
                min: r.min - outer.min,
                size: r.size,
            });
        }
    }
    out
}
