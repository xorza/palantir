//! Per-frame render schedule: the ordered GPU steps painting the runs of a `RenderBuffer`.
//! Production and tests share [`Schedule::steps`], so asserted order can't drift from
//! issued order.

use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_buffer::draw_run::DrawRun;
use palantir_core::parts::URect;
use std::slice;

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
    pub from: u32,
    /// `None` paints every run from `from`.
    pub barrier: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Schedule<'a> {
    pub(crate) buffer: &'a RenderBuffer,
    pub(crate) damage_scissor: Option<URect>,
    pub(crate) runs: RunSpan,
    /// A pass that clears needs no [`RenderStep::PreClear`].
    pub(crate) load: ColorLoad,
}

impl<'a> Schedule<'a> {
    /// The steps that paint `buffer.runs[from..barrier]`, in order:
    ///
    /// 1. With `damage_scissor` `Some`, the first are `SetScissor(damage_scissor)` then
    ///    [`RenderStep::PreClear`], on a walk from the first run of a pass that loads.
    /// 2. A run whose pixels miss the damage has none.
    /// 3. A scissored run draws under its scissor cut by the damage; an unscissored one under the
    ///    scissor in force where that holds its pixels in the damage, else under the damage, or
    ///    the viewport on a full walk. Every scissor set lies inside the damage, so nothing
    ///    paints past it.
    /// 4. A `SetScissor` changes the rect, as wgpu records every set as a real command. The first
    ///    scissor of a walk always comes.
    pub(crate) fn steps(self) -> Steps<'a> {
        let runs = &self.buffer.runs;
        let end = self
            .runs
            .barrier
            .map_or(runs.len(), |barrier| barrier as usize);
        debug_assert!(end <= runs.len(), "a barrier past the last run");
        let from = self.runs.from as usize;
        // Only a walk from the first run clears; one after a barrier paints over the walk before
        // it, and a pass that clears has nothing to clear again.
        let clears = self.damage_scissor.is_some() && from == 0 && self.load == ColorLoad::Load;
        let physical = self.buffer.display.physical_size();
        Steps {
            runs: runs[from..end].iter(),
            area: self
                .damage_scissor
                .unwrap_or_else(|| URect::new(0, 0, physical.x, physical.y)),
            opening: self.damage_scissor,
            held: clears.then_some(RenderStep::PreClear),
            scissor: self.damage_scissor,
        }
    }
}

/// The walk of [`Schedule::steps`].
#[derive(Clone, Debug)]
pub(crate) struct Steps<'a> {
    runs: slice::Iter<'a, DrawRun>,
    /// What the walk may paint: the damage, or the viewport.
    area: URect,
    /// The damage to set ahead of every other step.
    opening: Option<URect>,
    /// The step that follows the scissor given last.
    held: Option<RenderStep>,
    /// The scissor in force once the steps given so far ran.
    scissor: Option<URect>,
}

impl Iterator for Steps<'_> {
    type Item = RenderStep;

    fn next(&mut self) -> Option<RenderStep> {
        if let Some(damage) = self.opening.take() {
            return Some(RenderStep::SetScissor(damage));
        }
        if let Some(step) = self.held.take() {
            return Some(step);
        }
        while let Some(&run) = self.runs.next() {
            let Some(scissor) = self.scissor_for(&run) else {
                continue;
            };
            let draw = RenderStep::Draw(run);
            if self.scissor == Some(scissor) {
                return Some(draw);
            }
            self.scissor = Some(scissor);
            self.held = Some(draw);
            return Some(RenderStep::SetScissor(scissor));
        }
        None
    }
}

impl Steps<'_> {
    /// The scissor `run` draws under; `None` where it paints nothing in the area.
    fn scissor_for(&self, run: &DrawRun) -> Option<URect> {
        let pixels = run
            .bounds
            .intersect(self.area)
            .filter(|pixels| !pixels.is_paint_empty())?;
        match run.scissor {
            Some(scissor) => scissor.intersect(self.area),
            None => Some(
                self.scissor
                    .filter(|&cur| pixels.clamp_to(cur) == pixels)
                    .unwrap_or(self.area),
            ),
        }
    }
}

#[cfg(test)]
mod tests;
