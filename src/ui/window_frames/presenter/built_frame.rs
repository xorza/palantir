//! [`BuiltFrame`]: what a frame's build hands its submit, and the [`CpuFrame`] a host takes both
//! in.

use crate::renderer::frontend::Frontend;
use crate::renderer::repaint_scissors::RepaintScissors;
use crate::ui::frame_report::RecordedFrame;
use crate::ui::window_frames::presenter::present_facts::PaintPath;

/// What a frame's GPU half does, sealed in
/// [`WindowFrames::build_paint`](crate::ui::window_frames::WindowFrames::build_paint). A frame
/// that paints holds the one frontend its draw list sits in, and `submit` consumes it, so no other
/// window can build until this one is submitted or dropped, and no stale path survives. A frame
/// dropped on a failed acquire or a lost device leaves the base discarded, and the next frame
/// paints whole. Refused: the path, the scissors and the draw list in three owners, held together
/// by convention; typestate markers on `WindowFrames`
/// ([typestate](https://cliffle.com/blog/rust-typestate/)), as a window lives in a `Vec` across
/// frames.
#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "built once a frame on the stack; boxing it would allocate per frame"
)]
pub(crate) enum BuiltFrame<'f> {
    /// Nothing to draw, and the target takes the backbuffer's copy of the last frame.
    CopyBackbuffer,
    Paint(PaintJob<'f>),
}

/// A built frame that paints: its path and scissors, and its draw list.
#[derive(Debug)]
pub(crate) struct PaintJob<'f> {
    pub(super) fitted: Fitted,
    pub(super) frontend: &'f Frontend,
}

/// A frame's path, and the scissors fitted to its plan.
#[derive(Debug)]
pub(super) struct Fitted {
    pub(super) path: PaintPath,
    pub(super) scissors: RepaintScissors,
}

impl Fitted {
    pub(super) const fn whole(path: PaintPath) -> Self {
        Self {
            path,
            scissors: RepaintScissors::Full,
        }
    }
}

/// The CPU half's result: the frame recorded, and what the GPU half does, `None` where nothing
/// is to draw and the target holds the last frame.
#[derive(Debug)]
pub(crate) struct CpuFrame<'f> {
    pub(crate) recorded: RecordedFrame,
    pub(crate) built: Option<BuiltFrame<'f>>,
}

#[cfg(test)]
mod test_internals {
    use crate::ui::window_frames::presenter::built_frame::{BuiltFrame, CpuFrame};
    use crate::ui::window_frames::presenter::present_facts::PaintPath;

    impl BuiltFrame<'_> {
        /// The path of a frame that paints, for a test that reads it.
        pub(crate) const fn path(&self) -> Option<PaintPath> {
            match self {
                Self::CopyBackbuffer => None,
                Self::Paint(job) => Some(job.fitted.path),
            }
        }
    }

    impl CpuFrame<'_> {
        /// [`BuiltFrame::path`] of what the frame built, if anything.
        pub(crate) fn path(&self) -> Option<PaintPath> {
            self.built.as_ref().and_then(BuiltFrame::path)
        }
    }
}
