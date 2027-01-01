use crate::tests_kit::harness_kit;
use crate::tests_kit::size_trio::SizeTrio;

use crate::widgets::progress_bar::ProgressBar;
use glam::UVec2;
use palantir_core::{Configure, Size, Sizing, WidgetId};

/// Explicit `.size(...)` wins over the `Fill × theme.thickness` default, which an untouched bar
/// still gets (400-wide FILL column → 400 × 6).
#[test]
fn explicit_size_overrides_fill_default() {
    let trio = SizeTrio::of(
        (Sizing::fixed(80.0), Sizing::fixed(10.0)),
        |ui, id, size| {
            let mut bar = ProgressBar::new(0.3).id(id);
            if let Some(size) = size {
                bar = bar.size(size);
            }
            bar.show(ui);
        },
    );
    assert_eq!(
        trio,
        SizeTrio {
            sized: Size::new(80.0, 10.0),
            hug: Size::ZERO,
            default: Size::new(400.0, 6.0),
        }
    );
}

/// Both endpoints collapse one segment to a zero-extent `Fixed` rather than a zero-weight `Fill`,
/// and a fraction naming no share reads as empty instead of tripping `Sizing::fill`'s finite
/// assert (`ProgressBar::new(done / total)` with `total == 0`).
#[test]
fn endpoint_segments_collapse_without_invalid_fill_weights() {
    for (fraction, expected) in [
        (0.0, [0.0, 100.0]),
        (1.0, [100.0, 0.0]),
        (f32::NAN, [0.0, 100.0]), // what `done / total` yields at total 0
        (f32::INFINITY, [0.0, 100.0]),
        (-1.0, [0.0, 100.0]),
        (2.0, [100.0, 0.0]),
    ] {
        let mut h = harness_kit::mono(UVec2::new(100, 20));
        let id = WidgetId::from_hash("bar");
        h.frame(|ui| {
            ProgressBar::new(fraction)
                .id(id)
                .size((100.0, 10.0))
                .show(ui);
        });
        let widths = ["fill", "rest"].map(|part| h.layout_rect(id.with(part)).unwrap().size.w);
        assert_eq!(widths, expected, "fraction {fraction}");
    }
}
