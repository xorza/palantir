//! The first frame a scroll is recorded on: bars must be right before any settle.

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use std::time::Duration;

use glam::UVec2;

use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::tests::bars::support::{boxed, theme, thumb_rects};
use crate::widgets::scroll::tests::support::{scroll_content, scroll_viewport};
use palantir_core::{Size, WidgetId};
use palantir_host::Harness;

/// A never-recorded scroll has no arranged viewport or measured content (the thumb ratio's
/// terms); the layout of the bars reads them after measure, so the thumb is placed on the first
/// frame in one pass, with no `Ui::request_relayout`.
#[test]
fn cold_mount_places_the_thumb_in_one_record_pass() {
    let build = |ui: &mut Ui| {
        boxed(ui, Scroll::vertical(), Size::new(180.0, 800.0));
    };
    let mut h = harness_kit::mono(UVec2::new(400, 600));
    assert_eq!(
        h.set_time(Duration::from_millis(16)).count_passes(build),
        1,
        "a cold-mounted scroll must not re-record"
    );

    // The vertical bar's gutter comes out of the cross axis (width), so its main extent stays
    // 200; thumb = `viewport/content * track` = 200/800*200.
    let theme = theme();
    let track: f32 = 200.0;
    let expected = (track / 800.0 * track).max(theme.min_thumb);
    assert_eq!(expected, 50.0, "arithmetic guard on the expectation");
    let thumbs = thumb_rects(&h, "scroll");
    assert_eq!(thumbs.len(), 1, "one vertical thumb, no collapsed peers");
    assert_eq!(
        thumbs[0].size.h, expected,
        "first-frame thumb must already be sized from the measured \
         content: expected {expected}, got {}",
        thumbs[0].size.h
    );
    assert_eq!(thumbs[0].size.w, theme.thickness);
}

#[test]
fn cold_mount_overflow_paints_with_gutter_on_first_frame() {
    let surface = UVec2::new(400, 600);
    let mut h = harness_kit::mono(surface);
    let theme = theme();
    let scroll_id = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui| {
        boxed(ui, Scroll::vertical(), Size::new(180.0, 800.0));
    };
    h.frame(scene);
    let expected = Size::new(200.0 - theme.thickness - theme.gap, 200.0);
    assert_eq!(
        scroll_viewport(&h, scroll_id),
        expected,
        "cold-mount overflowing scroll: gutter reservation must be \
         active on the first painted frame; viewport should already \
         be deflated by `theme.thickness + theme.gap` on the cross axis",
    );
    assert!(
        scroll_content(&h, scroll_id).h > scroll_viewport(&h, scroll_id).h,
        "overflow flag must reflect post-relayout measurement (Y \
         overflows, X doesn't)",
    );
}

/// Cold-mount bar geometry matches steady-state frame 2.
#[test]
fn cold_mount_bar_geometry_matches_frame_two() {
    use palantir_core::Rect;
    let surface = UVec2::new(400, 600);
    let mut h = harness_kit::mono(surface);
    let scene = |ui: &mut Ui| {
        boxed(ui, Scroll::both(), Size::new(800.0, 800.0));
    };
    let bar_rects = |h: &Harness| -> Vec<Rect> {
        let mut rects = thumb_rects(h, "scroll");
        rects.sort_by(|a, b| {
            a.min
                .x
                .total_cmp(&b.min.x)
                .then(a.min.y.total_cmp(&b.min.y))
        });
        rects
    };

    h.frame(scene);
    let f1 = bar_rects(&h);
    assert_eq!(f1.len(), 2, "cold-mount must emit both V + H thumbs");

    h.frame(scene);
    let f2 = bar_rects(&h);

    assert_eq!(
        f1, f2,
        "bar shapes on cold-mount frame must match steady-state \
         frame 2 (regression: pass-B used pass-A's stale viewport \
         → bars shrank by theme.thickness + theme.gap on next frame)",
    );
}

/// Cold-mount with content that fits: the gutter is still reserved and no thumb has an extent.
#[test]
fn cold_mount_fits_reserves_gutter_but_paints_no_thumb() {
    let surface = UVec2::new(400, 600);
    let mut h = harness_kit::mono(surface);
    let scroll_id = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui| {
        boxed(ui, Scroll::vertical(), Size::new(180.0, 50.0));
    };
    h.frame(scene);
    assert_eq!(
        scroll_viewport(&h, scroll_id),
        Size::new(188.0, 200.0),
        "gutter is constant — viewport = outer - (width + gap) even with no overflow",
    );
    assert_eq!(scroll_content(&h, scroll_id), Size::new(180.0, 50.0));
    assert_eq!(thumb_rects(&h, "scroll"), []);
}
