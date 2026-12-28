//! [`ChunkBudget`]: how many chunks the upload staging holds.

use crate::common::expiry_window::ExpiryWindow;

/// The chunks kept however little a window used: one a frame fills, one the GPU reads, and one
/// whose map has yet to land, so an app that types a letter and then scrolls makes none.
const KEPT_MIN: usize = 3;

/// How many chunks to hold: as many as were ever out at once, until an expiry window ends and the
/// count steps down to that window's peak, [`KEPT_MIN`] at least.
#[derive(Debug)]
pub(super) struct ChunkBudget {
    kept: usize,
    /// The most chunks out at once in the running window.
    peak: usize,
    window: ExpiryWindow,
}

impl ChunkBudget {
    pub(super) const NEW: Self = Self {
        kept: KEPT_MIN,
        peak: 0,
        window: ExpiryWindow::NEW,
    };

    /// `out` chunks are with a frame or the GPU.
    pub(super) fn note_out(&mut self, out: usize) {
        self.peak = self.peak.max(out);
        self.kept = self.kept.max(out);
    }

    /// Whether a submit of display frame `frame` frees one of the `held` chunks. One a submit, so
    /// no frame pays for a whole burst.
    pub(super) fn frees_one(&mut self, held: usize, frame: u64) -> bool {
        if self.window.ends(frame) {
            self.kept = std::mem::take(&mut self.peak).max(KEPT_MIN);
        }
        held > self.kept
    }
}

#[cfg(test)]
mod tests {
    use crate::common::expiry_window::EXPIRY_FRAMES;
    use crate::gpu::resource::upload_staging::chunk_budget::{ChunkBudget, KEPT_MIN};

    /// A budget and the chunks it is asked about, one submit a display frame.
    struct Rig {
        budget: ChunkBudget,
        held: usize,
        frame: u64,
    }

    impl Rig {
        fn new() -> Self {
            Self {
                budget: ChunkBudget::NEW,
                held: 0,
                frame: 0,
            }
        }

        /// A frame with `out` chunks out at once; whether its submit freed one.
        fn frame(&mut self, out: usize) -> bool {
            self.held = self.held.max(out);
            self.budget.note_out(out);
            let frees = self.budget.frees_one(self.held, self.frame);
            self.held -= usize::from(frees);
            self.frame += 1;
            frees
        }

        /// How many of `frames` frames with `out` chunks out freed one.
        fn frees(&mut self, frames: u64, out: usize) -> usize {
            (0..frames).filter(|_| self.frame(out)).count()
        }
    }

    /// A burst of 32 in frame 0 stays whole through its window, which frame 119 ends with the burst
    /// in its peak, and through the next, whose last frame, 239, frees the first; 29 frames free
    /// one each, and the least stays.
    #[test]
    fn a_burst_goes_one_chunk_a_frame_after_a_window_without_it() {
        let mut rig = Rig::new();
        assert!(!rig.frame(32));
        assert_eq!(rig.frees(2 * EXPIRY_FRAMES - 2, 1), 0);
        assert_eq!(rig.held, 32);
        assert_eq!(rig.frees(29, 1), 29);
        assert_eq!(rig.held, KEPT_MIN);
        assert_eq!(rig.frees(3 * EXPIRY_FRAMES, 1), 0, "the least stays");
    }

    /// The step-down stops at what a frame inside it needs: of 32 chunks, ten frames leave 22, and
    /// a frame that has 20 out ends it two frees later.
    #[test]
    fn a_need_ends_the_step_down() {
        let mut rig = Rig::new();
        rig.frame(32);
        rig.frees(2 * EXPIRY_FRAMES - 2, 1);
        assert_eq!(rig.frees(10, 1), 10);
        assert_eq!(rig.held, 22);
        assert_eq!(rig.frees(20, 20), 2);
        assert_eq!(rig.held, 20);
    }

    /// A use that swings between 1 and 5 chunks each frame frees none and so makes none again.
    #[test]
    fn an_uneven_use_keeps_its_peak() {
        let mut rig = Rig::new();
        for frame in 0..4 * EXPIRY_FRAMES {
            assert!(!rig.frame(if frame % 2 == 0 { 5 } else { 1 }));
        }
        assert_eq!(rig.held, 5);
    }

    /// Two submits in the frame that ends a window end it once: the second finds no empty window,
    /// so what the frame has out stays.
    #[test]
    fn a_second_submit_of_a_frame_ends_no_window() {
        let mut budget = ChunkBudget::NEW;
        budget.note_out(6);
        assert!(!budget.frees_one(6, 0));
        for _ in 0..2 {
            assert!(!budget.frees_one(6, EXPIRY_FRAMES - 1));
        }
    }
}
