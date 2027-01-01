//! Which record pass a read observes, warm against cold.

use crate::host::harness::tests::support::{self, SURFACE};
use crate::host::harness::*;
use palantir_core::FramePaint;
use palantir_core::TextShaper;
use palantir_core::parts::{FrameProcessing, RecordPass};

#[test]
fn warm_constructors_run_one_pass_and_cold_runs_two() {
    // Rule 1. A cold frame 1 adds the blackout warmup pass; `FrameProcessing` can't report it, so a
    // wrong count would silently read the input-blind pass.
    let mut passes = PassCounter::default();

    let mut warm = Harness::mono(SURFACE);
    let report = warm.frame_recorded(|ui| {
        passes.0 += 1;
        support::button(ui);
    });
    assert_eq!(passes.take(), 1, "a warm frame 1 records once");
    assert_eq!(report.processing, FrameProcessing::SingleLayout);

    let mut cold = Harness::builder(SURFACE)
        .shaper(TextShaper::mono())
        .cold(true)
        .build();
    let mut order = Vec::new();
    cold.frame(|ui| {
        passes.0 += 1;
        order.push(ui.running_pass());
        support::button(ui);
    });
    assert_eq!(passes.take(), 2, "a cold frame 1 records warmup + pass A");
    assert_eq!(order, [RecordPass::Warmup, RecordPass::First]);

    cold.frame(|ui| {
        passes.0 += 1;
        support::button(ui);
    });
    assert_eq!(passes.take(), 1);

    // The other settings keep it cold.
    let mut scaled = Harness::builder(SURFACE)
        .shaper(TextShaper::mono())
        .cold(true)
        .system_scale(SystemScale::new(2.0).unwrap())
        .build();
    scaled.frame(|ui| {
        passes.0 += 1;
        support::button(ui);
    });
    assert_eq!(passes.take(), 2, "a scaled cold frame 1 still warms up");
}

#[test]
fn frame_without_baseline_forces_a_full_repaint() {
    let mut harness = Harness::mono(SURFACE);
    harness.prime(2, support::button);

    // A steady frame with no input has nothing to repaint.
    assert_eq!(harness.frame(support::button).paint, FramePaint::Skip);
    // Dropping the baseline forces the whole surface.
    assert_eq!(
        harness
            .frame_without_baseline(support::button)
            .report()
            .paint,
        FramePaint::Full
    );
}

/// Counts record-closure invocations per frame, the fact the protocol follows from.
#[derive(Debug, Default)]
struct PassCounter(u32);

impl PassCounter {
    fn take(&mut self) -> u32 {
        mem::replace(&mut self.0, 0)
    }
}
