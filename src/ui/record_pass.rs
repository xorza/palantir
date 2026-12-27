//! [`RecordPass`]: which of a frame's records runs.

/// Which record pass of its frame [`App::record`](crate::App::record) runs, as
/// [`Recorder::record_pass`](crate::widget::Recorder::record_pass) reads it, so work that must not
/// replay runs in one pass: what the host handed over, and what a click or key means.
///
/// A frame runs one to three passes in this order, each opening with the same `Ui`, as egui tells
/// its passes apart with
/// [`Context::current_pass_index`](https://docs.rs/egui/latest/egui/struct.Context.html#method.current_pass_index).
/// Refused: `App::update`, a hook ahead of the record, which wrote each read twice and kept a phase
/// order a first frame broke; and a pass index, which leaves the warmup a number each app must
/// know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordPass {
    /// A cold window's first frame only, and its output is discarded: no rects, no input. An app
    /// sets up here what a record needs. A [`Harness`](crate::Harness) starts warm and runs none
    /// unless it opens [cold](crate::HarnessBuilder::cold).
    Warmup,
    /// Every recorded frame's pass that reads the frame's input.
    #[default]
    First,
    /// A pass past [`Self::First`], after a click, key press, drag latch or drag stop, or the first
    /// [`Recorder::request_relayout`](crate::widget::Recorder::request_relayout). The edges are
    /// gone, and it reads the rects of the pass before it.
    Second,
}
