//! Per-frame render schedule: the ordered GPU steps painting the runs of a `RenderBuffer`.
//! Production and tests share [`Schedule::for_each_step`], so asserted order can't drift from
//! issued order.

#[cfg(feature = "internals")]
pub(crate) mod bench;

use crate::primitives::geometry::urect::URect;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_buffer::draw_run::DrawRun;
use std::fmt;

/// What a main pass does with the color target's pixels before it paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColorLoad {
    /// The first pass of a whole frame.
    Clear,
    /// A partial frame, or a pass after a break.
    Load,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RenderStep {
    /// Pre-clear quad inside the damage scissor so AA fringes don't compound across frames.
    /// Only when `damage_scissor` is `Some` and the pass loads.
    PreClear,
    SetScissor(URect),
    /// Draw a run's rows, as its lane draws them.
    Draw(DrawRun),
}

/// The runs one pass of the main pass paints, `runs[from..barrier]`; a capturing backdrop's
/// barrier breaks the main pass to copy what was painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunSpan {
    pub(crate) from: u32,
    /// `None` paints every run from `from`.
    pub(crate) barrier: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Schedule<'a> {
    pub(crate) buffer: &'a RenderBuffer,
    pub(crate) damage_scissor: Option<URect>,
    pub(crate) runs: RunSpan,
    /// A pass that clears needs no [`RenderStep::PreClear`].
    pub(crate) load: ColorLoad,
}

impl Schedule<'_> {
    /// Walks `buffer.runs[from..barrier]` in order, emitting each [`RenderStep`] via `emit`.
    ///
    /// Ordering invariants:
    ///
    /// 1. With `damage_scissor` `Some`, the first steps are `SetScissor(damage_scissor)` then
    ///    [`PreClear`], on a walk from the first run of a pass that loads.
    /// 2. A run whose pixels miss the damage emits nothing.
    /// 3. A scissored run draws under its scissor cut by the damage; an unscissored one under the
    ///    scissor in force where that holds its pixels in the damage, else under the damage, or
    ///    the viewport on a full walk. Every scissor set lies inside the damage, so nothing
    ///    paints past it.
    /// 4. `SetScissor` is a transition: [`PassState`] emits one only when the rect changes. The
    ///    first scissor of each walk always emits.
    ///
    /// [`PreClear`]: RenderStep::PreClear
    pub(crate) fn for_each_step(
        self,
        // `&mut dyn`: `PassState` holds the callback for the whole walk, so a generic is erased
        // anyway.
        emit: &mut dyn FnMut(RenderStep),
    ) {
        let runs = &self.buffer.runs;
        let end = self
            .runs
            .barrier
            .map_or(runs.len(), |barrier| barrier as usize);
        debug_assert!(end <= runs.len(), "a barrier past the last run");
        let from = self.runs.from as usize;
        let mut state = PassState {
            emit,
            cur_scissor: None,
        };
        // Only a walk from the first run clears; one after a barrier paints over the walk before
        // it, and a pass that clears has nothing to clear again.
        if let Some(damage) = self.damage_scissor {
            state.scissor(damage);
            if from == 0 && self.load == ColorLoad::Load {
                state.push(RenderStep::PreClear);
            }
        }
        let physical = self.buffer.display.physical;
        let area = self
            .damage_scissor
            .unwrap_or_else(|| URect::new(0, 0, physical.x, physical.y));
        for &run in &runs[from..end] {
            let Some(pixels) = run
                .bounds
                .intersect(area)
                .filter(|pixels| !pixels.is_paint_empty())
            else {
                continue;
            };
            match run.scissor {
                Some(scissor) => {
                    let Some(cut) = scissor.intersect(area) else {
                        continue;
                    };
                    state.scissor(cut);
                }
                None => {
                    if !state
                        .cur_scissor
                        .is_some_and(|cur| pixels.clamp_to(cur) == pixels)
                    {
                        state.scissor(area);
                    }
                }
            }
            state.push(RenderStep::Draw(run));
        }
    }
}

/// The render-pass state one walk has set, and the single point steps are emitted from. A request
/// for the scissor in force emits nothing, as wgpu records every set as a real command. Sound only
/// because `SetScissor` is the only step touching it; tracked per walk.
struct PassState<'a> {
    emit: &'a mut dyn FnMut(RenderStep),
    cur_scissor: Option<URect>,
}

impl fmt::Debug for PassState<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PassState")
            .field("cur_scissor", &self.cur_scissor)
            .finish_non_exhaustive()
    }
}

impl PassState<'_> {
    fn push(&mut self, step: RenderStep) {
        (self.emit)(step);
    }

    fn scissor(&mut self, rect: URect) {
        if self.cur_scissor != Some(rect) {
            self.push(RenderStep::SetScissor(rect));
            self.cur_scissor = Some(rect);
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::frame::schedule::ColorLoad;
    use crate::gpu::frame::schedule::{RenderStep, RunSpan, Schedule};
    use crate::primitives::geometry::urect::URect;
    use crate::renderer::render_buffer::RenderBuffer;

    /// What one schedule walk emitted: the step total and the scissor transitions
    /// [`PassState`](crate::gpu::frame::schedule::PassState) deduplicates.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) struct WalkCounts {
        pub(crate) steps: usize,
        pub(crate) scissors: usize,
    }

    impl RunSpan {
        pub(crate) const ALL: Self = Self {
            from: 0,
            barrier: None,
        };
    }

    impl WalkCounts {
        pub(crate) fn of(buffer: &RenderBuffer, damage: Option<URect>, runs: RunSpan) -> Self {
            let mut counts = Self::default();
            let schedule = Schedule {
                buffer,
                damage_scissor: damage,
                runs,
                load: ColorLoad::Load,
            };
            schedule.for_each_step(&mut |step| {
                counts.steps += 1;
                if let RenderStep::SetScissor(_) = step {
                    counts.scissors += 1;
                }
            });
            counts
        }
    }
}

#[cfg(test)]
mod tests;
