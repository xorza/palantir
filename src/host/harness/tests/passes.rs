//! Which record pass a read observes, warm against cold.

use crate::host::harness::tests::support::{self, INSIDE, SURFACE};
use crate::host::harness::*;
use crate::ui::frame_report::{FramePaint, FrameProcessing};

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

    let mut cold = Harness::builder(SURFACE).mono().cold().build();
    let mut order = Vec::new();
    cold.frame(|ui| {
        passes.0 += 1;
        order.push(ui.record_pass());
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
        .mono()
        .cold()
        .system_scale(SystemScale::new(2.0).unwrap())
        .build();
    scaled.frame(|ui| {
        passes.0 += 1;
        support::button(ui);
    });
    assert_eq!(passes.take(), 2, "a scaled cold frame 1 still warms up");
}

#[test]
fn frame_value_returns_pass_a_not_the_drained_second_pass() {
    // Rules 4 and 5. A click double-records; pass B runs after `Input::clear_edges` and sees
    // `clicked() == false`, so reading the last pass loses the edge.
    let mut harness = Harness::mono(SURFACE);
    harness.prime(2, support::button);
    harness.click(INSIDE);
    // The press frame; the click is the next frame's release.
    harness.step(support::button);

    // The raw `frame` closure runs on every pass; this is what `let mut x = …; frame(|ui| x = …)` reads.
    let mut per_pass = Vec::new();
    let report = harness.frame_recorded(|ui| {
        support::button(ui);
        per_pass.push(ui.response_for(support::target()).left.clicked());
    });

    assert_eq!(report.processing, FrameProcessing::DoubleLayout);
    assert_eq!(
        per_pass,
        vec![true, false],
        "the click frame records twice and only pass A sees the edge",
    );

    // Same click through `frame_value`: both passes record, the value comes from the one that saw the edge.
    harness.click(INSIDE);
    harness.step(support::button);
    let mut passes = 0;
    let clicked = harness.frame_value(|ui| {
        support::button(ui);
        passes += 1;
        ui.response_for(support::target()).left.clicked()
    });

    assert_eq!(passes, 2, "frame_value must not skip pass B's recording");
    assert!(clicked, "…but must return pass A's value");
}

#[test]
fn response_in_sees_the_click_that_a_between_frames_read_misses() {
    // Rule 3. A read between frames answers from the last frame, which the click has not reached.
    let mut harness = Harness::mono(SURFACE);
    harness.prime(2, support::button);
    harness.click(INSIDE);

    let stale = harness.ui().response_for(support::target()).left.clicked();
    assert!(!stale, "a between-frames read cannot see input fed since");

    let inside = harness.response_in(support::target(), support::button);
    assert!(inside.left.clicked(), "the same click, read inside pass A");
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
